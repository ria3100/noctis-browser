// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Installing and updating extensions.
//!
//! - Chrome Web Store: takes the extension ID from the store URL and downloads the .crx from
//!   Google's update endpoint. A .crx is a ZIP with a signature header, which is stripped.
//! - Files: .crx, ZIP or folder.
//! - Safari extensions: .appex bundles (point com.apple.Safari.web-extension) in installed apps.
//!
//! Each is loaded first to show its name and permissions, and added only after consent
//! (`Pending` → `commit`).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, Message};
use objc2_foundation::{
    NSBundle, NSData, NSDictionary, NSError, NSOperationQueue, NSString, NSTimer, NSURL,
    NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};
use objc2_web_kit::WKWebExtension;

use super::{Installed, Source};

/// Chrome version reported to the Web Store; some extensions won't download for old versions.
const CHROME_VERSION: &str = "140.0";

/// Seconds.
const UPDATE_INTERVAL: u64 = 24 * 60 * 60;

/// Seconds after launch before the first update check, to stay clear of startup work.
const UPDATE_DELAY: f64 = 30.0;

/// Where to look for Safari extensions; relative paths are under HOME.
const APPLICATION_DIRECTORIES: [&str; 2] = ["/Applications", "Applications"];

const SAFARI_EXTENSION_POINT: &str = "com.apple.Safari.web-extension";

/// Appended to an installed copy while its replacement loads.
const PREVIOUS_SUFFIX: &str = ".previous";

/// An extension loaded and awaiting the user's confirmation.
pub(crate) struct Pending {
    pub(crate) source: Source,
    /// Loaded file; except for Safari extensions, a temporary file moved into place on commit.
    path: PathBuf,
    pub(crate) extension: Retained<WKWebExtension>,
}

impl Pending {
    /// A Safari extension as its app installed it, for reviewing what it now requests.
    pub(crate) fn in_place(path: &Path, extension: &WKWebExtension) -> Self {
        Self {
            source: Source::Safari,
            path: path.to_owned(),
            extension: extension.retain(),
        }
    }

    pub(crate) fn discard(self) {
        if self.source != Source::Safari {
            remove_path(&self.path);
        }
    }
}

fn remove_path(path: &Path) {
    let _ = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Extension ID (32 chars of a–p) from a Chrome Web Store URL or a bare ID.
pub(crate) fn store_id(input: &str) -> Option<String> {
    let is_id = |s: &str| s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b));
    let input = input.trim();
    if is_id(input) {
        return Some(input.to_owned());
    }
    let url = url::Url::parse(input).ok()?;
    let host = url.host_str()?;
    if host != "chromewebstore.google.com" && host != "chrome.google.com" {
        return None;
    }
    url.path_segments()?.find(|s| is_id(s)).map(str::to_owned)
}

fn crx_url(id: &str) -> String {
    format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={CHROME_VERSION}&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    )
}

/// The ZIP inside a .crx, without the header. `None` if the format is wrong.
pub(crate) fn crx_to_zip(bytes: &[u8]) -> Option<&[u8]> {
    let word = |at: usize| -> Option<usize> {
        let slice: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(slice)).ok()
    };
    if bytes.get(..4)? != b"Cr24" {
        return None;
    }
    let start = match word(4)? {
        // Version 2: public key length and signature length follow.
        2 => 16 + word(8)? + word(12)?,
        // Version 3: header length follows.
        3 => 12 + word(8)?,
        _ => return None,
    };
    bytes.get(start..)
}

const PENDING_PREFIX: &str = "pending-";

/// Removes downloads left from the last run: held updates and unanswered installs live only in
/// memory, and updates are downloaded again.
pub(crate) fn remove_leftover_pending() {
    let Some(entries) = super::directory().and_then(|d| std::fs::read_dir(d).ok()) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(PENDING_PREFIX)
        {
            remove_path(&entry.path());
        }
    }
}

fn pending_path(extension: &str) -> Option<PathBuf> {
    let directory = super::directory()?;
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory.join(format!("{PENDING_PREFIX}{}{extension}", super::new_id())))
}

/// Downloads `url`; `done` is called on the main thread.
fn download(url: &str, done: impl Fn(Result<Vec<u8>, String>) + 'static) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        done(Err(tr!("extensions-error-invalid-url")));
        return;
    };
    let handler = RcBlock::new(
        move |data: *mut NSData, _response: *mut NSURLResponse, error: *mut NSError| {
            // SAFETY: Called on the main queue; `data` and `error` are nil or valid objects.
            let (data, error) = unsafe { (data.as_ref(), error.as_ref()) };
            match (data, error) {
                (Some(data), None) => done(Ok(data.to_vec())),
                (_, Some(error)) => done(Err(error.localizedDescription().to_string())),
                (None, None) => done(Err(tr!("extensions-error-empty"))),
            }
        },
    );
    // SAFETY: Session without a delegate; the completion handler runs on the main queue.
    unsafe {
        let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
            &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
            None,
            Some(&NSOperationQueue::mainQueue()),
        );
        session
            .dataTaskWithURL_completionHandler(&url, &handler)
            .resume();
        // The session is released once its task finishes.
        session.finishTasksAndInvalidate();
    }
}

fn write_crx(bytes: &[u8]) -> Result<PathBuf, String> {
    let zip = crx_to_zip(bytes).ok_or_else(|| tr!("extensions-error-not-crx"))?;
    let path = pending_path(".zip").ok_or_else(|| tr!("extensions-error-temporary-file"))?;
    std::fs::write(&path, zip).map_err(|e| e.to_string())?;
    Ok(path)
}

fn open_pending(
    mtm: MainThreadMarker,
    source: Source,
    path: PathBuf,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    let source_for_open = source.clone();
    let path_for_open = path.clone();
    super::open_extension(
        mtm,
        &source_for_open,
        &path_for_open,
        move |result| match result {
            Ok(extension) => done(Ok(Pending {
                source: source.clone(),
                path: path.clone(),
                extension,
            })),
            Err(message) => {
                if source != Source::Safari {
                    remove_path(&path);
                }
                done(Err(message));
            }
        },
    );
}

pub(crate) fn from_store(
    mtm: MainThreadMarker,
    input: &str,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    let Some(id) = store_id(input) else {
        done(Err(tr!("extensions-error-not-store-url")));
        return;
    };
    let done = std::rc::Rc::new(done);
    download(&crx_url(&id), move |result| {
        let done = done.clone();
        match result.and_then(|bytes| write_crx(&bytes)) {
            Ok(path) => open_pending(mtm, Source::Store(id.clone()), path, move |r| done(r)),
            Err(message) => done(Err(message)),
        }
    });
}

pub(crate) fn from_file(
    mtm: MainThreadMarker,
    file: &Path,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    let copied = if file.is_dir() {
        pending_path("")
            .ok_or_else(|| tr!("extensions-error-temporary-folder"))
            .and_then(|to| match copy_folder(file, &to) {
                Ok(()) => Ok(to),
                Err(error) => {
                    remove_path(&to);
                    Err(error.message())
                }
            })
    } else {
        std::fs::read(file)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                if bytes.starts_with(b"Cr24") {
                    write_crx(&bytes)
                } else {
                    let to = pending_path(".zip")
                        .ok_or_else(|| tr!("extensions-error-temporary-file"))?;
                    std::fs::write(&to, bytes).map_err(|e| e.to_string())?;
                    Ok(to)
                }
            })
    };
    match copied {
        Ok(path) => open_pending(mtm, Source::File, path, done),
        Err(message) => done(Err(message)),
    }
}

/// Why a folder could not be copied; names are relative to the chosen folder.
#[derive(Debug)]
enum CopyError {
    Io(std::io::Error),
    /// A link that resolves outside the chosen folder.
    LinkOutside(PathBuf),
    /// A link to a folder that contains it.
    LinkLoop(PathBuf),
    /// Neither a file nor a folder (a named pipe, a socket, a device).
    NotFile(PathBuf),
}

impl From<std::io::Error> for CopyError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl CopyError {
    fn message(&self) -> String {
        match self {
            Self::Io(error) => error.to_string(),
            Self::LinkOutside(name) => {
                tr!(
                    "extensions-error-link-outside",
                    name = name.display().to_string()
                )
            }
            Self::LinkLoop(name) => {
                tr!(
                    "extensions-error-link-loop",
                    name = name.display().to_string()
                )
            }
            Self::NotFile(name) => {
                tr!(
                    "extensions-error-not-file",
                    name = name.display().to_string()
                )
            }
        }
    }
}

/// Copies the folder `from` to `to`. Links are followed only to files and folders inside `from`;
/// anything else stops the copy, leaving `to` for the caller to remove.
fn copy_folder(from: &Path, to: &Path) -> Result<(), CopyError> {
    let root = std::fs::canonicalize(from)?;
    copy_dir(&root, &root, to, &mut vec![root.clone()])
}

/// Copies the folder `dir` (canonical, inside `root`) to `to`; `ancestors` are the canonical
/// folders being copied, `dir` last.
fn copy_dir(
    root: &Path,
    dir: &Path,
    to: &Path,
    ancestors: &mut Vec<PathBuf>,
) -> Result<(), CopyError> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = || path.strip_prefix(root).unwrap_or(&path).to_owned();
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        let (source, metadata) = if kind.is_symlink() {
            let resolved = std::fs::canonicalize(&path)?;
            if !resolved.starts_with(root) {
                return Err(CopyError::LinkOutside(name()));
            }
            let metadata = std::fs::metadata(&resolved)?;
            (resolved, metadata)
        } else {
            (path.clone(), entry.metadata()?)
        };
        if metadata.is_dir() {
            if ancestors.contains(&source) {
                return Err(CopyError::LinkLoop(name()));
            }
            ancestors.push(source.clone());
            copy_dir(root, &source, &target, ancestors)?;
            ancestors.pop();
        } else if metadata.is_file() {
            std::fs::copy(&source, &target)?;
        } else {
            return Err(CopyError::NotFile(name()));
        }
    }
    Ok(())
}

pub(crate) fn from_safari(
    mtm: MainThreadMarker,
    appex: &Path,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    open_pending(mtm, Source::Safari, appex.to_owned(), done);
}

/// Safari extensions in installed apps: name and .appex path.
pub(crate) fn safari_extensions() -> Vec<(String, PathBuf)> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut found = Vec::new();
    for directory in APPLICATION_DIRECTORIES {
        let directory = if directory.starts_with('/') {
            PathBuf::from(directory)
        } else if let Some(home) = &home {
            home.join(directory)
        } else {
            continue;
        };
        let Ok(apps) = std::fs::read_dir(directory) else {
            continue;
        };
        for app in apps.flatten() {
            let Ok(plugins) = std::fs::read_dir(app.path().join("Contents/PlugIns")) else {
                continue;
            };
            for plugin in plugins.flatten() {
                let path = plugin.path();
                if let Some(name) = safari_extension_name(&path) {
                    found.push((name, path));
                }
            }
        }
    }
    found.sort();
    found
}

fn safari_extension_name(path: &Path) -> Option<String> {
    if path.extension()? != "appex" {
        return None;
    }
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(&path.to_string_lossy()))?;
    let info = bundle.infoDictionary()?;
    let point = info
        .objectForKey(&NSString::from_str("NSExtension"))?
        .downcast::<NSDictionary>()
        .ok()?
        .objectForKey(&*NSString::from_str("NSExtensionPointIdentifier"))?;
    if point.downcast_ref::<NSString>()?.to_string() != SAFARI_EXTENSION_POINT {
        return None;
    }
    let name = ["CFBundleDisplayName", "CFBundleName"]
        .iter()
        .find_map(|key| {
            info.objectForKey(&NSString::from_str(key))?
                .downcast::<NSString>()
                .ok()
        })
        .map_or_else(
            || {
                path.file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
            },
            |s| s.to_string(),
        );
    Some(name)
}

/// Moves a confirmed extension into place and adds it to the list; discards it on error.
pub(crate) fn commit(pending: Pending) -> Result<(), String> {
    let Some(mtm) = MainThreadMarker::new() else {
        pending.discard();
        return Err(tr!("extensions-error-unknown"));
    };
    let id = match &pending.source {
        Source::Store(store) => store.clone(),
        _ => super::new_id(),
    };
    let (path, previous) = if pending.source == Source::Safari {
        (pending.path.clone(), None)
    } else {
        let Some(directory) = super::directory() else {
            pending.discard();
            return Err(tr!("extensions-error-no-directory"));
        };
        let target = if pending.path.is_dir() {
            directory.join(&id)
        } else {
            directory.join(format!("{id}.zip"))
        };
        // Reinstalling the same extension replaces the previous copy.
        match replace_path(&pending.path, &target) {
            Ok(previous) => (target, previous),
            Err(error) => {
                pending.discard();
                return Err(error.to_string());
            }
        }
    };
    // Reload from the new location, since WebKit reads files from where they were loaded.
    // SAFETY: Only reads a value of a loaded extension.
    let version =
        unsafe { pending.extension.version() }.map_or_else(String::new, |v| v.to_string());
    let entry = Installed {
        id,
        source: pending.source.clone(),
        path,
        version,
        disabled_profiles: Vec::new(),
        private: false,
        pinned: false,
        checked_at: now(),
        skipped_version: None,
        allowed_sites: None,
        approved: Some(super::requested_access(&pending.extension)),
    };
    let reopened = entry.clone();
    let moved = reopened.source != Source::Safari;
    super::open_extension(mtm, &entry.source, &entry.path, move |result| {
        if moved {
            finish_replace(&reopened.path, previous.as_deref(), result.is_ok());
        }
        match result {
            Ok(extension) => super::add(reopened.clone(), extension),
            Err(message) => eprintln!("noctis: could not load the extension: {message}"),
        }
    });
    Ok(())
}

/// Moves `from` to `to`, keeping a replaced `to` aside until `finish_replace`.
/// Returns where the replaced copy was moved.
fn replace_path(from: &Path, to: &Path) -> std::io::Result<Option<PathBuf>> {
    let previous = to.exists().then(|| {
        let mut name = to.file_name().unwrap_or_default().to_owned();
        name.push(PREVIOUS_SUFFIX);
        to.with_file_name(name)
    });
    if let Some(previous) = &previous {
        remove_path(previous);
        std::fs::rename(to, previous)?;
    }
    if let Err(error) = std::fs::rename(from, to) {
        if let Some(previous) = &previous {
            let _ = std::fs::rename(previous, to);
        }
        return Err(error);
    }
    Ok(previous)
}

/// Deletes the replaced copy once the new one loaded; otherwise deletes the new one and restores it.
fn finish_replace(path: &Path, previous: Option<&Path>, loaded: bool) {
    if loaded {
        if let Some(previous) = previous {
            remove_path(previous);
        }
        return;
    }
    remove_path(path);
    if let Some(previous) = previous {
        let _ = std::fs::rename(previous, path);
    }
}

/// Checks Chrome Web Store extensions for updates (at most daily), shortly after launch.
pub(crate) fn check_updates_later(_mtm: MainThreadMarker) {
    if crate::profile::is_temporary() {
        return;
    }
    let block = RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| check_updates());
    // SAFETY: Creates a one-shot timer on the main thread.
    let _ = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(UPDATE_DELAY, false, &block)
    };
}

fn check_updates() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for entry in super::installed() {
        let Source::Store(store) = &entry.source else {
            continue;
        };
        if now().saturating_sub(entry.checked_at) < UPDATE_INTERVAL {
            continue;
        }
        let id = entry.id.clone();
        let current = entry.version.clone();
        let path = entry.path.clone();
        download(&crx_url(store), move |result| {
            super::set_checked_at(&id, now());
            let Ok(bytes) = result else { return };
            let Ok(pending) = write_crx(&bytes) else {
                return;
            };
            let id = id.clone();
            let current = current.clone();
            let path = path.clone();
            open_pending(mtm, Source::Store(String::new()), pending, move |result| {
                if let Ok(pending) = result {
                    consider_update(mtm, &id, &current, &path, pending);
                }
            });
        });
    }
}

/// Installs a downloaded version unless it is the current or a skipped one. A version that asks
/// for more sites or permissions is held for the user to review in settings.
fn consider_update(mtm: MainThreadMarker, id: &str, current: &str, path: &Path, pending: Pending) {
    // SAFETY: Only reads a value of a loaded extension.
    let version =
        unsafe { pending.extension.version() }.map_or_else(String::new, |v| v.to_string());
    if version == current || super::skipped_version(id).as_deref() == Some(&version) {
        pending.discard();
        return;
    }
    let (sites, permissions) = super::added_access(id, &pending.extension);
    if sites.is_empty() && permissions.is_empty() {
        apply_update(mtm, id, path, pending, version);
    } else {
        // Checked again on the next launch until the user decides.
        super::set_checked_at(id, 0);
        super::hold_update(
            id,
            super::HeldUpdate {
                version,
                sites,
                permissions,
                pending,
            },
        );
    }
}

/// Replaces the installed files with the new version and reloads it from there.
pub(crate) fn apply_update(
    mtm: MainThreadMarker,
    id: &str,
    path: &Path,
    pending: Pending,
    version: String,
) {
    let Ok(previous) = replace_path(&pending.path, path) else {
        pending.discard();
        return;
    };
    let id = id.to_owned();
    let loaded_path = path.to_owned();
    super::open_extension(mtm, &Source::File, path, move |result| {
        finish_replace(&loaded_path, previous.as_deref(), result.is_ok());
        if let Ok(extension) = result {
            super::replace(&id, &version, extension);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_id_from_url() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(store_id(id).as_deref(), Some(id));
        assert_eq!(
            store_id(&format!(
                "https://chromewebstore.google.com/detail/dark-reader/{id}"
            ))
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            store_id(&format!(
                "https://chrome.google.com/webstore/detail/dark-reader/{id}?hl=ja"
            ))
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            store_id("https://example.com/eimadpbcbfnmbkopoojfekhnkhdbieeh"),
            None
        );
        assert_eq!(store_id("not an id"), None);
    }

    /// A new empty folder in the temporary folder.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("noctis-copy-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folder_copy_follows_links_inside() {
        let base = scratch("inside");
        let from = base.join("extension");
        std::fs::create_dir_all(from.join("icons")).unwrap();
        std::fs::write(from.join("manifest.json"), "{}").unwrap();
        std::fs::write(from.join("icons/a.png"), "png").unwrap();
        std::os::unix::fs::symlink("icons/a.png", from.join("b.png")).unwrap();
        std::os::unix::fs::symlink("icons", from.join("images")).unwrap();
        let to = base.join("copy");
        copy_folder(&from, &to).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("b.png")).unwrap(), "png");
        assert_eq!(
            std::fs::read_to_string(to.join("images/a.png")).unwrap(),
            "png"
        );
        assert!(!to.join("b.png").is_symlink());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn folder_copy_refuses_links_outside() {
        let base = scratch("outside");
        let from = base.join("extension");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(base.join("secret"), "secret").unwrap();
        std::os::unix::fs::symlink("../secret", from.join("data.txt")).unwrap();
        let error = copy_folder(&from, &base.join("copy")).unwrap_err();
        assert!(matches!(error, CopyError::LinkOutside(name) if name == Path::new("data.txt")));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn folder_copy_refuses_link_loops() {
        let base = scratch("loop");
        let from = base.join("extension");
        std::fs::create_dir_all(from.join("a")).unwrap();
        std::os::unix::fs::symlink("..", from.join("a/up")).unwrap();
        let error = copy_folder(&from, &base.join("copy")).unwrap_err();
        assert!(matches!(error, CopyError::LinkLoop(name) if name == Path::new("a/up")));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn folder_copy_refuses_named_pipes() {
        let base = scratch("pipe");
        let from = base.join("extension");
        std::fs::create_dir_all(&from).unwrap();
        let made = std::process::Command::new("/usr/bin/mkfifo")
            .arg(from.join("pipe"))
            .status()
            .unwrap();
        assert!(made.success());
        std::os::unix::fs::symlink("pipe", from.join("link")).unwrap();
        let error = copy_folder(&from, &base.join("copy")).unwrap_err();
        assert!(matches!(error, CopyError::NotFile(_)));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn crx_header_is_removed() {
        let mut crx = b"Cr24".to_vec();
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&2u32.to_le_bytes());
        crx.extend_from_slice(b"hhPK\x03\x04");
        assert_eq!(crx_to_zip(&crx), Some(&b"PK\x03\x04"[..]));
        assert_eq!(crx_to_zip(b"PK\x03\x04"), None);
    }
}
