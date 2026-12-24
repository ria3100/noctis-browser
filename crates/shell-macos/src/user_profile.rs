// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Changing profile and space keys, which name working folders, and removing the saved data of
//! deleted spaces and profiles (call after the space or profile is removed from the registry, so
//! nothing writes to their folders again).

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::{NSArray, NSUUID};
use objc2_web_kit::WKWebsiteDataStore;
use std::ptr::NonNull;

use std::path::PathBuf;

use noctis_storage::folder_move::{MoveError, move_then_save};

use crate::space::{KeyChangeError as SaveError, ProfileId, RegistryError, SpaceId};

const STORE_REMOVAL_ATTEMPTS: u32 = 5;
const STORE_REMOVAL_RETRY_SECONDS: f64 = 1.0;

/// What a key change applies to.
pub(crate) enum KeyOwner<'a> {
    Profile(&'a ProfileId),
    Space(&'a SpaceId),
}

/// Why a key was not changed, or was changed only partly.
#[derive(Debug)]
pub(crate) enum KeyChangeError {
    Key(RegistryError),
    /// Something already exists where the working folder would move.
    FolderExists(PathBuf),
    /// The working folder could not be moved; the key is unchanged.
    Move(std::io::Error),
    /// The registry could not be saved; the folder was moved back and the key is unchanged.
    Save(String),
    /// The registry could not be saved and the folder could not be moved back from `PathBuf`.
    SaveAndRestore(String, std::io::Error, PathBuf),
}

impl KeyChangeError {
    /// What to tell the user.
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Key(RegistryError::KeyTaken) => tr!("spaces-editor-key-taken"),
            Self::Key(RegistryError::InvalidKey(problem)) => {
                crate::space::problem_message(*problem)
            }
            Self::Key(_) => tr!("spaces-key-invalid"),
            Self::FolderExists(path) => {
                tr!(
                    "spaces-key-change-folder-exists",
                    path = path.display().to_string()
                )
            }
            Self::Move(error) => tr!("spaces-key-change-move-failed", error = error.to_string()),
            Self::Save(error) => tr!("spaces-key-change-save-failed", error = error.as_str()),
            Self::SaveAndRestore(error, restore, path) => tr!(
                "spaces-key-change-restore-failed",
                error = format!("{error}; {restore}"),
                path = path.display().to_string()
            ),
        }
    }
}

/// Changes a profile's or space's key, renaming the working folder (the profile's folder of working
/// folders) first and saving the registry after; a failed save moves the folder back. A folder
/// that does not exist yet is not created.
pub(crate) fn change_key(owner: &KeyOwner<'_>, key: &str) -> Result<(), KeyChangeError> {
    let (checked, from, to) = match owner {
        KeyOwner::Profile(profile) => (
            crate::space::check_profile_key(profile, key),
            crate::space::profile_folder(profile, None),
            crate::space::profile_folder(profile, Some(key)),
        ),
        KeyOwner::Space(space) => (
            crate::space::check_space_key(space, key),
            crate::space::working_folder(space),
            crate::space::working_folder_with_key(space, key),
        ),
    };
    checked.map_err(KeyChangeError::Key)?;
    let save = || match owner {
        KeyOwner::Profile(profile) => crate::space::set_profile_key(profile, key),
        KeyOwner::Space(space) => crate::space::set_space_key(space, key),
    };
    let save_error = |error: SaveError| match error {
        SaveError::Registry(error) => KeyChangeError::Key(error),
        SaveError::Save(error) => KeyChangeError::Save(error),
    };
    let (Some(from), Some(to)) = (from, to) else {
        return save().map_err(save_error);
    };
    if from == to {
        return Ok(());
    }
    let moved = from.exists();
    move_then_save(&from, &to, save)
        .inspect(|()| {
            if moved {
                crate::terminal_restore::folder_moved(from.clone(), to.clone());
            }
        })
        .map_err(|error| match error {
            MoveError::TargetExists => KeyChangeError::FolderExists(to.clone()),
            MoveError::Move(error) => KeyChangeError::Move(error),
            MoveError::Save(error) => save_error(error),
            MoveError::SaveAndRestore(error, restore) => {
                let error = match error {
                    SaveError::Registry(error) => format!("{error:?}"),
                    SaveError::Save(error) => error,
                };
                KeyChangeError::SaveAndRestore(error, restore, to.clone())
            }
        })
}

/// Forgets what is cached for the space and deletes its folder (shortcuts, tab folders, recipes,
/// conversations).
pub(crate) fn remove_space(space: &SpaceId) {
    crate::shortcuts::forget_space(space);
    crate::window::tab_groups::forget_space(space);
    crate::agent_recipes::space_removed(space);
    crate::terminal_restore::forget_space(space);
    crate::agent::space_removed(space);
    crate::site_permissions::forget_space(space);
    if let Some(data) = crate::profile::data_dir()
        && let Err(error) = data.remove_space(space.as_str())
    {
        eprintln!("noctis: could not remove the space's folder: {error}");
    }
}

/// Closes and forgets what is open for the profile, deletes its folder (history, bookmarks, site
/// icons, site permissions, blocking exceptions), then its WebKit data store and extension state.
pub(crate) fn remove_profile(mtm: MainThreadMarker, profile: &ProfileId) {
    crate::window::forget_hidden_download_view(profile);
    crate::webkit::forget_profile_configuration(profile);
    crate::extensions::forget_profile(profile);
    crate::library::forget_profile(profile);
    crate::site_permissions::forget_profile(profile);
    crate::favicon_cache::forget_profile(profile);
    crate::content_blocker::remove_profile(profile);
    if let Some(data) = crate::profile::data_dir()
        && let Err(error) = data.remove_profile(profile.as_str())
    {
        eprintln!("noctis: could not remove the profile's folder: {error}");
    }
    remove_site_data(mtm, profile);
}

/// At launch, before any data store is used: removes the WebKit data stores and extension
/// storage of profiles that no longer exist (their removal failed, or Noctis quit first). Only
/// when the saved profiles were read in full, and only for IDs of a profile's form; the default
/// store and private windows' stores have none.
pub(crate) fn remove_orphaned_data(mtm: MainThreadMarker) {
    if crate::profile::is_temporary() {
        return;
    }
    let Some(known) = crate::space::saved_profile_ids() else {
        return;
    };
    if let Some(root) = crate::extensions::purge::webkit_directory() {
        for folder in crate::extensions::purge::subdirectories(&root.join("WebExtensions")) {
            let name = folder.file_name().and_then(|n| n.to_str());
            if name.is_some_and(|name| is_orphaned(&known, name))
                && let Err(error) = std::fs::remove_dir_all(&folder)
            {
                eprintln!("noctis: could not delete a removed profile's extension data: {error}");
            }
        }
    }
    let found = RcBlock::new(move |ids: NonNull<NSArray<NSUUID>>| {
        // SAFETY: WebKit passes an array of identifiers.
        let ids = unsafe { ids.as_ref() };
        for id in ids {
            if !is_orphaned(&known, &id.UUIDString().to_string()) {
                continue;
            }
            let done = RcBlock::new(|error: *mut objc2_foundation::NSError| {
                // SAFETY: WebKit calls this on the main thread with an error or nil.
                if let Some(error) = unsafe { error.as_ref() } {
                    eprintln!("noctis: could not remove a removed profile's data: {error:?}");
                }
            });
            // SAFETY: No web view uses a store of a profile that does not exist; the completion
            // handler runs on the main thread.
            unsafe {
                WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(&id, &done, mtm);
            }
        }
    });
    // SAFETY: On the main thread; the completion handler runs on the main thread.
    unsafe { WKWebsiteDataStore::fetchAllDataStoreIdentifiers(&found, mtm) };
}

/// Whether a stored ID belongs to no profile in `known` (the full saved list, never empty).
fn is_orphaned(known: &[String], id: &str) -> bool {
    !known.is_empty()
        && noctis_core::spaces::is_valid_id(id)
        && !known.iter().any(|k| k.eq_ignore_ascii_case(id))
}

fn remove_site_data(mtm: MainThreadMarker, profile: &ProfileId) {
    if crate::profile::is_temporary() {
        return;
    }
    remove_data_store(mtm, profile.clone(), 1);
}

/// WebKit refuses while web views of the store are still alive, which they can be for a moment
/// after their tabs close; tries again after a delay.
fn remove_data_store(mtm: MainThreadMarker, profile: ProfileId, attempt: u32) {
    let Some(store_id) = crate::webkit::profile_store_id(&profile) else {
        return;
    };
    let done = RcBlock::new(move |error: *mut objc2_foundation::NSError| {
        // SAFETY: WebKit calls this on the main thread with an error or nil.
        let Some(error) = (unsafe { error.as_ref() }) else {
            return;
        };
        if attempt < STORE_REMOVAL_ATTEMPTS {
            let profile = profile.clone();
            crate::cocoa::after(STORE_REMOVAL_RETRY_SECONDS, move || {
                remove_data_store(mtm, profile, attempt + 1);
            });
        } else {
            eprintln!("noctis: could not remove the profile's data: {error:?}");
        }
    });
    // SAFETY: Removes the data store after its tabs are closed and configuration dropped; the
    // completion handler runs on the main thread.
    unsafe {
        WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(&store_id, &done, mtm);
    }
}

#[cfg(test)]
mod tests {
    use super::is_orphaned;

    #[test]
    fn only_ids_of_no_saved_profile_are_orphaned() {
        let known = vec!["0F8E5D1C-2B3A-4C5D-8E9F-0A1B2C3D4E5F".to_owned()];
        assert!(!is_orphaned(&known, "0F8E5D1C-2B3A-4C5D-8E9F-0A1B2C3D4E5F"));
        assert!(
            !is_orphaned(&known, "0f8e5d1c-2b3a-4c5d-8e9f-0a1b2c3d4e5f"),
            "case"
        );
        assert!(is_orphaned(&known, "11111111-2222-3333-4444-555555555555"));
        assert!(!is_orphaned(&known, "Default"), "not a profile ID");
        assert!(!is_orphaned(&known, "private"));
        assert!(
            !is_orphaned(&[], "11111111-2222-3333-4444-555555555555"),
            "no list"
        );
    }
}
