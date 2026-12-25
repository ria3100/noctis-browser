// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Clear Browsing Data: history, cookies and site data, and caches of every profile (or a chosen
//! one, shown by the names of its spaces) for a chosen period. Private windows never persist any of
//! it.

use std::cell::Cell;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::NSWindow;
use objc2_foundation::{NSDate, NSMutableSet, NSSet, NSString};
use objc2_web_kit::{
    WKWebsiteDataStore, WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeFetchCache,
    WKWebsiteDataTypeMemoryCache, WKWebsiteDataTypeOfflineWebApplicationCache,
};

use crate::space::{ProfileId, SpaceId};
use crate::window::WindowController;

/// What to clear; the dialog starts with these checked.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one independent checkbox per kind of data"
)]
pub(crate) struct Selection {
    pub(crate) history: bool,
    pub(crate) site_data: bool,
    pub(crate) cache: bool,
    /// Saved terminal text and recently closed terminals.
    pub(crate) terminal: bool,
    /// The Downloads list (files stay).
    pub(crate) downloads: bool,
}

impl Selection {
    pub(crate) const HISTORY: Self = Self {
        history: true,
        site_data: false,
        cache: false,
        terminal: false,
        downloads: false,
    };
    pub(crate) const DEFAULT: Self = Self {
        history: true,
        site_data: false,
        cache: true,
        terminal: false,
        downloads: false,
    };
}

/// Cache data types, also cleared with site data.
fn cache_types() -> Retained<NSSet<NSString>> {
    // SAFETY: Only reads constants defined by WebKit.
    unsafe {
        NSSet::from_slice(&[
            WKWebsiteDataTypeDiskCache,
            WKWebsiteDataTypeMemoryCache,
            WKWebsiteDataTypeFetchCache,
            WKWebsiteDataTypeOfflineWebApplicationCache,
        ])
    }
}

fn data_types(mtm: MainThreadMarker, selection: Selection) -> Retained<NSSet<NSString>> {
    let types = NSMutableSet::<NSString>::new();
    if selection.site_data {
        // SAFETY: Only obtains WebKit's list of data types.
        let all = unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) };
        types.unionSet(&all);
    }
    if selection.cache {
        types.unionSet(&cache_types());
    }
    Retained::into_super(types)
}

/// Start of the period chosen at `index` in the period popup (Unix seconds); `None` for all time.
fn period_start(index: usize) -> Option<i64> {
    match index {
        0 => Some(crate::library::now() - 60 * 60),
        1 => Some(crate::library::start_of_day(0)),
        2 => Some(crate::library::start_of_day(-1)),
        _ => None,
    }
}

/// The period chosen at first: today.
const PERIOD_TODAY: usize = 1;

impl Selection {
    /// The checkboxes of `clear_confirmation`, in order; `None` unless all five are there.
    fn from_toggles(toggles: &[bool]) -> Option<Self> {
        let [history, site_data, cache, terminal, downloads] = *toggles else {
            return None;
        };
        Some(Self {
            history,
            site_data,
            cache,
            terminal,
            downloads,
        })
    }
}

/// Clearing browsing data: what (checked as in `initial`), the period and, with several
/// `profiles` (their names), from which. Return and Esc cancel.
fn clear_confirmation(initial: Selection, profiles: &[String]) -> crate::sheet::Confirmation {
    let several = profiles.len() > 1;
    let mut confirmation = crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("privacy-clear-browsing-data-title"),
        tr!("privacy-clear"),
        tr!("privacy-cancel"),
    )
    .message(if several {
        tr!("privacy-clear-browsing-data-message-profiles")
    } else {
        tr!("privacy-clear-browsing-data-message")
    })
    .toggle(tr!("privacy-clear-history-option"), initial.history)
    .toggle(tr!("settings-site-data"), initial.site_data)
    .toggle(tr!("settings-cache"), initial.cache)
    .toggle(tr!("privacy-clear-terminal-option"), initial.terminal)
    .toggle(tr!("privacy-clear-downloads-option"), initial.downloads)
    .untitled_choice(
        tr!("privacy-clear-period"),
        vec![
            tr!("library-clear-last-hour"),
            tr!("library-clear-today"),
            tr!("library-clear-today-yesterday"),
            tr!("privacy-clear-all-time"),
        ],
        PERIOD_TODAY,
    );
    if several {
        let mut scopes = vec![tr!("privacy-clear-all-profiles")];
        scopes.extend(profiles.iter().cloned());
        confirmation = confirmation.untitled_choice(tr!("privacy-clear-profile"), scopes, 0);
    }
    confirmation
}

impl WindowController {
    /// Asks what, which period and (with several profiles) from which profile to clear on a sheet
    /// over `window_for_sheet`, then clears it.
    pub(crate) fn confirm_clear_browsing_data(
        &self,
        window_for_sheet: &NSWindow,
        initial: Selection,
    ) {
        let mtm = self.mtm();
        let profiles = crate::space::profiles();
        let names: Vec<String> = profiles.iter().map(crate::space::profile_name).collect();
        let confirmation = clear_confirmation(initial, &names);
        let window = window_for_sheet.retain();
        crate::sheet::present(Some(window_for_sheet), &confirmation, move |reply| {
            let Some(selection) = Selection::from_toggles(&reply.toggles) else {
                return;
            };
            let since = period_start(reply.choices.first().copied().unwrap_or(PERIOD_TODAY));
            // Choice 0 is All Profiles; with one profile there is no choice.
            let profile = reply
                .choices
                .get(1)
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| profiles.get(i));
            clear_browsing_data(mtm, selection, since, profile, &window);
        });
    }
}

/// Clears `selection` changed since `since` (all time when `None`) in `profile` and all its spaces
/// (everything when `None`), then reports on `window`. Terminal content and the Downloads list are
/// not per space, and recently closed tabs and windows have no time, so those are cleared whole.
fn clear_browsing_data(
    mtm: MainThreadMarker,
    selection: Selection,
    since: Option<i64>,
    profile: Option<&ProfileId>,
    window: &NSWindow,
) {
    if profile.is_some_and(|p| !crate::space::has_profile(p)) {
        return;
    }
    // `None` stands for every space.
    let spaces: Vec<Option<SpaceId>> = match profile {
        Some(profile) => crate::space::spaces_of(profile)
            .into_iter()
            .map(|s| Some(s.id))
            .collect(),
        None => vec![None],
    };
    if selection.history {
        crate::library::clear_history_in(profile, since);
        crate::swipe::forget_pages();
        for space in &spaces {
            crate::window::recently_closed::forget(space.as_ref());
        }
        crate::favicon_cache::clear_since(profile, since);
        crate::site_permissions::clear_last_used(profile, since);
    }
    if selection.cache {
        let tabs = crate::window::all_controllers()
            .iter()
            .flat_map(|c| {
                spaces
                    .iter()
                    .flat_map(|space| c.tab_ids_in_space(space.as_ref()))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<u64>>();
        crate::agent::translate::forget_pages(|page| tabs.contains(&page));
        crate::favicon_cache::clear(profile);
    }
    if selection.terminal {
        crate::terminal_restore::clear();
    }
    if selection.downloads {
        crate::downloads::manager(mtm).clear();
    }
    let mut stores: Vec<Retained<WKWebsiteDataStore>> = Vec::new();
    if selection.site_data || selection.cache {
        stores.extend(
            crate::space::profiles()
                .iter()
                .filter(|each| profile.is_none_or(|p| p == *each))
                .map(|each| {
                    // The temporary profile's stores are not persistent: only the configuration
                    // holds the one its pages use.
                    if crate::profile::is_temporary() {
                        // SAFETY: Getter of a configuration on the main thread.
                        unsafe {
                            crate::webkit::profile_configuration(mtm, each).websiteDataStore()
                        }
                    } else {
                        crate::webkit::profile_data_store(mtm, each)
                    }
                }),
        );
    }
    let remaining = Rc::new(Cell::new(stores.len()));
    let window = window.retain();
    let report = move || {
        let notice = crate::sheet::Confirmation::notice(
            tr!("privacy-clear-browsing-data-done"),
            tr!("window-ok"),
        );
        crate::sheet::present(Some(&window), &notice, |_| {});
    };
    if stores.is_empty() {
        report();
        return;
    }
    let done = RcBlock::new(move || {
        remaining.set(remaining.get().saturating_sub(1));
        if remaining.get() == 0 {
            report();
        }
    });
    #[expect(clippy::cast_precision_loss, reason = "Unix seconds fit in f64")]
    let date = since.map_or_else(NSDate::distantPast, |s| {
        NSDate::dateWithTimeIntervalSince1970(s as f64)
    });
    let types = data_types(mtm, selection);
    for store in stores {
        // SAFETY: The completion handler runs on the main thread and only captures main-thread objects.
        unsafe {
            store.removeDataOfTypes_modifiedSince_completionHandler(&types, &date, &done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PERIOD_TODAY, Selection, clear_confirmation};

    #[test]
    fn clearing_defaults_to_cancel_and_reads_back_each_checkbox() {
        let one = clear_confirmation(Selection::HISTORY, &["Personal".into()]);
        assert_eq!(one.kind, crate::sheet::Kind::Destructive);
        assert_eq!(one.items.len(), 6, "five checkboxes and the period");
        let several = clear_confirmation(Selection::HISTORY, &["Personal".into(), "Work".into()]);
        assert_eq!(several.items.len(), 7, "and the profile");
        let menus = several
            .items
            .iter()
            .filter(|item| matches!(item, crate::sheet::Item::Choice { label, titled: false, .. } if !label.is_empty()))
            .count();
        assert_eq!(menus, 2, "both menus have a name for VoiceOver");
        let read = Selection::from_toggles(&[true, false, true, false, true]).expect("five");
        assert!(read.history && !read.site_data && read.cache && !read.terminal && read.downloads);
        assert!(Selection::from_toggles(&[true]).is_none());
        assert!(super::period_start(PERIOD_TODAY).is_some());
        assert!(super::period_start(3).is_none(), "all time");
    }
}
