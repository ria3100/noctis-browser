// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where spaces' working folders are, and folders saved relative to them so they survive key
//! changes.

use std::path::{Component, Path, PathBuf};

/// Folder in the home folder that holds the working folders.
pub const ROOT: &str = ".noctis";

/// Saved form of the working folder itself.
const SAVED_ROOT: &str = ".";

/// `<home>/.noctis/<profile key>/<space key>`. Keys are checked when they are set, so each is a
/// single path component.
pub fn path(home: &Path, profile_key: &str, space_key: &str) -> PathBuf {
    profile_path(home, profile_key).join(space_key)
}

/// `<home>/.noctis/<profile key>`, which holds the working folders of the profile's spaces.
pub fn profile_path(home: &Path, profile_key: &str) -> PathBuf {
    home.join(ROOT).join(profile_key)
}

/// `path` after the folder moves in `moves` (oldest first), for paths reported by shells that
/// still name a folder's old location.
pub fn follow_moves(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    moves.iter().fold(path.to_owned(), |path, (from, to)| {
        path.strip_prefix(from)
            .map_or(path.clone(), |rest| to.join(rest))
    })
}

/// A folder remembered by a terminal: relative to its space's working folder when inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedFolder {
    /// Relative to the working folder; empty for the working folder itself.
    InWorkingFolder(PathBuf),
    Absolute(PathBuf),
}

impl SavedFolder {
    /// A shell's reported folder, kept relative to `working` (its space's working folder now)
    /// when inside it. A folder outside it may be a stale path from before a key change, so it
    /// follows `moves` first; one already inside is left alone, as a move of another space's
    /// folder can name the same path.
    pub fn from_shell(
        path: &Path,
        working: Option<&Path>,
        moves: &[(PathBuf, PathBuf)],
    ) -> SavedFolder {
        let inside = working.is_some_and(|working| path.starts_with(working));
        if inside {
            SavedFolder::new(path, working)
        } else {
            SavedFolder::new(&follow_moves(path, moves), working)
        }
    }

    /// `path` relative to `working` if it is inside it.
    pub fn new(path: &Path, working: Option<&Path>) -> SavedFolder {
        working
            .and_then(|working| path.strip_prefix(working).ok())
            .filter(|relative| {
                relative
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
            })
            .map_or_else(
                || SavedFolder::Absolute(path.to_owned()),
                |relative| SavedFolder::InWorkingFolder(relative.to_owned()),
            )
    }

    /// The folder now; `None` for a relative folder without a working folder.
    pub fn resolve(&self, working: Option<&Path>) -> Option<PathBuf> {
        match self {
            SavedFolder::InWorkingFolder(relative) if relative.as_os_str().is_empty() => {
                working.map(Path::to_owned)
            }
            SavedFolder::InWorkingFolder(relative) => Some(working?.join(relative)),
            SavedFolder::Absolute(path) => Some(path.clone()),
        }
    }

    /// Absolute folders are saved as they are; relative ones as `.` or `./<relative>`.
    pub fn to_saved(&self) -> String {
        match self {
            SavedFolder::InWorkingFolder(relative) if relative.as_os_str().is_empty() => {
                SAVED_ROOT.to_owned()
            }
            SavedFolder::InWorkingFolder(relative) => {
                format!("{SAVED_ROOT}/{}", relative.display())
            }
            SavedFolder::Absolute(path) => path.display().to_string(),
        }
    }

    /// Reads [`to_saved`](Self::to_saved); `None` for anything else, such as a relative path
    /// leaving the working folder.
    pub fn from_saved(saved: &str) -> Option<SavedFolder> {
        if saved.starts_with('/') {
            return Some(SavedFolder::Absolute(PathBuf::from(saved)));
        }
        let relative = if saved == SAVED_ROOT {
            ""
        } else {
            saved.strip_prefix("./")?
        };
        let relative = PathBuf::from(relative);
        relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
            .then_some(SavedFolder::InWorkingFolder(relative))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_built_from_keys() {
        let home = Path::new("/Users/me");
        assert_eq!(
            path(home, "personal", "main"),
            PathBuf::from("/Users/me/.noctis/personal/main")
        );
        assert_eq!(
            profile_path(home, "work"),
            PathBuf::from("/Users/me/.noctis/work")
        );
    }

    #[test]
    fn folders_inside_the_working_folder_are_relative() {
        let working = Path::new("/Users/me/.noctis/personal/main");
        let inside = SavedFolder::new(
            Path::new("/Users/me/.noctis/personal/main/src/app"),
            Some(working),
        );
        assert_eq!(
            inside,
            SavedFolder::InWorkingFolder(PathBuf::from("src/app"))
        );
        assert_eq!(inside.to_saved(), "./src/app");
        let root = SavedFolder::new(working, Some(working));
        assert_eq!(root.to_saved(), ".");
        let outside = SavedFolder::new(Path::new("/Users/me/code"), Some(working));
        assert_eq!(
            outside,
            SavedFolder::Absolute(PathBuf::from("/Users/me/code"))
        );
        // A sibling whose name starts the same is not inside.
        let sibling =
            SavedFolder::new(Path::new("/Users/me/.noctis/personal/main2"), Some(working));
        assert!(matches!(sibling, SavedFolder::Absolute(_)));
        let without = SavedFolder::new(Path::new("/Users/me/.noctis/personal/main/x"), None);
        assert!(matches!(without, SavedFolder::Absolute(_)));
    }

    #[test]
    fn relative_folders_follow_key_changes() {
        let old = Path::new("/Users/me/.noctis/personal/main");
        let new = Path::new("/Users/me/.noctis/home/desk");
        let saved = SavedFolder::new(&old.join("notes"), Some(old)).to_saved();
        let read = SavedFolder::from_saved(&saved).unwrap();
        assert_eq!(read.resolve(Some(new)), Some(new.join("notes")));
        assert_eq!(read.resolve(None), None);
        let root = SavedFolder::from_saved(".").unwrap();
        assert_eq!(root.resolve(Some(new)), Some(new.to_owned()));
        assert_eq!(
            root.resolve(Some(new)).unwrap().as_os_str(),
            new.as_os_str()
        );
        let absolute = SavedFolder::from_saved("/tmp/x").unwrap();
        assert_eq!(absolute.resolve(Some(new)), Some(PathBuf::from("/tmp/x")));
    }

    #[test]
    fn moved_folders_are_followed() {
        let moves = [
            (
                PathBuf::from("/h/.noctis/personal/main"),
                PathBuf::from("/h/.noctis/personal/desk"),
            ),
            (
                PathBuf::from("/h/.noctis/personal"),
                PathBuf::from("/h/.noctis/home"),
            ),
        ];
        assert_eq!(
            follow_moves(Path::new("/h/.noctis/personal/main/src"), &moves),
            PathBuf::from("/h/.noctis/home/desk/src")
        );
        assert_eq!(
            follow_moves(Path::new("/h/.noctis/personal/main2"), &moves),
            PathBuf::from("/h/.noctis/home/main2")
        );
        assert_eq!(
            follow_moves(Path::new("/tmp"), &moves),
            PathBuf::from("/tmp")
        );
    }

    #[test]
    fn moves_apply_only_to_folders_outside_the_current_working_folder() {
        // Space A's key changed from main to desk, then space B took main.
        let moves = [(
            PathBuf::from("/h/.noctis/p/main"),
            PathBuf::from("/h/.noctis/p/desk"),
        )];
        let b = Path::new("/h/.noctis/p/main");
        let in_b = SavedFolder::from_shell(&b.join("src"), Some(b), &moves);
        assert_eq!(in_b, SavedFolder::InWorkingFolder(PathBuf::from("src")));
        // A's shell still reports the old path.
        let a = Path::new("/h/.noctis/p/desk");
        let in_a = SavedFolder::from_shell(&b.join("src"), Some(a), &moves);
        assert_eq!(in_a, SavedFolder::InWorkingFolder(PathBuf::from("src")));
        let outside = SavedFolder::from_shell(Path::new("/tmp"), Some(a), &moves);
        assert_eq!(outside, SavedFolder::Absolute(PathBuf::from("/tmp")));
    }

    #[test]
    fn saved_folders_cannot_leave_the_working_folder() {
        for bad in ["..", "./..", "./a/../../b", "a", ""] {
            assert_eq!(SavedFolder::from_saved(bad), None, "{bad:?}");
        }
    }
}
