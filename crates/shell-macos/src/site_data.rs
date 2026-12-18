// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! "Browsing data" settings: clears caches, cookies and other site data from regular windows
//! of every space (private windows never persist it) and the extension pages' data store
//! of the Personal space.

use std::cell::Cell;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSWindow};
use objc2_foundation::{NSDate, NSSet, NSString};
use objc2_web_kit::{
    WKWebsiteDataStore, WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeFetchCache,
    WKWebsiteDataTypeMemoryCache, WKWebsiteDataTypeOfflineWebApplicationCache,
};

use crate::window::WindowController;

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Cached pages and images; login state survives.
    Cache,
    /// Everything sites stored, including cookies and local storage; logs the user out.
    All,
}

impl Kind {
    fn texts(self) -> (String, String, String) {
        match self {
            Kind::Cache => (
                tr!("privacy-clear-cache-title"),
                tr!("privacy-clear-cache-message"),
                tr!("privacy-clear-cache-done"),
            ),
            Kind::All => (
                tr!("privacy-clear-site-data-title"),
                tr!("privacy-clear-site-data-message"),
                tr!("privacy-clear-site-data-done"),
            ),
        }
    }

    fn data_types(self, mtm: objc2::MainThreadMarker) -> Retained<NSSet<NSString>> {
        match self {
            // SAFETY: Only reads constants defined by WebKit.
            Kind::Cache => unsafe {
                NSSet::from_slice(&[
                    WKWebsiteDataTypeDiskCache,
                    WKWebsiteDataTypeMemoryCache,
                    WKWebsiteDataTypeFetchCache,
                    WKWebsiteDataTypeOfflineWebApplicationCache,
                ])
            },
            // SAFETY: Only obtains WebKit's list of data types.
            Kind::All => unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) },
        }
    }
}

impl WindowController {
    /// Asks for confirmation on a sheet, then clears site data of regular windows.
    pub(crate) fn confirm_clear_site_data(&self, window_for_sheet: &NSWindow, kind: Kind) {
        let (title, message, done_message) = kind.texts();
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(&message));
        let clear = alert.addButtonWithTitle(&NSString::from_str(&tr!("privacy-clear")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("privacy-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &clear, &cancel);
        let this = self.retain();
        let window = window_for_sheet.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let _ = &escape;
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let mtm = this.mtm();
            let mut stores: Vec<_> = crate::space::all()
                .iter()
                .map(|space| crate::webkit::space_data_store(mtm, &space.id))
                .collect();
            stores.extend(crate::extensions::personal_pages_store(mtm));
            let remaining = Rc::new(Cell::new(stores.len()));
            let window = window.clone();
            let done_message = done_message.clone();
            let done = RcBlock::new(move || {
                remaining.set(remaining.get().saturating_sub(1));
                if remaining.get() > 0 {
                    return;
                }
                let alert = NSAlert::new(mtm);
                alert.setMessageText(&NSString::from_str(&done_message));
                alert.beginSheetModalForWindow_completionHandler(&window, None);
            });
            for store in stores {
                // SAFETY: The completion handler runs on the main thread and only captures main-thread objects.
                unsafe {
                    store.removeDataOfTypes_modifiedSince_completionHandler(
                        &kind.data_types(mtm),
                        &NSDate::distantPast(),
                        &done,
                    );
                }
            }
        });
        alert.beginSheetModalForWindow_completionHandler(window_for_sheet, Some(&handler));
    }
}
