// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Changing profile and space keys, which name working folders, and removing the saved data of
//! deleted spaces and profiles (call after the space or profile is removed from the registry, so
//! nothing writes to their folders again).

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_web_kit::WKWebsiteDataStore;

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
