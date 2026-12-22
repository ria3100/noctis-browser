// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web extensions (WebKit's WKWebExtension).
//!
//! The installed list is saved to `~/Library/Application Support/noctis/Extensions/extensions.json`,
//! next to the extension files (ZIP or folder); Safari extensions are read in place from their app.
//!
//! Extension settings and storage are per space, so each space gets its own
//! WKWebExtensionController attached to its web view configuration. Private windows share one
//! non-persistent controller that loads only extensions allowed in private windows.
//!
//! WebKit calls may re-enter through the tab/window delegate (`window::extension_bridge`), so never
//! call WebKit while STATE is borrowed.

pub(crate) mod install;
pub(crate) mod purge;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, Message};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString, NSURL, NSUUID};
use objc2_web_kit::{
    WKWebExtension, WKWebExtensionContext, WKWebExtensionContextPermissionStatus,
    WKWebExtensionController, WKWebExtensionControllerConfiguration, WKWebExtensionDataRecord,
    WKWebExtensionMatchPattern, WKWebViewConfiguration, WKWebsiteDataStore,
};
use serde_json::{Value, json};

/// Controller key for private windows; never collides with a space ID.
pub(crate) const PRIVATE_KEY: &str = "private";

const REGISTRY_FILE: &str = "extensions.json";
const TEMPORARY_REGISTRY_EXTENSION: &str = "json.tmp";
const UNREADABLE_REGISTRY_EXTENSION: &str = "json.unreadable";

/// Extension pages are served from `webkit-extension://<extension id>/`.
const EXTENSION_SCHEME: &str = "webkit-extension";

/// Data store ID for Personal's extension pages. Must stay fixed or page data is lost. Separate from
/// Personal's default data store, where ITP removes background registrations and stops them.
const PERSONAL_PAGES_STORE_ID: &str = "6E6F6374-6973-4578-9065-6E73696F6E73";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Chrome Web Store, with the store's extension ID.
    Store(String),
    /// .crx, ZIP or folder.
    File,
    /// A Safari extension inside an installed app; `path` is the .appex in the app.
    Safari,
}

#[derive(Clone, Debug)]
pub(crate) struct Installed {
    /// noctis-internal ID; also names the extension's data folder, so it must not change.
    pub(crate) id: String,
    pub(crate) source: Source,
    pub(crate) path: PathBuf,
    /// Version at install time, used for update checks.
    pub(crate) version: String,
    /// Spaces where it is disabled; storing these keeps it enabled in newly created spaces.
    pub(crate) disabled_spaces: Vec<String>,
    pub(crate) private: bool,
    /// Shows a toolbar button; unpinned ones are reached through the puzzle button menu.
    pub(crate) pinned: bool,
    /// Last update check, in UNIX seconds.
    pub(crate) checked_at: u64,
    /// Version the user chose not to update to because it asked for more access.
    pub(crate) skipped_version: Option<String>,
    /// Hosts the extension may access; `None` grants every site it requests.
    pub(crate) allowed_sites: Option<Vec<String>>,
}

impl Installed {
    /// `key` is a space ID or PRIVATE_KEY.
    pub(crate) fn is_enabled(&self, key: &str) -> bool {
        if key == PRIVATE_KEY {
            self.private
        } else {
            !self.disabled_spaces.iter().any(|s| s == key)
        }
    }

    fn to_json(&self) -> Value {
        let (source, store_id) = match &self.source {
            Source::Store(id) => ("store", Some(id.clone())),
            Source::File => ("file", None),
            Source::Safari => ("safari", None),
        };
        json!({
            "id": self.id,
            "source": source,
            "storeId": store_id,
            "path": self.path.to_string_lossy(),
            "version": self.version,
            "disabledSpaces": self.disabled_spaces,
            "private": self.private,
            "pinned": self.pinned,
            "checkedAt": self.checked_at,
            "skippedVersion": self.skipped_version,
            "allowedSites": self.allowed_sites,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let source = match text("source")?.as_str() {
            "store" => Source::Store(text("storeId")?),
            "file" => Source::File,
            "safari" => Source::Safari,
            _ => return None,
        };
        Some(Self {
            id: text("id")?,
            source,
            path: PathBuf::from(text("path")?),
            version: text("version").unwrap_or_default(),
            disabled_spaces: value
                .get("disabledSpaces")
                .and_then(Value::as_array)
                .map_or_default(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
            private: value
                .get("private")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            pinned: value
                .get("pinned")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            checked_at: value.get("checkedAt").and_then(Value::as_u64).unwrap_or(0),
            skipped_version: text("skippedVersion"),
            allowed_sites: value
                .get("allowedSites")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
        })
    }
}

#[derive(Default)]
struct State {
    installed: Vec<Installed>,
    loaded: HashMap<String, Retained<WKWebExtension>>,
    /// Load errors, shown in settings.
    failed: HashMap<String, String>,
    /// Per space, plus private.
    controllers: HashMap<String, Retained<WKWebExtensionController>>,
    updates: HashMap<String, HeldUpdate>,
}

/// An update held back because it asks for sites or permissions the installed version does not have.
pub(crate) struct HeldUpdate {
    pub(crate) version: String,
    /// Added match patterns.
    pub(crate) sites: Vec<String>,
    pub(crate) permissions: Vec<String>,
    pub(crate) pending: install::Pending,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Folder name under the temp dir; emptied on every launch.
const TEMPORARY_DIRECTORY: &str = "noctis-extensions-temporary";

/// Uses a temp folder for the temporary profile so user data is untouched.
pub(crate) fn directory() -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        return Some(std::env::temp_dir().join(TEMPORARY_DIRECTORY));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/Extensions"))
}

/// At launch: reads the list and starts loading; each space enables extensions as they finish loading.
pub(crate) fn init(mtm: MainThreadMarker) {
    // The temporary profile doesn't carry over extensions from the previous run.
    if crate::profile::is_temporary()
        && let Some(directory) = directory()
    {
        let _ = std::fs::remove_dir_all(directory);
    }
    install::remove_leftover_pending();
    let installed = read_registry().unwrap_or_default();
    STATE.with(|state| state.borrow_mut().installed.clone_from(&installed));
    for entry in &installed {
        load_extension(mtm, entry);
    }
    install::check_updates_later(mtm);
}

/// `None` when the list can't be read or parsed.
fn read_registry() -> Option<Vec<Installed>> {
    if crate::profile::is_temporary() {
        return Some(Vec::new());
    }
    let path = directory()?.join(REGISTRY_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(error) => {
            eprintln!("noctis: could not read the extension list: {error}");
            return None;
        }
    };
    let list = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v.get("extensions").and_then(Value::as_array).cloned());
    if list.is_none() {
        eprintln!("noctis: the extension list is corrupt");
    }
    Some(list?.iter().filter_map(Installed::from_json).collect())
}

/// Writes through a temporary file so a crash never leaves a partial list. An unreadable list is
/// kept next to the new one instead of being overwritten.
fn save_registry() {
    if crate::profile::is_temporary() {
        return;
    }
    let Some(directory) = directory() else {
        return;
    };
    let list: Vec<Value> = STATE.with(|s| {
        s.borrow()
            .installed
            .iter()
            .map(Installed::to_json)
            .collect()
    });
    let text = json!({ "extensions": list }).to_string();
    let path = directory.join(REGISTRY_FILE);
    if path.exists() && read_registry().is_none() {
        let _ = std::fs::rename(&path, path.with_extension(UNREADABLE_REGISTRY_EXTENSION));
    }
    let temporary = path.with_extension(TEMPORARY_REGISTRY_EXTENSION);
    if let Err(error) = std::fs::create_dir_all(&directory)
        .and_then(|()| std::fs::write(&temporary, text))
        .and_then(|()| std::fs::rename(&temporary, &path))
    {
        let _ = std::fs::remove_file(&temporary);
        eprintln!("noctis: could not save the extension list: {error}");
    }
}

/// Error text. WebKit's errors (WKNSError) trip objc2's debug-build check that localizedDescription
/// exists, so use NSObject's description instead.
pub(crate) fn error_text(error: &NSError) -> String {
    // SAFETY: description is an NSObject method returning NSString.
    let text: Retained<NSString> = unsafe { objc2::msg_send![error, description] };
    text.to_string()
}

pub(crate) fn installed() -> Vec<Installed> {
    STATE.with(|s| s.borrow().installed.clone())
}

pub(crate) fn extension(id: &str) -> Option<Retained<WKWebExtension>> {
    STATE.with(|s| s.borrow().loaded.get(id).cloned())
}

pub(crate) fn failure(id: &str) -> Option<String> {
    STATE.with(|s| s.borrow().failed.get(id).cloned())
}

/// Once loaded, adds it to the controllers of spaces where it is enabled.
fn load_extension(mtm: MainThreadMarker, entry: &Installed) {
    let id = entry.id.clone();
    open_extension(
        mtm,
        &entry.source,
        &entry.path,
        move |result| match result {
            Ok(extension) => {
                STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    state.failed.remove(&id);
                    state.loaded.insert(id.clone(), extension);
                });
                for (key, controller) in installed_controllers() {
                    load_context_if_enabled(&controller, &id, &key);
                }
                crate::window::extensions_changed();
            }
            Err(message) => {
                eprintln!("noctis: could not load extension {id}: {message}");
                STATE.with(|s| s.borrow_mut().failed.insert(id.clone(), message));
                crate::window::extensions_changed();
            }
        },
    );
}

/// Creates a WKWebExtension from a file (also used to inspect before installing). `done` runs on the main thread.
pub(crate) fn open_extension(
    mtm: MainThreadMarker,
    source: &Source,
    path: &Path,
    done: impl Fn(Result<Retained<WKWebExtension>, String>) + 'static,
) {
    let handler = RcBlock::new(move |extension: *mut WKWebExtension, error: *mut NSError| {
        // SAFETY: WebKit passes nil or valid objects.
        let (extension, error) = unsafe { (extension.as_ref(), error.as_ref()) };
        match extension {
            Some(extension) => done(Ok(extension.retain_ref())),
            None => done(Err(
                error.map_or_else(|| tr!("extensions-error-unknown"), error_text)
            )),
        }
    });
    let path_text = NSString::from_str(&path.to_string_lossy());
    // SAFETY: WebKit calls the completion handler on the main thread (WKWebExtension is main-thread only).
    unsafe {
        if *source == Source::Safari {
            let Some(bundle) = NSBundle::bundleWithPath(&path_text) else {
                handler.call((std::ptr::null_mut(), std::ptr::null_mut()));
                return;
            };
            WKWebExtension::extensionWithAppExtensionBundle_completionHandler(
                &bundle, &handler, mtm,
            );
        } else {
            let url = NSURL::fileURLWithPath(&path_text);
            WKWebExtension::extensionWithResourceBaseURL_completionHandler(&url, &handler, mtm);
        }
    }
}

trait RetainRef {
    fn retain_ref(&self) -> Retained<Self>;
}

impl<T: objc2::Message> RetainRef for T {
    fn retain_ref(&self) -> Retained<Self> {
        self.retain()
    }
}

pub(crate) fn installed_controllers() -> Vec<(String, Retained<WKWebExtensionController>)> {
    STATE.with(|s| {
        s.borrow()
            .controllers
            .iter()
            .map(|(k, c)| (k.clone(), c.clone()))
            .collect()
    })
}

pub(crate) fn controller(key: &str) -> Option<Retained<WKWebExtensionController>> {
    STATE.with(|s| s.borrow().controllers.get(key).cloned())
}

pub(crate) fn key_of_controller(controller: &WKWebExtensionController) -> Option<String> {
    STATE.with(|s| {
        s.borrow()
            .controllers
            .iter()
            .find(|(_, c)| std::ptr::eq(&raw const ***c, controller))
            .map(|(k, _)| k.clone())
    })
}

/// Noctis's ID for the extension, stored in the context's uniqueIdentifier.
pub(crate) fn id_of_context(context: &WKWebExtensionContext) -> String {
    // SAFETY: Only reads the string set at load time.
    unsafe { context.uniqueIdentifier() }.to_string()
}

/// Contexts of extensions enabled for `key`, in install order.
pub(crate) fn contexts(key: &str) -> Vec<(Installed, Retained<WKWebExtensionContext>)> {
    let Some(controller) = controller(key) else {
        return Vec::new();
    };
    installed()
        .into_iter()
        .filter_map(|entry| {
            let extension = extension(&entry.id)?;
            // SAFETY: Only looks up the context of a loaded extension.
            let context = unsafe { controller.extensionContextForExtension(&extension) }?;
            Some((entry, context))
        })
        .collect()
}

/// Attaches `key`'s controller (created if needed) to a web view configuration. `store` is the space's
/// data store, used both for tab data seen by extension APIs (cookies etc.) and for extension pages
/// (background, popup, options).
pub(crate) fn attach(
    mtm: MainThreadMarker,
    configuration: &WKWebViewConfiguration,
    key: &str,
    store: &WKWebsiteDataStore,
) {
    let controller = controller(key).unwrap_or_else(|| make_controller(mtm, key, store));
    // SAFETY: Sets the controller on a freshly created configuration on the main thread.
    unsafe { configuration.setWebExtensionController(Some(&controller)) };
}

/// Data store for extension pages (background, popup, options): a dedicated one for Personal,
/// the space's own store otherwise.
fn pages_store(
    mtm: MainThreadMarker,
    key: &str,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebsiteDataStore> {
    if key == crate::space::PERSONAL_ID
        && let Some(pages) = personal_pages_store(mtm)
    {
        return pages;
    }
    store.retain()
}

/// Dedicated data store for Personal's extension pages (`None` for the temporary profile).
/// It is separate from the space's store, so clearing browsing data must clear it too.
pub(crate) fn personal_pages_store(mtm: MainThreadMarker) -> Option<Retained<WKWebsiteDataStore>> {
    if crate::profile::is_temporary() {
        return None;
    }
    let id = NSUUID::initWithUUIDString(
        <NSUUID as objc2::AnyThread>::alloc(),
        &NSString::from_str(PERSONAL_PAGES_STORE_ID),
    )?;
    // SAFETY: Fetches a data store by ID on the main thread.
    Some(unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm) })
}

/// Determines where the controller's storage (chrome.storage etc.) lives.
fn controller_configuration(
    mtm: MainThreadMarker,
    key: &str,
) -> Retained<WKWebExtensionControllerConfiguration> {
    // SAFETY: Creates a configuration on the main thread.
    unsafe {
        if crate::profile::is_temporary() || key == PRIVATE_KEY {
            WKWebExtensionControllerConfiguration::nonPersistentConfiguration(mtm)
        } else {
            match crate::webkit::space_store_id(key) {
                Some(id) => {
                    WKWebExtensionControllerConfiguration::configurationWithIdentifier(&id, mtm)
                }
                None => WKWebExtensionControllerConfiguration::defaultConfiguration(mtm),
            }
        }
    }
}

fn make_controller(
    mtm: MainThreadMarker,
    key: &str,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebExtensionController> {
    // SAFETY: Creates the configuration and controller and sets the delegate on the main thread.
    // The delegate lives in a thread_local until the app exits.
    let controller = unsafe {
        let configuration = controller_configuration(mtm, key);
        configuration.setDefaultWebsiteDataStore(Some(store));
        // Without this, extension pages run in the default data store (Personal's), mixing data from other
        // spaces, the temporary profile and private windows, and ITP removes background registrations and stops them.
        let page_configuration = configuration.webViewConfiguration();
        page_configuration.setWebsiteDataStore(&pages_store(mtm, key, store));
        configuration.setWebViewConfiguration(Some(&page_configuration));
        let controller = WKWebExtensionController::initWithConfiguration(
            WKWebExtensionController::alloc(mtm),
            &configuration,
        );
        controller.setDelegate(Some(ProtocolObject::from_ref(
            &*crate::window::extension_bridge::delegate(mtm),
        )));
        controller
    };
    STATE.with(|s| {
        s.borrow_mut()
            .controllers
            .insert(key.to_owned(), controller.clone());
    });
    for entry in installed() {
        load_context_if_enabled(&controller, &entry.id, key);
    }
    controller
}

/// Adds the extension to the controller if it is enabled for `key` and loaded.
fn load_context_if_enabled(controller: &WKWebExtensionController, id: &str, key: &str) {
    let enabled = installed()
        .iter()
        .any(|entry| entry.id == id && entry.is_enabled(key));
    let Some(extension) = extension(id) else {
        return;
    };
    // SAFETY: Creates and loads a context on the main thread.
    unsafe {
        if !enabled
            || controller
                .extensionContextForExtension(&extension)
                .is_some()
        {
            return;
        }
        let context = WKWebExtensionContext::contextForExtension(&extension);
        context.setUniqueIdentifier(&NSString::from_str(id));
        // Otherwise the base URL is random per launch, and data saved by extension pages (localStorage etc.)
        // can't be read on the next launch.
        if let Some(base) =
            NSURL::URLWithString(&NSString::from_str(&format!("{EXTENSION_SCHEME}://{id}/")))
        {
            context.setBaseURL(&base);
        }
        context.setInspectable(true);
        context.setInspectionName(extension.displayName().as_deref());
        // The user approved the full list at install time, so grant all requested permissions and sites.
        for permission in &extension.requestedPermissions() {
            context.setPermissionStatus_forPermission(
                WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                &permission,
            );
        }
        let allowed_sites = installed()
            .into_iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.allowed_sites);
        if let Some(hosts) = allowed_sites {
            for host in hosts {
                if let Some(pattern) = WKWebExtensionMatchPattern::matchPatternWithScheme_host_path(
                    &NSString::from_str("*"),
                    &NSString::from_str(&host),
                    &NSString::from_str("/*"),
                    controller.mtm(),
                ) {
                    context.setPermissionStatus_forMatchPattern(
                        WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                        &pattern,
                    );
                }
            }
        } else {
            for pattern in &extension.requestedPermissionMatchPatterns() {
                context.setPermissionStatus_forMatchPattern(
                    WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                    &pattern,
                );
            }
        }
        // WebKit treats pages in non-persistent data stores as private. The temporary profile uses only
        // non-persistent stores, so without this content scripts would never be injected.
        context.setHasAccessToPrivateData(key == PRIVATE_KEY || crate::profile::is_temporary());
        if let Err(error) = controller.loadExtensionContext_error(&context) {
            eprintln!(
                "noctis: could not enable extension {id}: {}",
                error_text(&error)
            );
        }
    }
}

fn unload_context(controller: &WKWebExtensionController, id: &str) {
    let Some(extension) = extension(id) else {
        return;
    };
    // SAFETY: Unloads a loaded context on the main thread.
    unsafe {
        if let Some(context) = controller.extensionContextForExtension(&extension) {
            let _ = controller.unloadExtensionContext_error(&context);
        }
    }
}

fn update_entry(id: &str, change: impl FnOnce(&mut Installed)) {
    STATE.with(|s| {
        if let Some(entry) = s.borrow_mut().installed.iter_mut().find(|e| e.id == id) {
            change(entry);
        }
    });
    save_registry();
}

pub(crate) fn set_enabled(id: &str, key: &str, enabled: bool) {
    update_entry(id, |entry| {
        if key == PRIVATE_KEY {
            entry.private = enabled;
        } else {
            entry.disabled_spaces.retain(|s| s != key);
            if !enabled {
                entry.disabled_spaces.push(key.to_owned());
            }
        }
    });
    if let Some(controller) = controller(key) {
        if enabled {
            load_context_if_enabled(&controller, id, key);
        } else {
            unload_context(&controller, id);
        }
    }
    crate::window::extensions_changed();
}

/// `None` lets the extension access every site it requests; otherwise only `hosts`.
pub(crate) fn set_allowed_sites(id: &str, hosts: Option<Vec<String>>) {
    update_entry(id, |entry| entry.allowed_sites = hosts);
    for (key, controller) in installed_controllers() {
        unload_context(&controller, id);
        load_context_if_enabled(&controller, id, &key);
    }
    crate::window::extensions_changed();
}

/// Adds `host` to the extension's allowed sites.
pub(crate) fn allow_site(id: &str, host: &str) {
    let Some(mut hosts) = installed()
        .into_iter()
        .find(|e| e.id == id)
        .and_then(|e| e.allowed_sites)
    else {
        return;
    };
    if !hosts.iter().any(|h| h == host) {
        hosts.push(host.to_owned());
        hosts.sort();
    }
    set_allowed_sites(id, Some(hosts));
}

/// Whether the extension, limited to allowed sites, asks for `url`'s site without having it.
pub(crate) fn wants_site(entry: &Installed, url: &NSURL) -> bool {
    let (Some(hosts), Some(extension)) = (&entry.allowed_sites, extension(&entry.id)) else {
        return false;
    };
    let Some(host) = url.host().map(|h| h.to_string()) else {
        return false;
    };
    if hosts.contains(&host) {
        return false;
    }
    // SAFETY: Reads the requested patterns of a loaded extension and matches a URL.
    unsafe {
        extension
            .allRequestedMatchPatterns()
            .iter()
            .any(|pattern| pattern.matchesURL(Some(url)))
    }
}

pub(crate) fn set_pinned(id: &str, pinned: bool) {
    update_entry(id, |entry| entry.pinned = pinned);
    crate::window::extensions_changed();
}

/// Adds an extension enabled in all spaces; `extension` is the copy loaded for inspection.
pub(crate) fn add(entry: Installed, extension: Retained<WKWebExtension>) {
    let id = entry.id.clone();
    // When reinstalling, unload the old version from every controller first.
    for (_, controller) in installed_controllers() {
        unload_context(&controller, &id);
    }
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.installed.retain(|e| e.id != id);
        state.installed.push(entry);
        state.loaded.insert(id.clone(), extension);
        state.failed.remove(&id);
    });
    save_registry();
    for (key, controller) in installed_controllers() {
        load_context_if_enabled(&controller, &id, &key);
    }
    crate::window::extensions_changed();
}

/// Swaps in a new version; the caller has already replaced the files.
pub(crate) fn replace(id: &str, version: &str, extension: Retained<WKWebExtension>) {
    for (_, controller) in installed_controllers() {
        unload_context(&controller, id);
    }
    update_entry(id, |entry| version.clone_into(&mut entry.version));
    STATE.with(|s| s.borrow_mut().loaded.insert(id.to_owned(), extension));
    for (key, controller) in installed_controllers() {
        load_context_if_enabled(&controller, id, &key);
    }
    crate::window::extensions_changed();
}

pub(crate) fn set_checked_at(id: &str, time: u64) {
    update_entry(id, |entry| entry.checked_at = time);
}

pub(crate) fn skipped_version(id: &str) -> Option<String> {
    installed()
        .into_iter()
        .find(|e| e.id == id)
        .and_then(|e| e.skipped_version)
}

/// Requested permissions and match patterns, sorted.
pub(crate) fn requested_access(extension: &WKWebExtension) -> (Vec<String>, Vec<String>) {
    // SAFETY: Only reads values of a loaded extension.
    let (mut permissions, mut sites): (Vec<String>, Vec<String>) = unsafe {
        (
            extension
                .requestedPermissions()
                .iter()
                .map(|p| p.to_string())
                .collect(),
            extension
                .requestedPermissionMatchPatterns()
                .iter()
                .map(|p| p.string().to_string())
                .collect(),
        )
    };
    permissions.sort();
    sites.sort();
    (permissions, sites)
}

/// Sites and permissions `new` requests that the installed version does not. Everything counts as
/// added when the installed version could not be loaded.
pub(crate) fn added_access(id: &str, new: &WKWebExtension) -> (Vec<String>, Vec<String>) {
    let (permissions, sites) = requested_access(new);
    let (old_permissions, old_sites) = extension(id).map_or_default(|e| requested_access(&e));
    (
        sites
            .into_iter()
            .filter(|s| !old_sites.contains(s))
            .collect(),
        permissions
            .into_iter()
            .filter(|p| !old_permissions.contains(p))
            .collect(),
    )
}

pub(crate) fn hold_update(id: &str, update: HeldUpdate) {
    let previous = STATE.with(|s| s.borrow_mut().updates.insert(id.to_owned(), update));
    if let Some(previous) = previous {
        previous.pending.discard();
    }
    crate::window::extensions_changed();
}

/// The held update's version and added sites and permissions.
pub(crate) fn held_update(id: &str) -> Option<(String, Vec<String>, Vec<String>)> {
    STATE.with(|s| {
        s.borrow()
            .updates
            .get(id)
            .map(|u| (u.version.clone(), u.sites.clone(), u.permissions.clone()))
    })
}

/// Installs the held update, granting what it asks for.
pub(crate) fn accept_update(mtm: MainThreadMarker, id: &str) {
    let Some(update) = STATE.with(|s| s.borrow_mut().updates.remove(id)) else {
        return;
    };
    let Some(path) = installed().into_iter().find(|e| e.id == id).map(|e| e.path) else {
        update.pending.discard();
        return;
    };
    update_entry(id, |entry| {
        entry.skipped_version = None;
        entry.checked_at = install::now();
    });
    install::apply_update(mtm, id, &path, update.pending, update.version);
    crate::window::extensions_changed();
}

/// Keeps the installed version and stops offering the held one.
pub(crate) fn decline_update(id: &str) {
    let Some(update) = STATE.with(|s| s.borrow_mut().updates.remove(id)) else {
        return;
    };
    update_entry(id, |entry| {
        entry.skipped_version = Some(update.version.clone());
        entry.checked_at = install::now();
    });
    update.pending.discard();
    crate::window::extensions_changed();
}

/// Uninstalls, deleting files Noctis placed; Safari extensions belong to their app and are kept.
pub(crate) fn remove(mtm: MainThreadMarker, id: &str) {
    for (_, controller) in installed_controllers() {
        unload_context(&controller, id);
    }
    remove_data(mtm, id);
    let (removed, update) = STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.loaded.remove(id);
        state.failed.remove(id);
        let update = state.updates.remove(id);
        let removed = state
            .installed
            .iter()
            .position(|e| e.id == id)
            .map(|index| state.installed.remove(index));
        (removed, update)
    });
    if let Some(update) = update {
        update.pending.discard();
    }
    if let Some(entry) = removed
        && entry.source != Source::Safari
    {
        let _ = if entry.path.is_dir() {
            std::fs::remove_dir_all(&entry.path)
        } else {
            std::fs::remove_file(&entry.path)
        };
    }
    save_registry();
    crate::window::extensions_changed();
}

/// Removes the extension's storage (chrome.storage etc.) from every space's controller.
/// Extension page data (localStorage etc.) can't be removed via the API, so `purge::run` deletes it
/// from disk on the next launch. Doesn't wait for completion; a reinstall gets a new ID anyway.
fn remove_data(mtm: MainThreadMarker, id: &str) {
    // Create controllers for spaces that don't have one yet just to clear them (persistent ones only).
    let mut controllers: Vec<_> = installed_controllers()
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    if !crate::profile::is_temporary() {
        for space in crate::space::all() {
            if controller(&space.id).is_none() {
                // SAFETY: Creates a controller from a configuration on the main thread, without a delegate.
                controllers.push(unsafe {
                    WKWebExtensionController::initWithConfiguration(
                        WKWebExtensionController::alloc(mtm),
                        &controller_configuration(mtm, &space.id),
                    )
                });
            }
        }
    }
    for controller in controllers {
        remove_controller_data(mtm, &controller, id);
    }
}

fn remove_controller_data(mtm: MainThreadMarker, controller: &WKWebExtensionController, id: &str) {
    let id = id.to_owned();
    let target = controller.retain();
    let fetched = RcBlock::new(
        move |records: std::ptr::NonNull<NSArray<WKWebExtensionDataRecord>>| {
            // SAFETY: WebKit calls this on the main thread with an array of records.
            let records = unsafe { records.as_ref() };
            let matching: Vec<_> = records
                .iter()
                .filter(|record| {
                    // SAFETY: Only reads the record's ID.
                    unsafe { record.uniqueIdentifier() }.to_string() == id
                })
                .collect();
            if matching.is_empty() {
                return;
            }
            let done = RcBlock::new(|| {});
            // SAFETY: Removes data of fetched records on the main thread; `target` keeps the controller alive.
            unsafe {
                target.removeDataOfTypes_fromDataRecords_completionHandler(
                    &WKWebExtensionController::allExtensionDataTypes(mtm),
                    &NSArray::from_retained_slice(&matching),
                    &done,
                );
            }
        },
    );
    // SAFETY: Fetches records of all types on the main thread.
    unsafe {
        controller.fetchDataRecordsOfTypes_completionHandler(
            &WKWebExtensionController::allExtensionDataTypes(mtm),
            &fetched,
        );
    }
}

pub(crate) fn forget_space(space: &str) {
    STATE.with(|s| s.borrow_mut().controllers.remove(space));
}

pub(crate) fn new_id() -> String {
    NSUUID::new().UUIDString().to_string().to_lowercase()
}

/// Permissions in manifest.json's permissions that the extension requests but WebKit didn't accept.
pub(crate) fn unsupported_permissions(extension: &WKWebExtension) -> Vec<String> {
    // SAFETY: Only reads values of a loaded extension.
    let (manifest, granted, patterns) = unsafe {
        (
            extension.manifest(),
            extension.requestedPermissions(),
            extension.allRequestedMatchPatterns(),
        )
    };
    let granted: Vec<String> = granted.iter().map(|p| p.to_string()).collect();
    // SAFETY: Only reads values of a loaded extension.
    let patterns: Vec<String> = patterns
        .iter()
        .map(|p| unsafe { p.string() }.to_string())
        .collect();
    let mut unsupported = Vec::new();
    for key in ["permissions", "optional_permissions"] {
        let Some(list) = manifest
            .objectForKey(&NSString::from_str(key))
            .and_then(|v| v.downcast::<objc2_foundation::NSArray>().ok())
        else {
            continue;
        };
        for item in &list {
            let Some(name) = item.downcast_ref::<NSString>().map(ToString::to_string) else {
                continue;
            };
            // Match patterns (<all_urls>, *://*/*) are not permissions.
            let is_pattern = name.contains("://") || name == "<all_urls>";
            if !is_pattern && !granted.contains(&name) && !patterns.contains(&name) {
                // SAFETY: Only reads values of a loaded extension.
                let optional = unsafe { extension.optionalPermissions() };
                if !optional.iter().any(|p| p.to_string() == name) {
                    unsupported.push(name);
                }
            }
        }
    }
    unsupported.sort();
    unsupported.dedup();
    unsupported
}
