// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Find in page.

use crate::cocoa::WebViewExt;
use std::ptr::NonNull;

use block2::RcBlock;
use noctis_core::find::{Direction, next_match_index};
use objc2::rc::Weak;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::{WKFindConfiguration, WKFindResult};

use crate::find_bar;
use crate::swift_ui::contract::{Action, FindBarAction, FindBarSnapshot};
use crate::window::WindowController;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FindMode {
    /// Find the next (or previous) match after the current one.
    Next,
    /// The query changed: search from the top of the page and recount matches.
    NewQuery,
}

/// The outcome of the find bar's search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum FindResult {
    /// No query.
    #[default]
    None,
    NotFound,
    /// The selected match's position (from 1) among `count`.
    Match {
        index: usize,
        count: usize,
    },
}

impl FindResult {
    fn text(self) -> String {
        match self {
            Self::None => String::new(),
            Self::NotFound => find_bar::NOT_FOUND_LABEL.to_owned(),
            Self::Match { index, count } => format!("{index} / {count}"),
        }
    }
}

/// What the find bar shows apart from the query being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FindSnapshot {
    pub(super) open: bool,
    pub(super) result: FindResult,
    pub(super) case_sensitive: bool,
}

impl WindowController {
    /// Selects the match in `direction` for the find bar's query in the active tab.
    pub(crate) fn find(&self, direction: Direction, mode: FindMode) {
        let ivars = self.ivars();
        let (Some(find_bar), Some(web_view)) = (ivars.find_bar.get(), self.active_web_view())
        else {
            return;
        };
        if !ivars.state.find_bar_open() {
            return;
        }
        if find_bar.query().is_empty() {
            self.show_find_result(FindResult::None);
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
                .map_or_default(find_bar::FindBar::query);
            let query = NSString::from_str(&query);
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
            self.show_find_result(FindResult::NotFound);
            return;
        }
        if mode == FindMode::NewQuery {
            // At the first match until the count arrives; the shown count stays meanwhile.
            let count = match ivars.find_result.get() {
                FindResult::Match { count, .. } => count,
                _ => 0,
            };
            ivars.find_result.set(FindResult::Match { index: 1, count });
            let Some(web_view) = self.active_web_view() else {
                return;
            };
            let script = find_bar::count_script(&find_bar.query(), ivars.find_case_sensitive.get());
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
                // The script may count 0 (e.g. hidden text), but WebKit did find one.
                this.show_find_result(FindResult::Match {
                    index: 1,
                    count: count.max(1),
                });
            });
            web_view.evaluate_script(&script, Some(&counted));
            return;
        }
        if let FindResult::Match { index, count } = ivars.find_result.get() {
            self.show_find_result(FindResult::Match {
                index: next_match_index(index, count, direction),
                count,
            });
        }
    }

    fn show_find_result(&self, result: FindResult) {
        self.ivars().find_result.set(result);
        self.draw_find_bar();
    }

    /// The find bar's snapshot; the query being typed stays in the field.
    pub(super) fn find_snapshot(&self) -> FindSnapshot {
        let ivars = self.ivars();
        FindSnapshot {
            open: ivars.state.find_bar_open(),
            result: ivars.find_result.get(),
            case_sensitive: ivars.find_case_sensitive.get(),
        }
    }

    /// Puts the find bar at the page's top right, clear of the device bar and a confirmation. The
    /// Swift bar stays within the active side of Split View and narrows with it.
    pub(super) fn layout_find_bar(&self, page: objc2_foundation::NSRect) {
        if let Some(find_bar) = self.ivars().find_bar.get() {
            let above = [self.responsive_bar_frame(page), self.approval_bar_frame()];
            let (area, width) = if find_bar.folds() {
                let area = self
                    .active_tab()
                    .and_then(|id| self.split_frame(id, page.size))
                    .map_or(page, |side| {
                        let x = page.origin.x + side.origin.x;
                        objc2_foundation::NSRect::new(
                            objc2_foundation::NSPoint::new(x, page.origin.y),
                            objc2_foundation::NSSize::new(side.size.width, page.size.height),
                        )
                    });
                (area, find_bar::fitted_width(area.size.width))
            } else {
                (page, find_bar::WIDTH)
            };
            find_bar.view.setFrame(find_bar::frame(area, width, above));
        }
    }

    /// Sets the find bar's views from its snapshot.
    pub(super) fn draw_find_bar(&self) {
        let snapshot = self.find_snapshot();
        let Some(find_bar) = self.ivars().find_bar.get() else {
            return;
        };
        find_bar.view.setHidden(!snapshot.open);
        let not_found =
            (snapshot.result == FindResult::NotFound).then(|| tr!("window-find-not-found"));
        find_bar.show(&snapshot.result.text(), not_found, snapshot.case_sensitive);
    }

    /// The Swift find bar, or `None` to use the AppKit one.
    pub(super) fn make_swift_find_bar(&self) -> Option<find_bar::FindBar> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let snapshot = FindBarSnapshot {
            query: String::new(),
            revision: 0,
            count: String::new(),
            case_sensitive: false,
        };
        let controller = Weak::from_retained(&self.retain());
        crate::swift_ui::make_find_bar_view(&snapshot, move |action| {
            if let (Some(controller), Action::FindBar { action }) = (controller.load(), action) {
                controller.perform_find_bar(action);
            }
        })
        .map(find_bar::FindBar::swift)
    }

    fn perform_find_bar(&self, action: FindBarAction) {
        match action {
            FindBarAction::Query { text } => {
                if let Some(find_bar) = self.ivars().find_bar.get() {
                    find_bar.typed(text);
                }
                self.find(Direction::Forward, FindMode::NewQuery);
            }
            FindBarAction::Next { backward } => self.find(
                if backward {
                    Direction::Backward
                } else {
                    Direction::Forward
                },
                FindMode::Next,
            ),
            FindBarAction::ToggleCase => self.toggle_find_case(),
            FindBarAction::Close => self.close_find_bar(),
        }
    }

    pub(super) fn toggle_find_case(&self) {
        let on = !self.ivars().find_case_sensitive.get();
        self.ivars().find_case_sensitive.set(on);
        self.draw_find_bar();
        self.find(Direction::Forward, FindMode::NewQuery);
    }

    /// Shows the find bar with `text` and searches for it.
    pub(crate) fn find_text(&self, text: &str) {
        let Some(find_bar) = self.ivars().find_bar.get() else {
            return;
        };
        find_bar.set_query(text);
        find_bar.refresh_theme();
        self.set_find_bar_open(true);
        self.find(Direction::Forward, FindMode::NewQuery);
    }

    /// Closes the find bar, returning focus to the page.
    pub(crate) fn close_find_bar(&self) {
        let ivars = self.ivars();
        if ivars.find_bar.get().is_none() || !ivars.state.find_bar_open() {
            return;
        }
        self.set_find_bar_open(false);
        if let (Some(window), Some(web_view)) = (ivars.window.get(), self.active_web_view()) {
            window.makeFirstResponder(Some(&web_view));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_count_reads_as_position_of_total() {
        assert_eq!(FindResult::None.text(), "");
        assert_eq!(FindResult::NotFound.text(), find_bar::NOT_FOUND_LABEL);
        assert_eq!(FindResult::Match { index: 2, count: 7 }.text(), "2 / 7");
    }
}
