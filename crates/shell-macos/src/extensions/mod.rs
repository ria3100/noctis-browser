// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web extensions (WebKit's WKWebExtension).
//!
//! The installed list is saved to `~/Library/Application Support/noctis/Extensions/extensions.json`,
//! next to the extension files (ZIP or folder); Safari extensions are read in place from their app.
//!
//! Extension settings and storage are per profile, so each profile gets its own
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

use crate::space::{DataScope, ProfileId};

const REGISTRY_FILE: &str = "extensions.json";
const TEMPORARY_REGISTRY_EXTENSION: &str = "json.tmp";
const UNREADABLE_REGISTRY_EXTENSION: &str = "json.unreadable";

/// Extension pages are served from `webkit-extension://<extension id>/`.
pub(crate) const EXTENSION_SCHEME: &str = "webkit-extension";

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
    /// Profiles where it is disabled; storing these keeps it enabled in newly created profiles.
    pub(crate) disabled_profiles: Vec<ProfileId>,
    pub(crate) private: bool,
    /// Shows a toolbar button; unpinned ones are reached through the puzzle button menu.
    pub(crate) pinned: bool,
    /// Last update check, in UNIX seconds.
    pub(crate) checked_at: u64,
    /// Version the user chose not to update to because it asked for more access.
    pub(crate) skipped_version: Option<String>,
    /// Hosts the extension may access; `None` grants every site it requests.
    pub(crate) allowed_sites: Option<Vec<String>>,
    /// The permissions and match patterns the user approved (at install or in an accepted
    /// update); only those still requested are granted. `None` until recorded for an extension
    /// installed by an older version.
    pub(crate) approved: Option<Access>,
}

/// Permissions and match patterns, as text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Access {
    pub(crate) permissions: Vec<String>,
    pub(crate) sites: Vec<String>,
}

impl Access {
    /// What `requested` asks for beyond `self`.
    fn added_in(&self, requested: &Access) -> Access {
        Access {
            permissions: requested
                .permissions
                .iter()
                .filter(|p| !self.permissions.contains(p))
                .cloned()
                .collect(),
            sites: requested
                .sites
                .iter()
                .filter(|s| !self.sites.contains(s))
                .cloned()
                .collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.permissions.is_empty() && self.sites.is_empty()
    }

    fn to_json(&self) -> Value {
        json!({ "permissions": self.permissions, "sites": self.sites })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let list = |key: &str| -> Option<Vec<String>> {
            Some(
                value
                    .get(key)?
                    .as_array()?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            )
        };
        Some(Self {
            permissions: list("permissions")?,
            sites: list("sites")?,
        })
    }
}

impl Installed {
    pub(crate) fn is_enabled(&self, scope: &DataScope) -> bool {
        match scope {
            DataScope::Private => self.private,
            DataScope::Profile(profile) => !self.disabled_profiles.contains(profile),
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
            "disabledProfiles": self.disabled_profiles,
            "private": self.private,
            "pinned": self.pinned,
            "checkedAt": self.checked_at,
            "skippedVersion": self.skipped_version,
            "allowedSites": self.allowed_sites,
            "approved": self.approved.as_ref().map(Access::to_json),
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
            disabled_profiles: value
                .get("disabledProfiles")
                .and_then(Value::as_array)
                .map_or_default(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(ProfileId::new)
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
            approved: value.get("approved").and_then(Access::from_json),
        })
    }
}

#[derive(Default)]
struct State {
    installed: Vec<Installed>,
    loaded: HashMap<String, Retained<WKWebExtension>>,
    /// Load errors, shown in settings.
    failed: HashMap<String, String>,
    /// Per profile, plus private.
    controllers: HashMap<DataScope, Retained<WKWebExtensionController>>,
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

/// At launch: reads the list and starts loading; each profile enables extensions as they finish loading.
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

/// Once loaded, adds it to the controllers of profiles where it is enabled.
fn load_extension(mtm: MainThreadMarker, entry: &Installed) {
    let id = entry.id.clone();
    open_extension(
        mtm,
        &entry.source,
        &entry.path,
        move |result| match result {
            Ok(extension) => {
                review_access(&id, &extension);
                STATE.with(|s| {
                    let mut state = s.borrow_mut();
                    state.failed.remove(&id);
                    state.loaded.insert(id.clone(), extension);
                });
                for (scope, controller) in installed_controllers() {
                    load_context_if_enabled(&controller, &id, &scope);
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

pub(crate) fn installed_controllers() -> Vec<(DataScope, Retained<WKWebExtensionController>)> {
    STATE.with(|s| {
        s.borrow()
            .controllers
            .iter()
            .map(|(k, c)| (k.clone(), c.clone()))
            .collect()
    })
}

pub(crate) fn controller(scope: &DataScope) -> Option<Retained<WKWebExtensionController>> {
    STATE.with(|s| s.borrow().controllers.get(scope).cloned())
}

pub(crate) fn scope_of_controller(controller: &WKWebExtensionController) -> Option<DataScope> {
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

/// Contexts of extensions enabled for `scope`, in install order.
pub(crate) fn contexts(scope: &DataScope) -> Vec<(Installed, Retained<WKWebExtensionContext>)> {
    let Some(controller) = controller(scope) else {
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

/// Attaches `scope`'s controller (created if needed) to a web view configuration. `store` is the
/// profile's data store, used both for tab data seen by extension APIs (cookies etc.) and for
/// extension pages (background, popup, options).
pub(crate) fn attach(
    mtm: MainThreadMarker,
    configuration: &WKWebViewConfiguration,
    scope: &DataScope,
    store: &WKWebsiteDataStore,
) {
    let controller = controller(scope).unwrap_or_else(|| make_controller(mtm, scope, store));
    // SAFETY: Sets the controller on a freshly created configuration on the main thread.
    unsafe { configuration.setWebExtensionController(Some(&controller)) };
}

/// Determines where the controller's storage (chrome.storage etc.) lives.
fn controller_configuration(
    mtm: MainThreadMarker,
    scope: &DataScope,
) -> Retained<WKWebExtensionControllerConfiguration> {
    let id = scope
        .profile()
        .filter(|_| !crate::profile::is_temporary())
        .and_then(crate::webkit::profile_store_id);
    // SAFETY: Creates a configuration on the main thread.
    unsafe {
        match id {
            Some(id) => {
                WKWebExtensionControllerConfiguration::configurationWithIdentifier(&id, mtm)
            }
            None => WKWebExtensionControllerConfiguration::nonPersistentConfiguration(mtm),
        }
    }
}

fn make_controller(
    mtm: MainThreadMarker,
    scope: &DataScope,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebExtensionController> {
    // SAFETY: Creates the configuration and controller and sets the delegate on the main thread.
    // The delegate lives in a thread_local until the app exits.
    let controller = unsafe {
        let configuration = controller_configuration(mtm, scope);
        configuration.setDefaultWebsiteDataStore(Some(store));
        // Without this, extension pages run in the default data store, mixing data from other
        // profiles, the temporary profile and private windows, and ITP removes background registrations and stops them.
        let page_configuration = configuration.webViewConfiguration();
        page_configuration.setWebsiteDataStore(store);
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
            .insert(scope.clone(), controller.clone());
    });
    for entry in installed() {
        load_context_if_enabled(&controller, &entry.id, scope);
    }
    controller
}

/// Adds the extension to the controller if it is enabled for `scope` and loaded.
fn load_context_if_enabled(controller: &WKWebExtensionController, id: &str, scope: &DataScope) {
    let enabled = installed()
        .iter()
        .any(|entry| entry.id == id && entry.is_enabled(scope));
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
        // Only what the user approved and the extension still requests.
        let entry = installed().into_iter().find(|entry| entry.id == id);
        let requested = requested_access(&extension);
        let granted = entry
            .as_ref()
            .and_then(|entry| entry.approved.as_ref())
            .map_or_else(Access::default, |approved| {
                granted_access(approved, &requested)
            });
        for permission in &extension.requestedPermissions() {
            if granted.permissions.contains(&permission.to_string()) {
                context.setPermissionStatus_forPermission(
                    WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                    &permission,
                );
            }
        }
        let allowed_sites = entry.and_then(|entry| entry.allowed_sites);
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
                if granted.sites.contains(&pattern.string().to_string()) {
                    context.setPermissionStatus_forMatchPattern(
                        WKWebExtensionContextPermissionStatus::GrantedExplicitly,
                        &pattern,
                    );
                }
            }
        }
        // WebKit treats pages in non-persistent data stores as private. The temporary profile uses only
        // non-persistent stores, so without this content scripts would never be injected.
        context.setHasAccessToPrivateData(
            *scope == DataScope::Private || crate::profile::is_temporary(),
        );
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

pub(crate) fn set_enabled(id: &str, scope: &DataScope, enabled: bool) {
    update_entry(id, |entry| match scope {
        DataScope::Private => entry.private = enabled,
        DataScope::Profile(profile) => {
            entry.disabled_profiles.retain(|p| p != profile);
            if !enabled {
                entry.disabled_profiles.push(profile.clone());
            }
        }
    });
    if let Some(controller) = controller(scope) {
        if enabled {
            load_context_if_enabled(&controller, id, scope);
        } else {
            unload_context(&controller, id);
        }
    }
    crate::window::extensions_changed();
}

/// `None` lets the extension access every site it requests; otherwise only `hosts`.
pub(crate) fn set_allowed_sites(id: &str, hosts: Option<Vec<String>>) {
    update_entry(id, |entry| entry.allowed_sites = hosts);
    for (scope, controller) in installed_controllers() {
        unload_context(&controller, id);
        load_context_if_enabled(&controller, id, &scope);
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
    for (scope, controller) in installed_controllers() {
        load_context_if_enabled(&controller, &id, &scope);
    }
    crate::window::extensions_changed();
}

/// Swaps in a new version; the caller has already replaced the files.
pub(crate) fn replace(id: &str, version: &str, extension: Retained<WKWebExtension>) {
    for (_, controller) in installed_controllers() {
        unload_context(&controller, id);
    }
    let approved = requested_access(&extension);
    update_entry(id, |entry| {
        version.clone_into(&mut entry.version);
        entry.approved = Some(approved);
    });
    STATE.with(|s| s.borrow_mut().loaded.insert(id.to_owned(), extension));
    for (scope, controller) in installed_controllers() {
        load_context_if_enabled(&controller, id, &scope);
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

/// At load: records what an extension from an older version requests as approved, once; holds
/// what a Safari extension, which its app can change at any time, now requests beyond what was
/// approved, for the user to review like a store update (until then it runs without it).
fn review_access(id: &str, extension: &WKWebExtension) {
    let Some(entry) = installed().into_iter().find(|e| e.id == id) else {
        return;
    };
    let requested = requested_access(extension);
    let Some(approved) = entry.approved else {
        update_entry(id, |entry| entry.approved = Some(requested));
        return;
    };
    let added = approved.added_in(&requested);
    // SAFETY: Only reads a value of a loaded extension.
    let version = unsafe { extension.version() }.map_or_else(String::new, |v| v.to_string());
    if entry.source != Source::Safari
        || added.is_empty()
        || entry.skipped_version.as_deref() == Some(version.as_str())
    {
        return;
    }
    hold_update(
        id,
        HeldUpdate {
            version,
            sites: added.sites,
            permissions: added.permissions,
            pending: install::Pending::in_place(&entry.path, extension),
        },
    );
}

/// The approved part of what an extension requests (both as from `requested_access`).
fn granted_access(approved: &Access, requested: &Access) -> Access {
    let added = approved.added_in(requested);
    Access {
        permissions: requested
            .permissions
            .iter()
            .filter(|p| !added.permissions.contains(p))
            .cloned()
            .collect(),
        sites: requested
            .sites
            .iter()
            .filter(|s| !added.sites.contains(s))
            .cloned()
            .collect(),
    }
}

/// Requested permissions and match patterns, sorted.
pub(crate) fn requested_access(extension: &WKWebExtension) -> Access {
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
    Access { permissions, sites }
}

/// Sites and permissions `new` requests that the installed version does not. Everything counts as
/// added when the installed version could not be loaded.
pub(crate) fn added_access(id: &str, new: &WKWebExtension) -> (Vec<String>, Vec<String>) {
    let old = extension(id).map_or_default(|e| requested_access(&e));
    let added = old.added_in(&requested_access(new));
    (added.sites, added.permissions)
}

pub(crate) fn hold_update(id: &str, update: HeldUpdate) {
    let previous = STATE.with(|s| s.borrow_mut().updates.insert(id.to_owned(), update));
    if let Some(previous) = previous {
        previous.pending.discard();
    }
    crate::window::extensions_changed();
}

/// The held update's version and added sites and permissions, and whether it is already in
/// place (a Safari extension its app updated) rather than a download waiting to be installed.
pub(crate) fn held_update(id: &str) -> Option<(String, Vec<String>, Vec<String>, bool)> {
    STATE.with(|s| {
        s.borrow().updates.get(id).map(|u| {
            (
                u.version.clone(),
                u.sites.clone(),
                u.permissions.clone(),
                u.pending.source == Source::Safari,
            )
        })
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
    if update.pending.source == Source::Safari {
        // Already in place: approve what it requests and load it again with that.
        replace(id, &update.version, update.pending.extension);
    } else {
        install::apply_update(mtm, id, &path, update.pending, update.version);
    }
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

/// Removes the extension's storage (chrome.storage etc.) from every profile's controller.
/// Extension page data (localStorage etc.) can't be removed via the API, so `purge::run` deletes it
/// from disk on the next launch. Doesn't wait for completion; a reinstall gets a new ID anyway.
fn remove_data(mtm: MainThreadMarker, id: &str) {
    // Create controllers for profiles that don't have one yet just to clear them (persistent ones only).
    let mut controllers: Vec<_> = installed_controllers()
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    if !crate::profile::is_temporary() {
        for profile in crate::space::profiles() {
            let scope = DataScope::Profile(profile);
            if controller(&scope).is_none() {
                // SAFETY: Creates a controller from a configuration on the main thread, without a delegate.
                controllers.push(unsafe {
                    WKWebExtensionController::initWithConfiguration(
                        WKWebExtensionController::alloc(mtm),
                        &controller_configuration(mtm, &scope),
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

pub(crate) fn forget_profile(profile: &ProfileId) {
    STATE.with(|s| {
        s.borrow_mut()
            .controllers
            .remove(&DataScope::Profile(profile.clone()))
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn access(permissions: &[&str], sites: &[&str]) -> Access {
        Access {
            permissions: permissions.iter().map(|p| (*p).to_owned()).collect(),
            sites: sites.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn only_approved_access_that_is_still_requested_is_granted() {
        let approved = access(&["storage", "tabs"], &["*://a.test/*"]);
        let requested = access(&["storage", "cookies"], &["*://a.test/*", "<all_urls>"]);
        assert_eq!(
            granted_access(&approved, &requested),
            access(&["storage"], &["*://a.test/*"])
        );
        assert_eq!(
            approved.added_in(&requested),
            access(&["cookies"], &["<all_urls>"])
        );
        assert!(approved.added_in(&approved).is_empty());
    }

    #[test]
    fn approved_access_is_saved() {
        let entry = Installed {
            id: "x".into(),
            source: Source::Safari,
            path: PathBuf::from("/Applications/A.app/Contents/PlugIns/E.appex"),
            version: "1".into(),
            disabled_profiles: Vec::new(),
            private: false,
            pinned: false,
            checked_at: 0,
            skipped_version: None,
            allowed_sites: None,
            approved: Some(access(&["tabs"], &["*://a.test/*"])),
        };
        let back = Installed::from_json(&entry.to_json()).unwrap();
        assert_eq!(back.approved, entry.approved);
        let mut old = entry.to_json();
        old.as_object_mut().unwrap().remove("approved");
        assert_eq!(
            Installed::from_json(&old).unwrap().approved,
            None,
            "older registry"
        );
    }
}
