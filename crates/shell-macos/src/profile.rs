// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Persistent or temporary profile.
//!
//! Launching with `NOCTIS_TEMPORARY_PROFILE` set, or a test build (`scripts/bundle.sh --test`),
//! keeps cookies, history, bookmarks, tabs and notification permissions off disk.
//!
//! Saved data lives under [`data_dir`]: `profiles/<id>/` for a profile's data, `spaces/<id>/` for a
//! space's, and app-wide files at the top.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use noctis_storage::data_dir::{self, DataDir, Read};
use serde_json::Value;

use crate::space::{ProfileId, SpaceId};

/// Under the home folder.
const DATA_ROOT: &str = "Library/Application Support/noctis";

/// Ends the bundle ID of a test build.
const TEST_BUNDLE_SUFFIX: &str = ".test";

static TEMPORARY: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("NOCTIS_TEMPORARY_PROFILE").is_some() || is_test_build());

/// A test build never touches the installed app's data, even without `NOCTIS_TEMPORARY_PROFILE`.
pub(crate) fn is_test_build() -> bool {
    objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .is_some_and(|id| id.to_string().ends_with(TEST_BUNDLE_SUFFIX))
}

/// Read once at startup.
pub(crate) fn is_temporary() -> bool {
    *TEMPORARY
}

/// Where data is saved: `~/Library/Application Support/noctis`. `None` in a temporary profile,
/// which writes nothing to disk.
pub(crate) fn data_dir() -> Option<&'static DataDir> {
    static DATA_DIR: LazyLock<Option<DataDir>> = LazyLock::new(|| {
        if is_temporary() {
            return None;
        }
        let home = std::env::var_os("HOME")?;
        Some(DataDir::new(PathBuf::from(home).join(DATA_ROOT)))
    });
    DATA_DIR.as_ref()
}

/// `<data>/profiles/<id>/<name>`; `None` in a temporary profile and for a profile that is not
/// registered (deleted), so late writes do not bring its folder back.
pub(crate) fn profile_file(profile: &ProfileId, name: &str) -> Option<PathBuf> {
    let data = data_dir()?;
    crate::space::has_profile(profile).then_some(())?;
    Some(data.profile(profile.as_str())?.join(name))
}

/// `<data>/spaces/<id>/<name>`; `None` in a temporary profile and for a space that is not
/// registered.
pub(crate) fn space_file(space: &SpaceId, name: &str) -> Option<PathBuf> {
    let data = data_dir()?;
    crate::space::has_space(space).then_some(())?;
    Some(data.space(space.as_str())?.join(name))
}

/// Reads a file written by [`write_json`]. An unreadable file is renamed aside so the next write
/// does not overwrite it.
pub(crate) fn read_json(path: &Path, version: u32) -> Option<Value> {
    match data_dir::read_versioned(path, version) {
        Read::Data(value) => Some(value),
        Read::Missing => None,
        Read::Unreadable => {
            match data_dir::set_aside(path, crate::library::now()) {
                Ok(aside) => eprintln!(
                    "noctis: could not read {}; kept it as {}",
                    path.display(),
                    aside.display()
                ),
                Err(error) => eprintln!(
                    "noctis: could not read or set aside {}: {error}",
                    path.display()
                ),
            }
            None
        }
    }
}

pub(crate) fn write_json(path: &Path, version: u32, data: &Value) {
    if let Err(error) = data_dir::write_versioned(path, version, data) {
        eprintln!("noctis: could not save {}: {error}", path.display());
    }
}
