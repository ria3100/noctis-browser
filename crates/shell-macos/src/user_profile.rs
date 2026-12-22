// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Removing the saved data of deleted spaces and profiles. Call after the space or profile is
//! removed from the registry, so nothing writes to their folders again.

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_web_kit::WKWebsiteDataStore;

use crate::space::{ProfileId, SpaceId};

const STORE_REMOVAL_ATTEMPTS: u32 = 5;
const STORE_REMOVAL_RETRY_SECONDS: f64 = 1.0;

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
