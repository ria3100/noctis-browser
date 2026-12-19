// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Clear Browsing Data: history, cookies and site data, and caches of every space for a chosen
//! period, plus the extension pages' data store of the Personal space. Private windows never
//! persist any of it.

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

use crate::window::WindowController;

const ACCESSORY_WIDTH: f64 = 280.0;
const ROW_HEIGHT: f64 = 24.0;
const POPUP_HEIGHT: f64 = 26.0;
/// Space between the checkboxes and the period.
const GAP: f64 = 8.0;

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
}

impl Selection {
    pub(crate) const HISTORY: Self = Self {
        history: true,
        site_data: false,
        cache: false,
        terminal: false,
    };
    pub(crate) const SITE_DATA: Self = Self {
        history: false,
        site_data: true,
        cache: false,
        terminal: false,
    };
    pub(crate) const CACHE: Self = Self {
        history: false,
        site_data: false,
        cache: true,
        terminal: false,
    };
    pub(crate) const DEFAULT: Self = Self {
        history: true,
        site_data: false,
        cache: true,
        terminal: false,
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

fn is_checked(button: &NSButton) -> bool {
    button.state() == NSControlStateValueOn
}

impl WindowController {
    /// Asks what and which period to clear on a sheet over `window_for_sheet`, then clears it
    /// from every space.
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
        alert.setInformativeText(&NSString::from_str(&tr!(
            "privacy-clear-browsing-data-message"
        )));

        let height = 4.0 * ROW_HEIGHT + GAP + POPUP_HEIGHT;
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
        for button in [&history, &site_data, &cache, &terminal] {
            accessory.addSubview(button);
        }
        let periods = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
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
            };
            let since = period_start(periods.indexOfSelectedItem());
            clear_browsing_data(mtm, selection, since, &window);
        });
        alert.beginSheetModalForWindow_completionHandler(window_for_sheet, Some(&handler));
    }
}

/// Clears `selection` changed since `since` (all time when `None`), then reports on `window`.
fn clear_browsing_data(
    mtm: MainThreadMarker,
    selection: Selection,
    since: Option<i64>,
    window: &NSWindow,
) {
    if selection.history {
        crate::library::clear_all_history(since);
    }
    if selection.terminal {
        crate::terminal_restore::clear();
    }
    let mut stores: Vec<Retained<WKWebsiteDataStore>> = Vec::new();
    if selection.site_data || selection.cache {
        stores.extend(
            crate::space::all()
                .iter()
                .map(|space| crate::webkit::space_data_store(mtm, &space.id)),
        );
        stores.extend(crate::extensions::personal_pages_store(mtm));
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
