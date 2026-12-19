// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Find in page.

use crate::cocoa::WebViewExt;
use std::ptr::NonNull;

use block2::RcBlock;
use noctis_core::find::{Direction, next_match_index};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::{WKFindConfiguration, WKFindResult};

use crate::find_bar;
use crate::window::WindowController;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FindMode {
    /// Find the next (or previous) match after the current one.
    Next,
    /// The query changed: search from the top of the page and recount matches.
    NewQuery,
}

impl WindowController {
    /// Selects the match in `direction` for the find bar's query in the active tab.
    pub(crate) fn find(&self, direction: Direction, mode: FindMode) {
        let ivars = self.ivars();
        let (Some(find_bar), Some(web_view)) = (ivars.find_bar.get(), self.active_web_view())
        else {
            return;
        };
        if find_bar.view.isHidden() {
            return;
        }
        let query = find_bar.field.stringValue();
        if query.length() == 0 {
            ivars.find_index.set(0);
            ivars.find_count.set(0);
            find_bar.count.setStringValue(&NSString::from_str(""));
            return;
        }
        // Searches run on every keystroke and finish in any order; drop stale ones so a late result
        // cannot move the selection out of sync with the displayed index.
        if mode == FindMode::NewQuery {
            ivars.find_generation.set(ivars.find_generation.get() + 1);
        }
        let generation = ivars.find_generation.get();
        let this = self.retain();
        let search = RcBlock::new(move |_result: *mut AnyObject, _error: *mut NSError| {
            let app = this.clone();
            if !app.is_current_find(generation) {
                return;
            }
            let Some(web_view) = app.active_web_view() else {
                return;
            };
            // SAFETY: Creates a new configuration on the main thread.
            let configuration = unsafe { WKFindConfiguration::new(app.mtm()) };
            // SAFETY: The configuration was just created and is not shared.
            unsafe {
                configuration.setBackwards(direction == Direction::Backward);
                configuration.setWraps(true);
                configuration.setCaseSensitive(app.ivars().find_case_sensitive.get());
            }
            let app_for_done = app.clone();
            let done = RcBlock::new(move |result: NonNull<WKFindResult>| {
                // SAFETY: WebKit passes a valid result on the main thread.
                let found = unsafe { result.as_ref().matchFound() };
                if app_for_done.is_current_find(generation) {
                    app_for_done.after_find(found, direction, mode);
                }
            });
            let query = app
                .ivars()
                .find_bar
                .get()
                .map_or_default(|f| f.field.stringValue());
            // SAFETY: Called on the main thread; WebKit calls the handler on the main thread with a valid WKFindResult.
            unsafe {
                web_view.findString_withConfiguration_completionHandler(
                    &query,
                    Some(&configuration),
                    &done,
                );
            };
        });
        if mode == FindMode::NewQuery {
            // With no selection, the search starts from the top of the page.
            web_view.evaluate_script("window.getSelection().removeAllRanges()", Some(&search));
        } else {
            search.call((std::ptr::null_mut(), std::ptr::null_mut()));
        }
    }

    fn is_current_find(&self, generation: u64) -> bool {
        self.ivars().find_generation.get() == generation
    }

    fn after_find(&self, found: bool, direction: Direction, mode: FindMode) {
        let ivars = self.ivars();
        let Some(find_bar) = ivars.find_bar.get() else {
            return;
        };
        if !found {
            ivars.find_index.set(0);
            ivars.find_count.set(0);
            find_bar
                .count
                .setStringValue(&NSString::from_str(find_bar::NOT_FOUND_LABEL));
            return;
        }
        if mode == FindMode::NewQuery {
            ivars.find_index.set(1);
            let Some(web_view) = self.active_web_view() else {
                return;
            };
            let script = find_bar::count_script(
                &find_bar.field.stringValue().to_string(),
                ivars.find_case_sensitive.get(),
            );
            let this = self.retain();
            let generation = ivars.find_generation.get();
            let counted = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                if !this.is_current_find(generation) {
                    return;
                }
                // SAFETY: WebKit calls this on the main thread with an NSNumber or nil.
                let count = unsafe { result.as_ref() }
                    .and_then(|r| r.downcast_ref::<NSNumber>())
                    .map_or(0, |n| usize::try_from(n.integerValue()).unwrap_or(0));
                {
                    let app = &this;
                    // The script may count 0 (e.g. hidden text), but WebKit did find one.
                    app.ivars().find_count.set(count.max(1));
                    app.refresh_find_count();
                }
            });
            web_view.evaluate_script(&script, Some(&counted));
            return;
        }
        ivars.find_index.set(next_match_index(
            ivars.find_index.get(),
            ivars.find_count.get(),
            direction,
        ));
        self.refresh_find_count();
    }

    pub(crate) fn refresh_find_count(&self) {
        let ivars = self.ivars();
        if let Some(find_bar) = ivars.find_bar.get() {
            let text = format!("{} / {}", ivars.find_index.get(), ivars.find_count.get());
            find_bar.count.setStringValue(&NSString::from_str(&text));
        }
    }

    /// Shows the find bar with `text` and searches for it.
    pub(crate) fn find_text(&self, text: &str) {
        let Some(find_bar) = self.ivars().find_bar.get() else {
            return;
        };
        find_bar.field.setStringValue(&NSString::from_str(text));
        find_bar.glass.refresh_theme();
        find_bar.view.setHidden(false);
        self.find(Direction::Forward, FindMode::NewQuery);
    }

    /// Closes the find bar, returning focus to the page.
    pub(crate) fn close_find_bar(&self) {
        let ivars = self.ivars();
        let Some(find_bar) = ivars.find_bar.get() else {
            return;
        };
        if find_bar.view.isHidden() {
            return;
        }
        find_bar.view.setHidden(true);
        if let (Some(window), Some(web_view)) = (ivars.window.get(), self.active_web_view()) {
            window.makeFirstResponder(Some(&web_view));
        }
    }
}
