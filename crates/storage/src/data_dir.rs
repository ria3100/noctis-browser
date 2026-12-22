// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where Noctis keeps its files: `registry.json`, plus `profiles/<id>/` for each profile's data and
//! `spaces/<id>/` for each space's. Directory names come only from IDs that pass
//! [`noctis_core::spaces::is_valid_id`], so a bad ID can never point outside these folders.

use std::io;
use std::path::{Path, PathBuf};

use noctis_core::spaces::is_valid_id;
use serde_json::{Value, json};

const REGISTRY_FILE: &str = "registry.json";
const PROFILES_DIR: &str = "profiles";
const SPACES_DIR: &str = "spaces";

/// Appended to a file name while it is being written.
const TEMPORARY_SUFFIX: &str = ".tmp";

/// Appended to an unreadable file's name, followed by Unix seconds, when it is set aside.
const UNREADABLE_SUFFIX: &str = ".unreadable-";

#[derive(Clone, Debug)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn registry(&self) -> PathBuf {
        self.root.join(REGISTRY_FILE)
    }

    /// `None` for an ID that is not a UUID.
    pub fn profile(&self, id: &str) -> Option<PathBuf> {
        is_valid_id(id).then(|| self.root.join(PROFILES_DIR).join(id))
    }

    /// `None` for an ID that is not a UUID.
    pub fn space(&self, id: &str) -> Option<PathBuf> {
        is_valid_id(id).then(|| self.root.join(SPACES_DIR).join(id))
    }

    /// Space folders present on disk, by ID (folders not named by a valid ID are skipped).
    pub fn space_ids(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.root.join(SPACES_DIR)) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| is_valid_id(name))
            .collect()
    }

    /// Deletes the profile's folder; an invalid ID deletes nothing.
    pub fn remove_profile(&self, id: &str) -> io::Result<()> {
        remove_dir(self.profile(id))
    }

    /// Deletes the space's folder; an invalid ID deletes nothing.
    pub fn remove_space(&self, id: &str) -> io::Result<()> {
        remove_dir(self.space(id))
    }
}

fn remove_dir(dir: Option<PathBuf>) -> io::Result<()> {
    let dir = dir.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid ID"))?;
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Writes `bytes` to a temporary file next to `path`, then renames it over `path`, so readers see
/// either the old or the new contents. Creates the parent folder if needed.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write as _;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(TEMPORARY_SUFFIX);
    let temporary = PathBuf::from(temporary);
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

/// The file's text; `None` if it does not exist.
pub fn read(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Renames an unreadable file to `<name>.unreadable-<now>` so a fresh one can take its place.
pub fn set_aside(path: &Path, now: i64) -> io::Result<PathBuf> {
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!("{UNREADABLE_SUFFIX}{now}"));
    let aside = PathBuf::from(aside);
    std::fs::rename(path, &aside)?;
    Ok(aside)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Missing,
    /// Not JSON, or another format version.
    Unreadable,
    Data(Value),
}

/// Writes `{"version": version, "data": data}` atomically.
pub fn write_versioned(path: &Path, version: u32, data: &Value) -> io::Result<()> {
    let text = json!({ "version": version, "data": data }).to_string();
    write_atomic(path, text.as_bytes())
}

/// Reads a file written by [`write_versioned`] with the same `version`.
pub fn read_versioned(path: &Path, version: u32) -> Read {
    let text = match read(path) {
        Ok(Some(text)) => text,
        Ok(None) => return Read::Missing,
        Err(_) => return Read::Unreadable,
    };
    let Ok(mut value) = serde_json::from_str::<Value>(&text) else {
        return Read::Unreadable;
    };
    if value["version"] != json!(version) {
        return Read::Unreadable;
    }
    Read::Data(value["data"].take())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "6E6F6374-6973-4578-9065-6E73696F6E73";

    /// A fresh folder under the workspace's `target/test-scratch`.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch")
            .join(format!("data-dir-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folders_are_named_by_valid_ids_only() {
        let data = DataDir::new("data");
        assert_eq!(
            data.profile(ID),
            Some(PathBuf::from(format!("data/profiles/{ID}")))
        );
        assert_eq!(
            data.space(ID),
            Some(PathBuf::from(format!("data/spaces/{ID}")))
        );
        for bad in ["", ".", "..", "../x", "a/b"] {
            assert_eq!(data.profile(bad), None, "{bad:?}");
            assert_eq!(data.space(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn removing_with_a_bad_id_deletes_nothing() {
        let root = scratch("remove");
        let data = DataDir::new(root.join("data"));
        let profile = data.profile(ID).unwrap();
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("file"), "x").unwrap();
        for bad in ["", ".", "..", "../..", "profiles"] {
            assert!(data.remove_profile(bad).is_err(), "{bad:?}");
            assert!(data.remove_space(bad).is_err(), "{bad:?}");
        }
        assert!(profile.join("file").exists());
        assert!(root.join("data").exists());

        data.remove_profile(ID).unwrap();
        assert!(!profile.exists());
        assert!(root.join("data/profiles").exists());
        // Already gone is fine.
        data.remove_profile(ID).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lists_space_folders_with_valid_names() {
        let root = scratch("list");
        let data = DataDir::new(&root);
        std::fs::create_dir_all(data.space(ID).unwrap()).unwrap();
        std::fs::create_dir_all(root.join("spaces/not-an-id")).unwrap();
        assert_eq!(data.space_ids(), vec![ID.to_owned()]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn atomic_writes_replace_the_file() {
        let root = scratch("atomic");
        let path = root.join("nested/file.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = std::fs::read_dir(root.join("nested"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("file.json")]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn versioned_files() {
        let root = scratch("versioned");
        let path = root.join("list.json");
        assert_eq!(read_versioned(&path, 1), Read::Missing);
        write_versioned(&path, 1, &json!(["a"])).unwrap();
        assert_eq!(read_versioned(&path, 1), Read::Data(json!(["a"])));
        assert_eq!(read_versioned(&path, 2), Read::Unreadable);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(read_versioned(&path, 1), Read::Unreadable);

        let aside = set_aside(&path, 42).unwrap();
        assert_eq!(aside, root.join("list.json.unreadable-42"));
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(aside).unwrap(), "not json");
        std::fs::remove_dir_all(root).unwrap();
    }
}
