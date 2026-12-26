// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! In the dark appearance, shows the new tab page's backdrop instead of a white web view while
//! there is no page to show.
//!
//! WebKit keeps the previous page on screen until the next one draws, so nothing is done while
//! a page is shown. The web view stops drawing its white background, over the backdrop, while a
//! load runs before the first page has drawn, and while a page that finished or stopped loading is
//! still empty. It draws the background again as soon as the page draws, because a page without a
//! background of its own relies on it.
//!
//! An empty page is watched by a script, which knows at once about most of what can be added to
//! it, and by looking at its pixels from time to time, which misses nothing. Neither runs while
//! the page is hidden. When looking fails, the page counts as drawn.
//!
//! A new web view stops drawing its background before its first load: the empty document it
//! starts with is drawn at once, and stays until the page draws.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadOnly, msg_send};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAutoresizingMaskOptions, NSBitmapImageRep, NSImage, NSView,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::{WKContentWorld, WKSnapshotConfiguration, WKWebView};

use crate::cocoa::WebViewExt;
use crate::ui::tokens::radius;
use crate::ui::window_glass::{self, PAGE_PANEL};

/// Width in points of the picture looked at for something drawn; small, but enough for a letter.
const LOOK_WIDTH: f64 = 600.0;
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
    /// The load failed or was stopped.
    Stopped,
    /// The web view is no longer busy, or a load never began.
    Idle,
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
    /// Whether a page was committed that has not drawn since.
    undrawn: bool,
    /// Counts loads, so answers about an earlier page are ignored.
    load: u64,
}

impl Page {
    /// `own`: whether the web view is empty and no other page can write into it, so that only the
    /// new tab page is seen there.
    fn after(mut self, event: Event, own: bool) -> Self {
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
                self.undrawn = !own;
                if own {
                    self.shown = Shown::Nothing;
                }
            }
            Event::Drew => {
                self.undrawn = false;
                // WebKit also reports this for an empty page that ended.
                if self.backdrop != Backdrop::UntilFilled {
                    self.end(own);
                }
            }
            // An undrawn page is empty, and takes the place of the page before it now.
            Event::Stopped if self.undrawn && !own => {
                self.undrawn = false;
                self.shown = Shown::Nothing;
                self.backdrop = Backdrop::UntilFilled;
            }
            Event::Finished | Event::Stopped | Event::Idle => match self.backdrop {
                Backdrop::Ready | Backdrop::UntilDrawn if !own => {
                    self.backdrop = Backdrop::UntilFilled;
                }
                Backdrop::Ready | Backdrop::UntilDrawn => self.backdrop = Backdrop::Ready,
                Backdrop::Off if matches!(event, Event::Finished) => self.end(own),
                Backdrop::Off | Backdrop::UntilFilled => {}
            },
        }
        self
    }

    fn end(&mut self, own: bool) {
        (self.shown, self.backdrop) = if own {
            (Shown::Nothing, Backdrop::Ready)
        } else {
            (Shown::Page, Backdrop::Off)
        };
    }

    /// The page of load `load` ended without anything to show.
    fn found_empty(mut self, load: u64) -> Self {
        if self.load == load && self.shown == Shown::Page {
            self.shown = Shown::Nothing;
            self.backdrop = Backdrop::UntilFilled;
        }
        self
    }

    /// The empty page of load `load` shows something.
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
    view: Option<Retained<NSView>>,
}

thread_local! {
    static STATES: RefCell<Vec<State>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn notify(web_view: &WKWebView, event: Event) {
    let own = is_own(web_view);
    let mut before = Page::default();
    let page = update(web_view, |page| {
        before = page;
        page.after(event, own)
    });
    if page.backdrop == Backdrop::UntilFilled {
        if before.backdrop != Backdrop::UntilFilled {
            wait_until_filled(web_view, page.load);
        }
    } else if matches!(event, Event::Finished) && page.shown == Shown::Page && is_dark(web_view) {
        look_for_empty_page(web_view, page.load);
    }
    if matches!(event, Event::Created | Event::Emptied) {
        stop_waiting_for_load(web_view, page.load);
    }
}

/// Matches every web view to the appearance it has now.
pub(crate) fn appearance_changed() {
    let web_views: Vec<_> =
        STATES.with_borrow(|states| states.iter().filter_map(|s| s.web_view.load()).collect());
    for web_view in web_views {
        let page = update(&web_view, |page| page);
        if page.shown == Shown::Page && is_dark(&web_view) && !web_view.is_loading() {
            look_for_empty_page(&web_view, page.load);
        }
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

fn add_backdrop(web_view: &WKWebView) -> Option<Retained<NSView>> {
    // SAFETY: Only reads the parent view.
    let host = unsafe { web_view.superview() }?;
    let backdrop = window_glass::make_panel(PAGE_PANEL, web_view.mtm());
    crate::ui::round_corners(&backdrop, radius::PANEL);
    let active = web_view
        .window()
        .is_some_and(|w| w.isKeyWindow() || w.isMainWindow());
    window_glass::set_panel_active(&backdrop, PAGE_PANEL, active);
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

/// Stops waiting for a load that did not begin, as for a window a page writes into instead.
fn stop_waiting_for_load(web_view: &WKWebView, load: u64) {
    let web_view = Weak::new(web_view);
    crate::cocoa::after(LOAD_START_SECONDS, move || {
        if let Some(web_view) = web_view.load().filter(|w| !w.is_loading())
            && with_state(&web_view, |state| state.page.load) == load
        {
            notify(&web_view, Event::Idle);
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

/// Waits until the script sees the page filled, looking at the page each time the script asks.
fn wait_until_filled(web_view: &WKWebView, load: u64) {
    let page = Weak::new(web_view);
    let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with an NSNumber (boolean) or nil.
        let filled = unsafe { result.as_ref() }
            .and_then(|r| r.downcast_ref::<NSNumber>())
            .is_none_or(NSNumber::boolValue);
        let Some(web_view) = page.load() else { return };
        // In the light appearance the web view's own background shows, so there is no hurry to
        // notice; `appearance_changed` starts over.
        if filled || !is_dark(&web_view) {
            update(&web_view, |page| page.filled(load));
        } else if is_waiting(&web_view, load) {
            look(&web_view, load);
        }
    });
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

fn is_waiting(web_view: &WKWebView, load: u64) -> bool {
    let page = with_state(web_view, |state| state.page);
    page.load == load && page.backdrop == Backdrop::UntilFilled
}

/// Takes a picture of the page, which has no background now, and waits on if nothing is in it.
fn look(web_view: &WKWebView, load: u64) {
    // SAFETY: Creates a configuration and sets the picture's width in points.
    let configuration = unsafe {
        let configuration = WKSnapshotConfiguration::new(web_view.mtm());
        configuration.setSnapshotWidth(Some(&NSNumber::new_f64(LOOK_WIDTH)));
        configuration
    };
    let page = Weak::new(web_view);
    let handler = RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
        let Some(web_view) = page.load() else { return };
        if !is_waiting(&web_view, load) {
            return;
        }
        // SAFETY: WebKit calls this on the main thread with an image or nil.
        if unsafe { image.as_ref() }.is_some_and(is_clear) {
            wait_until_filled(&web_view, load);
        } else {
            update(&web_view, |page| page.filled(load));
        }
    });
    // SAFETY: Passes the configuration and a correctly typed handler.
    unsafe {
        web_view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &handler);
    }
}

/// Whether every pixel is transparent; false if they cannot be read.
fn is_clear(image: &NSImage) -> bool {
    // SAFETY: Passes no rect, context or hints.
    let Some(image) =
        (unsafe { image.CGImageForProposedRect_context_hints(std::ptr::null_mut(), None, None) })
    else {
        return false;
    };
    let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
    let size = |n: isize| usize::try_from(n).unwrap_or(0);
    let row = size(bitmap.bytesPerRow());
    let used = size(bitmap.pixelsWide()) * size(bitmap.bitsPerPixel()) / 8;
    let height = size(bitmap.pixelsHigh());
    let data = bitmap.bitmapData();
    if data.is_null() || used == 0 || used > row {
        return false;
    }
    (0..height).all(|y| {
        // SAFETY: The bitmap holds `height` rows of `row` bytes, of which the first `used` are
        // pixels; colors are multiplied by their opacity, so a clear pixel is all zeros.
        let pixels = unsafe { std::slice::from_raw_parts(data.add(y * row), used) };
        pixels.iter().all(|byte| *byte == 0)
    })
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
    fn a_first_page_that_ends_without_drawing_keeps_the_backdrop() {
        use Event::{Committed, Drew, Emptied, Finished, Idle, LoadStarted, Stopped};
        for events in [
            &[LoadStarted, Stopped][..],
            &[LoadStarted, Committed, Stopped],
            &[LoadStarted, Finished],
            &[LoadStarted, Committed, Idle, Finished, Drew],
            &[Emptied, Idle],
        ] {
            let page = run(events);
            assert_eq!(page.backdrop, Backdrop::UntilFilled, "{events:?}");
            assert_eq!(page.filled(page.load).backdrop, Backdrop::Off);
        }
        assert_eq!(
            run(&[LoadStarted, Stopped, LoadStarted]).backdrop,
            Backdrop::UntilDrawn,
            "the error page or the next address"
        );
    }

    #[test]
    fn a_page_stopped_after_it_drew_keeps_its_background() {
        use Event::{Committed, Drew, LoadStarted, Stopped};
        let page = run(&[LoadStarted, Committed, Drew, Stopped]);
        assert_eq!(page.backdrop, Backdrop::Off);
        assert_eq!(page.shown, Shown::Page);
    }

    #[test]
    fn a_page_stopped_while_empty_has_the_backdrop_instead_of_the_page_before() {
        use Event::{Committed, Drew, Idle, LoadStarted, Stopped};
        let next = run(&[LoadStarted, Committed, Drew, LoadStarted]);
        assert_eq!(
            next.after(Stopped, false).backdrop,
            Backdrop::Off,
            "the previous page is still there"
        );
        let next = next.after(Committed, false);
        assert_eq!(next.after(Idle, false).backdrop, Backdrop::Off);
        assert_eq!(next.after(Stopped, false).backdrop, Backdrop::UntilFilled);
        let drawn = next.after(Drew, false);
        assert_eq!(drawn.after(Stopped, false).backdrop, Backdrop::Off);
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
        use Event::{Created, Idle, LoadStarted, Loading};
        let page = run(&[Created]);
        assert_eq!(page.backdrop, Backdrop::Ready);
        assert_eq!(page.after(Loading, true).backdrop, Backdrop::UntilDrawn);
        assert_eq!(page.after(LoadStarted, true).backdrop, Backdrop::UntilDrawn);
        assert_eq!(page.after(Idle, true).backdrop, Backdrop::Ready);
        assert_eq!(
            page.after(Idle, false).backdrop,
            Backdrop::UntilFilled,
            "another page may write into it"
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
