// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where Noctis keeps its settings: the app's user defaults, or, in a temporary profile, a
//! separate domain that starts empty at launch and is removed at quit, so testing never reads or
//! changes the user's settings. Use [`store`]; a test keeps `standardUserDefaults` out of the
//! other modules.

use std::sync::LazyLock;

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{NSBundle, NSString, NSUserDefaults};

/// Appended to the app's domain for a temporary profile's settings, followed by the process id.
const TEMPORARY_SUFFIX: &str = "temporary";
/// The app's domain when run outside a bundle.
const UNBUNDLED_DOMAIN: &str = "noctis";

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

/// Removes the temporary profile's settings; called at quit.
pub(crate) fn discard_temporary() {
    if let Some((domain, store)) = &*TEMPORARY {
        store.removePersistentDomainForName(&NSString::from_str(domain));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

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
