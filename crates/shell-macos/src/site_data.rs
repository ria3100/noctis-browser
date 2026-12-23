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
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSButton, NSControlStateValueOff,
    NSControlStateValueOn, NSModalResponse, NSPopUpButton, NSView, NSWindow,
};
use objc2_foundation::{NSDate, NSMutableSet, NSPoint, NSRect, NSSet, NSSize, NSString};
use objc2_web_kit::{
    WKWebsiteDataStore, WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeFetchCache,
    WKWebsiteDataTypeMemoryCache, WKWebsiteDataTypeOfflineWebApplicationCache,
};

use crate::space::{ProfileId, SpaceId};
use crate::ui::tokens::spacing;
use crate::window::WindowController;

const ACCESSORY_WIDTH: f64 = 280.0;
const ROW_HEIGHT: f64 = 24.0;
const POPUP_HEIGHT: f64 = 26.0;
/// Space between the checkboxes and the period.
const GAP: f64 = spacing::STANDARD;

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
fn period_start(index: isize) -> Option<i64> {
    match index {
        0 => Some(crate::library::now() - 60 * 60),
        1 => Some(crate::library::start_of_day(0)),
        2 => Some(crate::library::start_of_day(-1)),
        _ => None,
    }
}

fn checkbox(mtm: MainThreadMarker, title: &str, checked: bool, y: f64) -> Retained<NSButton> {
    // SAFETY: No target or action; the state is only read later.
    let button = unsafe {
        NSButton::checkboxWithTitle_target_action(&NSString::from_str(title), None, None, mtm)
    };
    button.setState(if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    button.setFrame(NSRect::new(
        NSPoint::new(0.0, y),
        NSSize::new(ACCESSORY_WIDTH, ROW_HEIGHT),
    ));
    button
}

/// The period to clear, at `y` (above the profile menu if there is one).
fn period_popup(mtm: MainThreadMarker, y: f64) -> Retained<NSPopUpButton> {
    let periods = NSPopUpButton::initWithFrame_pullsDown(
        NSPopUpButton::alloc(mtm),
        NSRect::new(
            NSPoint::new(0.0, y),
            NSSize::new(ACCESSORY_WIDTH, POPUP_HEIGHT),
        ),
        false,
    );
    for title in [
        tr!("library-clear-last-hour"),
        tr!("library-clear-today"),
        tr!("library-clear-today-yesterday"),
        tr!("privacy-clear-all-time"),
    ] {
        periods.addItemWithTitle(&NSString::from_str(&title));
    }
    periods.selectItemAtIndex(1);
    periods
}

/// All Profiles, then each profile in `profiles`.
fn scope_popup(mtm: MainThreadMarker, profiles: &[ProfileId]) -> Retained<NSPopUpButton> {
    let scope = NSPopUpButton::initWithFrame_pullsDown(
        NSPopUpButton::alloc(mtm),
        NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(ACCESSORY_WIDTH, POPUP_HEIGHT),
        ),
        false,
    );
    crate::cocoa::add_popup_item(&scope, &tr!("privacy-clear-all-profiles"));
    for profile in profiles {
        crate::cocoa::add_popup_item(&scope, &crate::space::profile_name(profile));
    }
    scope
}

fn is_checked(button: &NSButton) -> bool {
    button.state() == NSControlStateValueOn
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
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&tr!(
            "privacy-clear-browsing-data-title"
        )));
        let several = crate::space::has_several_profiles();
        let message = if several {
            tr!("privacy-clear-browsing-data-message-profiles")
        } else {
            tr!("privacy-clear-browsing-data-message")
        };
        alert.setInformativeText(&NSString::from_str(&message));

        let popups = if several { 2.0 } else { 1.0 };
        let height = 5.0 * ROW_HEIGHT + GAP + popups * POPUP_HEIGHT + GAP;
        let accessory = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(ACCESSORY_WIDTH, height)),
        );
        let history = checkbox(
            mtm,
            &tr!("privacy-clear-history-option"),
            initial.history,
            height - ROW_HEIGHT,
        );
        let site_data = checkbox(
            mtm,
            &tr!("settings-site-data"),
            initial.site_data,
            height - 2.0 * ROW_HEIGHT,
        );
        let cache = checkbox(
            mtm,
            &tr!("settings-cache"),
            initial.cache,
            height - 3.0 * ROW_HEIGHT,
        );
        let terminal = checkbox(
            mtm,
            &tr!("privacy-clear-terminal-option"),
            initial.terminal,
            height - 4.0 * ROW_HEIGHT,
        );
        let downloads = checkbox(
            mtm,
            &tr!("privacy-clear-downloads-option"),
            initial.downloads,
            height - 5.0 * ROW_HEIGHT,
        );
        for button in [&history, &site_data, &cache, &terminal, &downloads] {
            accessory.addSubview(button);
        }
        let periods = period_popup(mtm, (popups - 1.0) * (POPUP_HEIGHT + GAP));
        let profiles = crate::space::profiles();
        let scope = scope_popup(mtm, &profiles);
        if several {
            accessory.addSubview(&scope);
        }
        accessory.addSubview(&periods);
        alert.setAccessoryView(Some(&accessory));

        let clear = alert.addButtonWithTitle(&NSString::from_str(&tr!("privacy-clear")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("privacy-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &clear, &cancel);
        let window = window_for_sheet.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let _ = &escape;
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let selection = Selection {
                history: is_checked(&history),
                site_data: is_checked(&site_data),
                cache: is_checked(&cache),
                terminal: is_checked(&terminal),
                downloads: is_checked(&downloads),
            };
            let since = period_start(periods.indexOfSelectedItem());
            // Item 0 is All Profiles, also chosen while the menu is not shown.
            let profile = usize::try_from(scope.indexOfSelectedItem() - 1)
                .ok()
                .and_then(|i| profiles.get(i));
            clear_browsing_data(mtm, selection, since, profile, &window);
        });
        alert.beginSheetModalForWindow_completionHandler(window_for_sheet, Some(&handler));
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
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr!(
            "privacy-clear-browsing-data-done"
        )));
        alert.beginSheetModalForWindow_completionHandler(&window, None);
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
