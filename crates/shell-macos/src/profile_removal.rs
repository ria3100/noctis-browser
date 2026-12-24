// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Removing a deleted profile's WebKit data store and extension storage (WebExtensions/<ID>),
//! which can fail while WebKit still uses them, or be cut short by quitting.
//!
//! The profile's ID is recorded in the data folder when its deletion starts, and taken off once
//! both are gone; at launch only the recorded IDs are tried again. An ID that is registered again
//! is never removed, and nothing is removed while the record cannot be read.

use std::path::Path;
use std::ptr::NonNull;

use block2::RcBlock;
use noctis_storage::data_dir::{self, Read};
use objc2::MainThreadMarker;
use objc2_foundation::{NSArray, NSError, NSUUID};
use objc2_web_kit::WKWebsiteDataStore;
use serde::{Deserialize, Serialize};

use crate::space::ProfileId;

const RECORD_FILE: &str = "pending-profile-removals.json";
const RECORD_VERSION: u32 = 1;
const STORE_REMOVAL_ATTEMPTS: u32 = 5;
const STORE_REMOVAL_RETRY_SECONDS: f64 = 1.0;

/// A deleted profile and what of it is still to remove.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Pending {
    id: String,
    store: bool,
    extensions: bool,
}

#[derive(Clone, Copy)]
enum Part {
    Store,
    Extensions,
}

/// The record's entries; `None` when it exists but cannot be read.
fn parse(read: Read) -> Option<Vec<Pending>> {
    match read {
        Read::Missing => Some(Vec::new()),
        Read::Unreadable => None,
        Read::Data(value) => serde_json::from_value(value).ok(),
    }
}

/// The entries to try again at launch, and the record without the IDs that are registered (those
/// are kept, not removed).
fn due(pending: Vec<Pending>, registered: &[String]) -> Vec<Pending> {
    pending
        .into_iter()
        .filter(|p| !registered.iter().any(|r| r.eq_ignore_ascii_case(&p.id)))
        .collect()
}

/// Notes that `part` of `id` is gone; an entry with nothing left leaves the record.
fn mark_done(pending: &mut Vec<Pending>, id: &str, part: Part) {
    if let Some(entry) = pending.iter_mut().find(|p| p.id == id) {
        match part {
            Part::Store => entry.store = false,
            Part::Extensions => entry.extensions = false,
        }
    }
    pending.retain(|p| p.store || p.extensions);
}

fn record_path() -> Option<std::path::PathBuf> {
    Some(crate::profile::data_dir()?.root().join(RECORD_FILE))
}

fn read_record() -> Option<Vec<Pending>> {
    parse(data_dir::read_versioned(&record_path()?, RECORD_VERSION))
}

/// Changes the record; does nothing when it cannot be read, so that it is not overwritten.
fn update_record(change: impl FnOnce(&mut Vec<Pending>)) {
    let Some(path) = record_path() else {
        return;
    };
    let Some(mut pending) = parse(data_dir::read_versioned(&path, RECORD_VERSION)) else {
        eprintln!("noctis: could not read {}; left as it is", path.display());
        return;
    };
    change(&mut pending);
    crate::profile::write_json(&path, RECORD_VERSION, &serde_json::json!(pending));
}

/// Call first when deleting a profile.
pub(crate) fn record(profile: &ProfileId) {
    if crate::profile::is_temporary() {
        return;
    }
    let id = profile.as_str().to_owned();
    update_record(|pending| {
        if !pending.iter().any(|p| p.id == id) {
            pending.push(Pending {
                id,
                store: true,
                extensions: true,
            });
        }
    });
}

/// Removes a deleted profile's data store and extension storage, once its tabs and extension
/// controller are gone.
pub(crate) fn remove(mtm: MainThreadMarker, profile: &ProfileId) {
    if crate::profile::is_temporary() {
        return;
    }
    let id = profile.as_str().to_owned();
    remove_extensions(&id);
    remove_store(mtm, id, 1);
}

/// At launch, before any data store or extension controller is used: tries the recorded
/// removals again.
pub(crate) fn resume(mtm: MainThreadMarker) {
    if crate::profile::is_temporary() {
        return;
    }
    let Some(pending) = read_record() else {
        return;
    };
    if pending.is_empty() {
        return;
    }
    let registered: Vec<String> = crate::space::profiles()
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    let due = due(pending, &registered);
    update_record(|pending| pending.retain(|p| due.contains(p)));
    for entry in due.iter().filter(|p| p.extensions) {
        remove_extensions(&entry.id);
    }
    let stores: Vec<String> = due.into_iter().filter(|p| p.store).map(|p| p.id).collect();
    if stores.is_empty() {
        return;
    }
    // A store WebKit no longer lists is gone already.
    let found = RcBlock::new(move |ids: NonNull<NSArray<NSUUID>>| {
        // SAFETY: WebKit passes an array of identifiers.
        let ids = unsafe { ids.as_ref() };
        let existing: Vec<String> = ids.iter().map(|id| id.UUIDString().to_string()).collect();
        for id in &stores {
            if existing.iter().any(|e| e.eq_ignore_ascii_case(id)) {
                remove_store(mtm, id.clone(), 1);
            } else {
                update_record(|pending| mark_done(pending, id, Part::Store));
            }
        }
    });
    // SAFETY: On the main thread; the completion handler runs on the main thread.
    unsafe { WKWebsiteDataStore::fetchAllDataStoreIdentifiers(&found, mtm) };
}

/// Deletes WebExtensions/<id>; left for the next launch when it can't be deleted yet.
fn remove_extensions(id: &str) {
    let Some(root) = crate::extensions::purge::webkit_directory() else {
        return;
    };
    let folder = crate::extensions::purge::subdirectories(&root.join("WebExtensions"))
        .into_iter()
        .find(|folder| file_name_is(folder, id));
    if let Some(folder) = folder
        && let Err(error) = std::fs::remove_dir_all(&folder)
    {
        eprintln!("noctis: could not delete a removed profile's extension data: {error}");
        return;
    }
    update_record(|pending| mark_done(pending, id, Part::Extensions));
}

fn file_name_is(path: &Path, id: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case(id))
}

/// WebKit refuses while web views of the store are still alive, which they can be for a moment
/// after their tabs close; tries again after a delay, and at the next launch after the last try.
fn remove_store(mtm: MainThreadMarker, id: String, attempt: u32) {
    let Some(store_id) = crate::webkit::profile_store_id(&ProfileId::new(id.clone())) else {
        return;
    };
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with an error or nil.
        let Some(error) = (unsafe { error.as_ref() }) else {
            update_record(|pending| mark_done(pending, &id, Part::Store));
            return;
        };
        if attempt < STORE_REMOVAL_ATTEMPTS {
            let id = id.clone();
            crate::cocoa::after(STORE_REMOVAL_RETRY_SECONDS, move || {
                remove_store(mtm, id, attempt + 1);
            });
        } else {
            eprintln!(
                "noctis: could not remove the profile's data (tried again at launch): {error:?}"
            );
        }
    });
    // SAFETY: Removes the data store of a deleted profile, whose tabs are closed and whose
    // configuration is dropped; the completion handler runs on the main thread.
    unsafe {
        WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(&store_id, &done, mtm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "11111111-2222-3333-4444-555555555555";
    const B: &str = "66666666-7777-8888-9999-AAAAAAAAAAAA";

    fn entry(id: &str) -> Pending {
        Pending {
            id: id.to_owned(),
            store: true,
            extensions: true,
        }
    }

    #[test]
    fn only_recorded_ids_are_removed() {
        let due = due(vec![entry(A)], &[]);
        assert_eq!(due, vec![entry(A)]);
        assert!(!due.iter().any(|p| p.id == B), "an ID nobody recorded");
        assert_eq!(
            parse(Read::Missing),
            Some(Vec::new()),
            "no record, nothing to remove"
        );
    }

    #[test]
    fn registered_ids_are_not_removed() {
        assert_eq!(due(vec![entry(A)], &[A.to_lowercase()]), Vec::new());
        assert_eq!(
            due(vec![entry(A), entry(B)], &[A.to_owned()]),
            vec![entry(B)]
        );
    }

    #[test]
    fn an_unreadable_record_removes_nothing() {
        assert_eq!(parse(Read::Unreadable), None);
        assert_eq!(parse(Read::Data(serde_json::json!({"id": A}))), None);
        assert_eq!(parse(Read::Data(serde_json::json!([{"id": A}]))), None);
    }

    #[test]
    fn what_failed_stays_recorded() {
        let mut pending = vec![entry(A), entry(B)];
        mark_done(&mut pending, A, Part::Store);
        assert_eq!(
            pending[0],
            Pending {
                id: A.to_owned(),
                store: false,
                extensions: true
            },
            "extension storage still to remove"
        );
        mark_done(&mut pending, A, Part::Extensions);
        assert_eq!(pending, vec![entry(B)]);
        let saved = serde_json::json!(pending);
        assert_eq!(parse(Read::Data(saved)), Some(vec![entry(B)]));
    }
}
