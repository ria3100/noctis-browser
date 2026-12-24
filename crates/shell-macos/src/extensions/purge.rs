// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Deletes page data (local storage, IndexedDB, ...) of removed extensions from WebKit's files.
//!
//! WebKit's data records omit `webkit-extension://<id>` origins, so the API cannot remove them.
//! At launch, before the data store is used, the files are deleted directly. This relies on
//! WebKit's internal layout, so only verified matches are removed.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use objc2_foundation::NSBundle;

/// Extension page scheme, as written in the stored origin files.
const SCHEME: &str = "webkit-extension";

/// Call at launch. Removes page data and per-extension state of extensions no longer installed.
pub(crate) fn run() {
    if crate::profile::is_temporary() {
        return;
    }
    let Some(root) = webkit_directory() else {
        return;
    };
    // An unreadable list must not make every extension look removed.
    let Some(installed) = super::read_registry() else {
        return;
    };
    let installed: HashSet<String> = installed
        .into_iter()
        .map(|entry| entry.id.to_ascii_lowercase())
        .collect();
    let is_stale = |id: &str| looks_like_id(id) && !installed.contains(&id.to_ascii_lowercase());

    for origins in origin_directories(&root) {
        purge_origins(&origins, &is_stale);
    }
    // Per-extension state (State.plist, ...): WebExtensions/<controller ID>/<extension ID>
    for controller in subdirectories(&root.join("WebExtensions")) {
        for extension in subdirectories(&controller) {
            if file_name(&extension).is_some_and(&is_stale) {
                remove(&extension);
            }
        }
    }
}

/// ~/Library/WebKit/<bundle ID>
pub(crate) fn webkit_directory() -> Option<PathBuf> {
    let bundle = NSBundle::mainBundle().bundleIdentifier()?.to_string();
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/WebKit").join(bundle))
}

/// Directories holding per-origin folders: WebsiteData/Default for the default store,
/// WebsiteDataStore/<ID>/Origins for identified stores.
fn origin_directories(root: &Path) -> Vec<PathBuf> {
    let mut list = vec![root.join("WebsiteData/Default")];
    list.extend(
        subdirectories(&root.join("WebsiteDataStore"))
            .into_iter()
            .map(|store| store.join("Origins")),
    );
    list
}

/// Checks `<top origin>/<origin>/origin` and removes stale extension data: the whole folder when
/// the top origin is the extension page itself, otherwise only the embedded origin.
fn purge_origins(origins: &Path, is_stale: &impl Fn(&str) -> bool) {
    for top in subdirectories(origins) {
        let mut remove_top = false;
        for origin in subdirectories(&top) {
            let Some(host) = extension_host(&origin.join("origin")) else {
                continue;
            };
            if !is_stale(&host) {
                continue;
            }
            if origin.file_name() == top.file_name() {
                remove_top = true;
            } else {
                remove(&origin);
            }
        }
        if remove_top {
            remove(&top);
        }
    }
}

/// Extension ID from an origin file. The file is a sequence of length-prefixed strings with
/// the host following the scheme.
fn extension_host(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mut tokens = bytes
        .split(|b| !(b.is_ascii_alphanumeric() || *b == b'-'))
        .filter(|token| !token.is_empty());
    tokens.find(|token| *token == SCHEME.as_bytes())?;
    let host = std::str::from_utf8(tokens.next()?).ok()?;
    looks_like_id(host).then(|| host.to_owned())
}

/// Extension ID forms Noctis assigns: 32 chars of a–p (Chrome Web Store) or a UUID.
fn looks_like_id(text: &str) -> bool {
    let store = text.len() == 32 && text.bytes().all(|b| (b'a'..=b'p').contains(&b));
    let uuid = text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        });
    store || uuid
}

pub(crate) fn subdirectories(path: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(path).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    })
}

fn file_name(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()
}

fn remove(path: &Path) {
    if let Err(error) = std::fs::remove_dir_all(path) {
        eprintln!(
            "noctis: could not delete extension data: {}: {error}",
            path.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_forms() {
        assert!(looks_like_id("eimadpbcbfnmbkopoojfekhnkhdbieeh"));
        assert!(looks_like_id("2e3be868-ed63-44d3-bc0c-c7f3f2076e3c"));
        assert!(looks_like_id("2E3BE868-ED63-44D3-BC0C-C7F3F2076E3C"));
        assert!(!looks_like_id("StaleExtensionOriginsCleared"));
        assert!(!looks_like_id("example.com"));
    }

    /// Mimics a real origin file (4-byte length, 1-byte tag, string) for both top and self.
    fn origin_bytes(scheme: &str, host: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for _ in 0..2 {
            for part in [scheme, host] {
                bytes.extend(u32::try_from(part.len()).unwrap().to_le_bytes());
                bytes.push(1);
                bytes.extend(part.as_bytes());
            }
            bytes.extend([0, 0]);
        }
        bytes
    }

    fn test_directory(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("noctis-purge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn host_from_origin_file() {
        let dir = test_directory("host");
        let path = dir.join("origin");
        std::fs::write(
            &path,
            origin_bytes(SCHEME, "2e3be868-ed63-44d3-bc0c-c7f3f2076e3c"),
        )
        .unwrap();
        assert_eq!(
            extension_host(&path).as_deref(),
            Some("2e3be868-ed63-44d3-bc0c-c7f3f2076e3c")
        );
        std::fs::write(&path, origin_bytes("https", "www.google.com")).unwrap();
        assert_eq!(extension_host(&path), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removes_only_stale_extension_origins() {
        let dir = test_directory("origins");
        let add = |top: &str, origin: &str, scheme: &str, host: &str| {
            let path = dir.join(top).join(origin);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("origin"), origin_bytes(scheme, host)).unwrap();
        };
        let stale = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        let kept = "2e3be868-ed63-44d3-bc0c-c7f3f2076e3c";
        add("a", "a", SCHEME, stale);
        add("b", "b", SCHEME, kept);
        add("c", "c", "https", "www.google.com");
        add("c", "d", SCHEME, stale);
        purge_origins(&dir, &|id: &str| id == stale);
        assert!(!dir.join("a").exists());
        assert!(dir.join("b/b").exists());
        assert!(dir.join("c/c").exists());
        assert!(!dir.join("c/d").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
