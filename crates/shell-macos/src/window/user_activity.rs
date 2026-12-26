// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! When the user last clicked in or typed into each web view. Pop-up blocking treats windows a
//! page opens shortly after that as the user's own, such as sign-in windows opened once a request
//! finishes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSResponder, NSView};
use objc2_web_kit::WKWebView;

/// How long after a click or key press a page may still open a window.
const GRACE: Duration = Duration::from_secs(5);

thread_local! {
    /// By web view address.
    static LAST: RefCell<HashMap<usize, Instant>> = RefCell::new(HashMap::new());
    static MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

pub(crate) fn install() {
    let handler = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event.
        let event = unsafe { event.as_ref() };
        record(event);
        std::ptr::from_ref(event).cast_mut()
    });
    // SAFETY: The handler returns the event unchanged, as the API requires.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::LeftMouseDown
                | NSEventMask::RightMouseDown
                | NSEventMask::OtherMouseDown
                | NSEventMask::KeyDown,
            &handler,
        )
    };
    MONITOR.with_borrow_mut(|m| *m = monitor);
}

fn key(web_view: &WKWebView) -> usize {
    std::ptr::from_ref(web_view) as usize
}

fn record(event: &NSEvent) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(window) = event.window(mtm) else {
        return;
    };
    let target: Option<Retained<NSView>> = if event.r#type() == NSEventType::KeyDown {
        window
            .firstResponder()
            .and_then(|r: Retained<NSResponder>| r.downcast::<NSView>().ok())
    } else {
        window.contentView().and_then(|content| {
            let point = content.convertPoint_fromView(event.locationInWindow(), None);
            content.hitTest(point)
        })
    };
    if event.r#type() != NSEventType::KeyDown
        && let Some(target) = &target
        && let Some(controller) = super::controller_for_window(&window)
    {
        controller.press_new_tab_page(target);
    }
    // SAFETY: Reads the superview on the main thread, where the view hierarchy is not changing.
    let web_view = std::iter::successors(target, |view| unsafe { view.superview() })
        .find_map(|view| view.downcast::<WKWebView>().ok());
    if let Some(web_view) = web_view {
        let now = Instant::now();
        LAST.with_borrow_mut(|last| {
            last.retain(|_, time| now.duration_since(*time) < GRACE);
            last.insert(key(&web_view), now);
        });
    }
}

/// Whether the user clicked in or typed into `web_view` within the last few seconds.
pub(crate) fn recently_used(web_view: &WKWebView) -> bool {
    LAST.with_borrow(|last| {
        last.get(&key(web_view))
            .is_some_and(|time| time.elapsed() < GRACE)
    })
}
