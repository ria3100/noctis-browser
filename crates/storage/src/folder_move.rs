// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Moving a folder together with saving what points at it: the folder moves first, and moves back
//! if the save fails.

use std::io;
use std::path::Path;

#[derive(Debug)]
pub enum MoveError<E> {
    /// Something is already at the destination; nothing was changed.
    TargetExists,
    /// The folder could not be moved; nothing was changed.
    Move(io::Error),
    /// Saving failed and the folder was moved back.
    Save(E),
    /// Saving failed and the folder could not be moved back: it stays at the destination.
    SaveAndRestore(E, io::Error),
}

/// Moves `from` to `to`, then runs `save`; if `save` fails, moves the folder back. When `from` does
/// not exist (the folder was never created), only runs `save`. Creates the parent of `to`.
pub fn move_then_save<E>(
    from: &Path,
    to: &Path,
    save: impl FnOnce() -> Result<(), E>,
) -> Result<(), MoveError<E>> {
    if to.symlink_metadata().is_ok() {
        return Err(MoveError::TargetExists);
    }
    if from.symlink_metadata().is_err() {
        return save().map_err(MoveError::Save);
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(MoveError::Move)?;
    }
    std::fs::rename(from, to).map_err(MoveError::Move)?;
    save().map_err(|error| match std::fs::rename(to, from) {
        Ok(()) => MoveError::Save(error),
        Err(restore) => MoveError::SaveAndRestore(error, restore),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A fresh folder under the workspace's `target/test-scratch`.
    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch")
            .join(format!("folder-move-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn moves_then_saves() {
        let dir = scratch("ok");
        let (from, to) = (dir.join("a/main"), dir.join("b/desk"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("notes.md"), "x").unwrap();
        let mut saved = false;
        move_then_save::<()>(&from, &to, || {
            saved = true;
            Ok(())
        })
        .unwrap();
        assert!(saved);
        assert!(!from.exists());
        assert_eq!(std::fs::read_to_string(to.join("notes.md")).unwrap(), "x");
    }

    #[test]
    fn a_failed_save_moves_the_folder_back() {
        let dir = scratch("save");
        let (from, to) = (dir.join("main"), dir.join("desk"));
        std::fs::create_dir_all(&from).unwrap();
        let result = move_then_save(&from, &to, || Err("disk full"));
        assert!(matches!(result, Err(MoveError::Save("disk full"))));
        assert!(from.is_dir());
        assert!(!to.exists());
    }

    #[test]
    fn an_existing_destination_changes_nothing() {
        let dir = scratch("exists");
        let (from, to) = (dir.join("main"), dir.join("desk"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(&to, "").unwrap();
        let mut saved = false;
        let result = move_then_save::<()>(&from, &to, || {
            saved = true;
            Ok(())
        });
        assert!(matches!(result, Err(MoveError::TargetExists)));
        assert!(!saved);
        assert!(from.is_dir());
    }

    #[test]
    fn a_failed_move_does_not_save() {
        let dir = scratch("move");
        let from = dir.join("main");
        std::fs::create_dir_all(&from).unwrap();
        // The destination's parent is a file, so the move fails.
        std::fs::write(dir.join("file"), "").unwrap();
        let mut saved = false;
        let result = move_then_save::<()>(&from, &dir.join("file/desk"), || {
            saved = true;
            Ok(())
        });
        assert!(matches!(result, Err(MoveError::Move(_))));
        assert!(!saved);
        assert!(from.is_dir());
    }

    #[test]
    fn a_missing_folder_only_saves() {
        let dir = scratch("missing");
        let mut saved = false;
        move_then_save::<()>(&dir.join("main"), &dir.join("desk"), || {
            saved = true;
            Ok(())
        })
        .unwrap();
        assert!(saved);
        assert!(!dir.join("desk").exists());
    }
}
