// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where Noctis keeps its settings: the app's user defaults, or, in a temporary profile, a
//! separate domain that starts empty at launch and is removed at quit, so testing never reads or
//! changes the user's settings. A launch with a temporary profile also removes the files of
//! earlier ones whose process is gone. Use [`store`]; a test keeps `standardUserDefaults` out of
//! the other modules.

use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{NSBundle, NSString, NSUserDefaults};

/// Appended to the app's domain for a temporary profile's settings, followed by the process id.
const TEMPORARY_SUFFIX: &str = "temporary";
/// The app's domain when run outside a bundle.
const UNBUNDLED_DOMAIN: &str = "noctis";
/// Under the account's home folder, where the system keeps each domain's file.
const PREFERENCES_DIR: &str = "Library/Preferences";
/// Room for the strings of the account's entry.
const ACCOUNT_BUFFER: usize = 16 * 1024;

/// The temporary profile's domain, `None` otherwise.
static TEMPORARY: LazyLock<Option<(String, Retained<NSUserDefaults>)>> = LazyLock::new(|| {
    if !crate::profile::is_temporary() {
        return None;
    }
    let domain = format!("{}.{TEMPORARY_SUFFIX}.{}", app_domain(), std::process::id());
    let name = NSString::from_str(&domain);
    let store = NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&name))
        .expect("a suite name other than the app's domain is accepted");
    // Empty at launch, even if a process with the same id left it behind.
    store.removePersistentDomainForName(&name);
    // Without a bundle ID there is no domain that is certainly this app's.
    if NSBundle::mainBundle().bundleIdentifier().is_some()
        && let Some(dir) = preferences_dir()
    {
        sweep(&dir, &app_domain(), is_gone);
    }
    Some((domain, store))
});

fn app_domain() -> String {
    NSBundle::mainBundle()
        .bundleIdentifier()
        .map_or_else(|| UNBUNDLED_DOMAIN.to_owned(), |id| id.to_string())
}

/// The settings store.
pub(crate) fn store() -> Retained<NSUserDefaults> {
    match &*TEMPORARY {
        Some((_, store)) => store.clone(),
        None => standard(),
    }
}

/// The domain holding the values Noctis saved (not the system's), for reading only those.
pub(crate) fn domain() -> String {
    TEMPORARY
        .as_ref()
        .map_or_else(app_domain, |(domain, _)| domain.clone())
}

fn standard() -> Retained<NSUserDefaults> {
    NSUserDefaults::standardUserDefaults()
}

/// Removes the temporary profile's settings; called at quit. The system writes the emptied file
/// later, so it is left for the next launch with a temporary profile to remove.
pub(crate) fn discard_temporary() {
    if let Some((domain, store)) = &*TEMPORARY {
        store.removePersistentDomainForName(&NSString::from_str(domain));
    }
}

/// The process that made `file_name`, if it is exactly the file of a temporary profile of
/// `app_domain`.
fn temporary_owner(file_name: &str, app_domain: &str) -> Option<libc::pid_t> {
    let digits = file_name
        .strip_prefix(app_domain)?
        .strip_prefix('.')?
        .strip_prefix(TEMPORARY_SUFFIX)?
        .strip_prefix('.')?
        .strip_suffix(".plist")?;
    if digits.starts_with('0') || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // Empty and too large numbers do not parse.
    digits.parse().ok()
}

/// Removes the files in `dir` of temporary profiles of `app_domain` whose process `is_gone`.
fn sweep(dir: &Path, app_domain: &str, is_gone: impl Fn(libc::pid_t) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let owner = entry
            .file_name()
            .to_str()
            .and_then(|name| temporary_owner(name, app_domain));
        if owner.is_some_and(&is_gone) {
            remove_regular_file(&entry.path());
        }
    }
}

/// Removes `path` if it is a file itself, not a link to one or a folder.
fn remove_regular_file(path: &Path) {
    if std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
        && let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("noctis: could not remove {}: {error}", path.display());
    }
}

/// Whether there is certainly no process `pid`; any doubt counts as there being one.
fn is_gone(pid: libc::pid_t) -> bool {
    // SAFETY: Signal 0 only checks for the process; nothing is sent.
    let status = unsafe { libc::kill(pid, 0) };
    status == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

/// The preferences folder in the account's home. The system writes there whatever `HOME` says.
fn preferences_dir() -> Option<PathBuf> {
    // SAFETY: passwd is plain data, for which all zeros is a valid value.
    let mut account: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buffer = vec![0; ACCOUNT_BUFFER];
    let mut found = std::ptr::null_mut();
    // SAFETY: Every pointer is to a live value, and the buffer's length is passed with it.
    let status = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &raw mut account,
            buffer.as_mut_ptr(),
            buffer.len(),
            &raw mut found,
        )
    };
    if status != 0 || found.is_null() || account.pw_dir.is_null() {
        return None;
    }
    // SAFETY: On success pw_dir is a NUL-terminated string in `buffer`, which is still alive.
    let home = unsafe { CStr::from_ptr(account.pw_dir) };
    Some(Path::new(OsStr::from_bytes(home.to_bytes())).join(PREFERENCES_DIR))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_gone, preferences_dir, sweep, temporary_owner};

    const APP: &str = "com.example.app";

    #[test]
    fn only_temporary_profile_files_of_this_app_have_an_owner() {
        assert_eq!(
            temporary_owner("com.example.app.temporary.512.plist", APP),
            Some(512)
        );
        for name in [
            "com.example.app.plist",
            "com.example.app.test.plist",
            "com.example.app.test.temporary.512.plist",
            "com.example.other.temporary.512.plist",
            "org.com.example.app.temporary.512.plist",
            "com.example.apptemporary.512.plist",
            "com.example.app.temporary.plist",
            "com.example.app.temporary..plist",
            "com.example.app.temporary.0.plist",
            "com.example.app.temporary.0512.plist",
            "com.example.app.temporary.+512.plist",
            "com.example.app.temporary.-1.plist",
            "com.example.app.temporary.5a2.plist",
            "com.example.app.temporary.512.plist.bak",
            "com.example.app.temporary.512",
            "com.example.app.temporary.2147483648.plist",
            "com.example.app.temporary.99999999999999999999.plist",
        ] {
            assert_eq!(temporary_owner(name, APP), None, "{name}");
        }
    }

    #[test]
    fn a_sweep_removes_only_the_files_of_processes_that_are_gone() {
        let dir = std::env::temp_dir().join(format!("noctis-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("com.example.app.temporary.4.plist")).unwrap();
        for name in [
            "com.example.app.plist",
            "com.example.app.temporary.1.plist",
            "com.example.app.temporary.2.plist",
        ] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::os::unix::fs::symlink(
            dir.join("com.example.app.plist"),
            dir.join("com.example.app.temporary.3.plist"),
        )
        .unwrap();

        sweep(&dir, APP, |pid| pid != 2);

        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "com.example.app.plist",
                "com.example.app.temporary.2.plist",
                "com.example.app.temporary.3.plist",
                "com.example.app.temporary.4.plist",
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_running_process_is_not_gone() {
        let own = libc::pid_t::try_from(std::process::id()).unwrap();
        assert!(!is_gone(own));
        // Belongs to another account, so checking it is refused.
        assert!(!is_gone(1));
        assert!(is_gone(libc::pid_t::MAX));
    }

    #[test]
    fn the_preferences_folder_exists() {
        assert!(preferences_dir().is_some_and(|dir| dir.is_dir()));
    }

    /// Every other module reaches the settings through `store`.
    #[test]
    fn only_this_module_opens_the_standard_defaults() {
        fn visit(dir: &Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !path.ends_with("src/defaults.rs")
                    && std::fs::read_to_string(&path)
                        .unwrap()
                        .contains(concat!("standard", "UserDefaults"))
                {
                    found.push(path.display().to_string());
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert_eq!(found, Vec::<String>::new());
    }
}
