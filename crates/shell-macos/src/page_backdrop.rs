// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! In the dark appearance, shows the new tab page's backdrop instead of a white web view while
//! there is no page to show.
//!
//! WebKit keeps the previous page on screen until the next one draws, so nothing is done while
//! a page is shown. The web view stops drawing its white background, over the backdrop, while a
//! load runs before the first page has drawn, and while a page that finished loading is still
//! empty. It draws the background again as soon as the page draws, because a page without a
//! background of its own relies on it.
//!
//! A new web view stops drawing its background before its first load: the empty document it
//! starts with is drawn at once, and stays until the page draws.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{MainThreadOnly, msg_send};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAutoresizingMaskOptions, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};

use crate::cocoa::WebViewExt;
use crate::ui::tokens::radius;

/// How long an empty page may keep the backdrop, in case it draws in a way that goes unnoticed.
const EMPTY_PAGE_SECONDS: f64 = 5.0;
/// How long a web view without a page waits for a load to begin.
const LOAD_START_SECONDS: f64 = 1.0;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    /// The web view was made.
    Created,
    /// The web view has no page to show and is about to load one.
    Emptied,
    /// The web view became busy, a little before `LoadStarted`.
    Loading,
    LoadStarted,
    Committed,
    /// The page's first layout with something to draw.
    Drew,
    Finished,
    /// The load failed or stopped, or never began.
    Stopped,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shown {
    #[default]
    Nothing,
    Page,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Backdrop {
    #[default]
    Off,
    /// No background is drawn, and nothing is shown in its place yet.
    Ready,
    UntilDrawn,
    UntilFilled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Page {
    shown: Shown,
    backdrop: Backdrop,
    /// Counts loads, so answers about an earlier page are ignored.
    load: u64,
}

impl Page {
    /// `own`: whether the web view is empty and no other page can write into it, so that only the
    /// new tab page is seen there.
    fn after(mut self, event: Event, own: bool) -> Self {
        let idle = if own { Backdrop::Ready } else { Backdrop::Off };
        match event {
            Event::Created => self.backdrop = Backdrop::Ready,
            Event::Emptied => {
                self.shown = Shown::Nothing;
                self.backdrop = Backdrop::UntilDrawn;
                self.load += 1;
            }
            Event::Loading => {
                if self.backdrop == Backdrop::Ready {
                    self.backdrop = Backdrop::UntilDrawn;
                }
            }
            Event::LoadStarted => {
                self.load += 1;
                if self.shown == Shown::Nothing {
                    self.backdrop = Backdrop::UntilDrawn;
                }
            }
            Event::Committed => {
                if own {
                    self.shown = Shown::Nothing;
                }
            }
            Event::Drew | Event::Finished => {
                self.shown = if own { Shown::Nothing } else { Shown::Page };
                self.backdrop = idle;
            }
            Event::Stopped => {
                if matches!(self.backdrop, Backdrop::Ready | Backdrop::UntilDrawn) {
                    self.backdrop = idle;
                }
            }
        }
        self
    }

    /// The page of load `load` finished without anything to show.
    fn found_empty(mut self, load: u64) -> Self {
        if self.load == load && self.shown == Shown::Page {
            self.shown = Shown::Nothing;
            self.backdrop = Backdrop::UntilFilled;
        }
        self
    }

    /// The empty page of load `load` shows something, or has had its time.
    fn filled(mut self, load: u64) -> Self {
        if self.load == load && self.backdrop == Backdrop::UntilFilled {
            self.shown = Shown::Page;
            self.backdrop = Backdrop::Off;
        }
        self
    }
}

struct State {
    web_view: Weak<WKWebView>,
    page: Page,
    applied: Applied,
}

/// What the web view was last set to.
#[derive(Clone, Default)]
struct Applied {
    clear: bool,
    view: Option<Retained<NSVisualEffectView>>,
}

thread_local! {
    static STATES: RefCell<Vec<State>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn notify(web_view: &WKWebView, event: Event) {
    let own = is_own(web_view);
    let page = update(web_view, |page| page.after(event, own));
    match event {
        Event::Finished if page.shown == Shown::Page && is_dark(web_view) => {
            look_for_empty_page(web_view, page.load);
        }
        Event::Created | Event::Emptied => stop_waiting_for_load(web_view, page.load),
        _ => {}
    }
}

fn is_own(web_view: &WKWebView) -> bool {
    crate::page_url::committed(web_view).is_none_or(|url| crate::page_url::is_blank(&url))
        && crate::page_url::opener(web_view).is_none()
}

fn is_dark(web_view: &WKWebView) -> bool {
    crate::ui::is_dark(&web_view.effectiveAppearance())
}

fn with_state<R>(web_view: &WKWebView, f: impl FnOnce(&mut State) -> R) -> R {
    STATES.with_borrow_mut(|states| {
        states.retain(|s| s.web_view.load().is_some());
        let index = states
            .iter()
            .position(|s| {
                s.web_view
                    .load()
                    .is_some_and(|w| std::ptr::eq(&raw const *w, web_view))
            })
            .unwrap_or_else(|| {
                states.push(State {
                    web_view: Weak::new(web_view),
                    page: Page::default(),
                    applied: Applied::default(),
                });
                states.len() - 1
            });
        f(&mut states[index])
    })
}

/// Changes the web view's page, then its background and the backdrop to match.
fn update(web_view: &WKWebView, change: impl FnOnce(Page) -> Page) -> Page {
    let (page, before) = with_state(web_view, |state| {
        state.page = change(state.page);
        (state.page, state.applied.clone())
    });
    // In the light appearance the web view's own background fits.
    let clear = page.backdrop != Backdrop::Off && is_dark(web_view);
    if clear != before.clear {
        set_draws_background(web_view, !clear);
    }
    let view = if clear && page.backdrop != Backdrop::Ready {
        before.view.or_else(|| add_backdrop(web_view))
    } else {
        if let Some(view) = before.view {
            view.removeFromSuperview();
        }
        None
    };
    with_state(web_view, |state| state.applied = Applied { clear, view });
    page
}

fn add_backdrop(web_view: &WKWebView) -> Option<Retained<NSVisualEffectView>> {
    // SAFETY: Only reads the parent view.
    let host = unsafe { web_view.superview() }?;
    let backdrop = crate::ui::chrome_backdrop(web_view.mtm());
    crate::ui::round_corners(&backdrop, radius::PANEL);
    let active = web_view
        .window()
        .is_some_and(|w| w.isKeyWindow() || w.isMainWindow());
    crate::ui::set_new_tab_page_backdrop_active(&backdrop, active);
    backdrop.setFrame(host.bounds());
    backdrop.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    host.addSubview_positioned_relativeTo(&backdrop, NSWindowOrderingMode::Below, Some(web_view));
    Some(backdrop)
}

fn set_draws_background(web_view: &WKWebView, draws: bool) {
    // SAFETY: Sets the drawsBackground key, which WKWebView accepts, to an NSNumber.
    unsafe {
        let _: () = msg_send![
            web_view,
            setValue: &*NSNumber::new_bool(draws),
            forKey: &*NSString::from_str("drawsBackground")
        ];
    }
}

/// Draws the background again when no load began, for a window a page writes into instead.
fn stop_waiting_for_load(web_view: &WKWebView, load: u64) {
    let web_view = Weak::new(web_view);
    crate::cocoa::after(LOAD_START_SECONDS, move || {
        if let Some(web_view) = web_view.load().filter(|w| !w.is_loading()) {
            let own = is_own(&web_view);
            update(&web_view, |page| {
                if page.load == load {
                    page.after(Event::Stopped, own)
                } else {
                    page
                }
            });
        }
    });
}

/// A page whose scripts have yet to add its content finishes loading empty, and would be white.
fn look_for_empty_page(web_view: &WKWebView, load: u64) {
    let page = Weak::new(web_view);
    let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with an NSNumber (boolean) or nil.
        let empty = unsafe { result.as_ref() }
            .and_then(|r| r.downcast_ref::<NSNumber>())
            .is_some_and(NSNumber::boolValue);
        if let Some(web_view) = page.load().filter(|_| empty) {
            let page = update(&web_view, |page| page.found_empty(load));
            if page.load == load && page.backdrop == Backdrop::UntilFilled {
                wait_until_filled(&web_view, load);
            }
        }
    });
    web_view.evaluate_in_client_world(crate::scripts::PAGE_IS_BLANK, Some(&handler));
}

fn wait_until_filled(web_view: &WKWebView, load: u64) {
    let filled = {
        let web_view = Weak::new(web_view);
        move || {
            if let Some(web_view) = web_view.load() {
                update(&web_view, |page| page.filled(load));
            }
        }
    };
    crate::cocoa::after(EMPTY_PAGE_SECONDS, filled.clone());
    let handler = RcBlock::new(move |_result: *mut AnyObject, _error: *mut NSError| filled());
    // SAFETY: Reads a world provided by WebKit, then passes the function body, no arguments, the
    // main frame (nil), the world and a correctly typed handler.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(crate::scripts::WAIT_UNTIL_PAGE_FILLED),
            None,
            None,
            &WKContentWorld::defaultClientWorld(web_view.mtm()),
            Some(&handler),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(events: &[Event]) -> Page {
        events
            .iter()
            .fold(Page::default(), |page, event| page.after(*event, false))
    }

    #[test]
    fn the_first_load_has_the_backdrop_until_the_page_draws() {
        use Event::{Committed, Drew, LoadStarted};
        assert_eq!(run(&[]).backdrop, Backdrop::Off);
        assert_eq!(run(&[LoadStarted]).backdrop, Backdrop::UntilDrawn);
        assert_eq!(
            run(&[LoadStarted, Committed]).backdrop,
            Backdrop::UntilDrawn
        );
        assert_eq!(run(&[LoadStarted, Committed, Drew]).backdrop, Backdrop::Off);
    }

    #[test]
    fn a_page_on_screen_stays_while_the_next_one_loads() {
        use Event::{Committed, Drew, Finished, LoadStarted};
        let shown = [LoadStarted, Committed, Drew, Finished, LoadStarted];
        assert_eq!(run(&shown).backdrop, Backdrop::Off);
        assert_eq!(
            run(&[&shown[..], &[Committed]].concat()).backdrop,
            Backdrop::Off
        );
    }

    #[test]
    fn the_background_returns_when_a_load_ends_without_drawing() {
        use Event::{Committed, Emptied, Finished, LoadStarted, Stopped};
        for events in [
            &[LoadStarted, Stopped][..],
            &[LoadStarted, Committed, Stopped],
            &[LoadStarted, Finished],
            &[Emptied, Stopped],
        ] {
            assert_eq!(run(events).backdrop, Backdrop::Off, "{events:?}");
        }
        assert_eq!(
            run(&[LoadStarted, Stopped, LoadStarted]).backdrop,
            Backdrop::UntilDrawn,
            "the error page or the next address"
        );
    }

    #[test]
    fn an_emptied_web_view_has_the_backdrop_again() {
        use Event::{Drew, Emptied, LoadStarted};
        let page = run(&[LoadStarted, Drew, Emptied]);
        assert_eq!(page.backdrop, Backdrop::UntilDrawn);
        assert_eq!(page.after(Drew, false).backdrop, Backdrop::Off);
    }

    #[test]
    fn a_new_web_view_is_ready_before_its_first_load() {
        use Event::{Created, LoadStarted, Loading, Stopped};
        let page = run(&[Created]);
        assert_eq!(page.backdrop, Backdrop::Ready);
        assert_eq!(page.after(Loading, true).backdrop, Backdrop::UntilDrawn);
        assert_eq!(page.after(LoadStarted, true).backdrop, Backdrop::UntilDrawn);
        assert_eq!(page.after(Stopped, true).backdrop, Backdrop::Ready);
        assert_eq!(
            page.after(Stopped, false).backdrop,
            Backdrop::Off,
            "another page may have written into it"
        );
    }

    #[test]
    fn the_blank_page_under_the_new_tab_page_does_not_count_as_a_page() {
        use Event::{Committed, Drew, Finished, LoadStarted};
        let page = [Committed, Drew, Finished]
            .iter()
            .fold(run(&[LoadStarted, Drew, LoadStarted]), |page, event| {
                page.after(*event, true)
            });
        assert_eq!(page.backdrop, Backdrop::Ready);
        assert_eq!(page.after(LoadStarted, true).backdrop, Backdrop::UntilDrawn);
    }

    #[test]
    fn an_empty_page_has_the_backdrop_until_it_is_filled() {
        use Event::{Finished, LoadStarted, Stopped};
        let page = run(&[LoadStarted, Finished]);
        let empty = page.found_empty(page.load);
        assert_eq!(empty.backdrop, Backdrop::UntilFilled);
        assert_eq!(empty.after(Stopped, false).backdrop, Backdrop::UntilFilled);
        assert_eq!(empty.filled(page.load).backdrop, Backdrop::Off);
        assert_eq!(empty.filled(page.load).shown, Shown::Page);
    }

    #[test]
    fn answers_about_an_earlier_page_are_ignored() {
        use Event::{Drew, Finished, LoadStarted};
        let first = run(&[LoadStarted, Finished]);
        let second = first.after(LoadStarted, false);
        assert_eq!(second.found_empty(first.load), second);
        let next = first.found_empty(first.load).after(LoadStarted, false);
        assert_eq!(next.backdrop, Backdrop::UntilDrawn);
        assert_eq!(next.filled(first.load), next);
        assert_eq!(next.after(Drew, false).backdrop, Backdrop::Off);
    }
}
