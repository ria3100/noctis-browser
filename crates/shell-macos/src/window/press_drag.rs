// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Follows a press from mouse-down to release and tells a click from a drag, for views that both
//! act on a click and reorder by dragging. Esc while dragging cancels.

use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventTrackingRunLoopMode, NSEventType, NSWindow};
use objc2_foundation::{NSDate, NSPoint};

use super::tab_drag::TAB_DRAG_THRESHOLD;

const ESCAPE_KEY_CODE: u16 = 53;
/// Seconds between the updates that keep a list scrolling while the mouse rests at its edge.
const STILL_UPDATE_PERIOD: f64 = 0.05;

/// How a press ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    /// Released before moving far enough to drag, where in the window.
    Click(NSPoint),
    Dragged,
    Cancelled,
}

/// Which way the press must move to become a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    fn distance(self, from: NSPoint, to: NSPoint) -> f64 {
        match self {
            Self::Horizontal => (to.x - from.x).abs(),
            Self::Vertical => (to.y - from.y).abs(),
        }
    }
}

/// What a drag does as it goes.
pub(crate) trait Drag {
    /// The press that began at `start` (in the window) moved far enough; `false` leaves it a
    /// press that is not dragged.
    fn begin(&mut self, start: NSPoint) -> bool;
    /// With each move, and repeatedly with the last move while the mouse rests; `false` cancels
    /// (for example when what is dragged changed meanwhile).
    fn update(&mut self, event: &NSEvent) -> bool;
    /// Released while dragging.
    fn finish(&mut self, event: &NSEvent);
    /// Puts back what the drag changed on screen.
    fn cancel(&mut self);
}

/// Stops the periodic events when the drag ends, however it ends.
struct StillUpdates;

impl StillUpdates {
    fn start() -> Self {
        NSEvent::startPeriodicEventsAfterDelay_withPeriod(STILL_UPDATE_PERIOD, STILL_UPDATE_PERIOD);
        Self
    }
}

impl Drop for StillUpdates {
    fn drop(&mut self) {
        NSEvent::stopPeriodicEvents();
    }
}

/// Follows the press that `down` began in `window` until it is released.
pub(crate) fn follow(window: &NSWindow, down: &NSEvent, axis: Axis, drag: &mut dyn Drag) -> Press {
    let start = down.locationInWindow();
    let mask = NSEventMask::LeftMouseDragged
        | NSEventMask::LeftMouseUp
        | NSEventMask::KeyDown
        | NSEventMask::Periodic;
    let mut last: Option<Retained<NSEvent>> = None;
    let mut still: Option<StillUpdates> = None;
    loop {
        // SAFETY: Reads a constant defined by AppKit.
        let mode = unsafe { NSEventTrackingRunLoopMode };
        let Some(event) = window.nextEventMatchingMask_untilDate_inMode_dequeue(
            mask,
            Some(&NSDate::distantFuture()),
            mode,
            true,
        ) else {
            continue;
        };
        let dragging = still.is_some();
        match event.r#type() {
            NSEventType::LeftMouseDragged => {
                if !dragging
                    && axis.distance(start, event.locationInWindow()) >= TAB_DRAG_THRESHOLD
                    && drag.begin(start)
                {
                    still = Some(StillUpdates::start());
                }
                if still.is_some() && !drag.update(&event) {
                    return cancel(window, drag, still);
                }
                last = Some(event);
            }
            NSEventType::Periodic => {
                if let (true, Some(last)) = (dragging, &last)
                    && !drag.update(last)
                {
                    return cancel(window, drag, still);
                }
            }
            NSEventType::LeftMouseUp => {
                if !dragging {
                    return Press::Click(event.locationInWindow());
                }
                if drag.update(&event) {
                    drag.finish(&event);
                    return Press::Dragged;
                }
                drag.cancel();
                return Press::Cancelled;
            }
            NSEventType::KeyDown if dragging && event.keyCode() == ESCAPE_KEY_CODE => {
                return cancel(window, drag, still);
            }
            _ => {}
        }
    }
}

/// Cancels the drag and takes the rest of the press, so its release does not act as a click.
fn cancel(window: &NSWindow, drag: &mut dyn Drag, still: Option<StillUpdates>) -> Press {
    drag.cancel();
    drop(still);
    let mask = NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp | NSEventMask::KeyDown;
    while let Some(event) = window.nextEventMatchingMask(mask) {
        if event.r#type() == NSEventType::LeftMouseUp {
            break;
        }
    }
    Press::Cancelled
}
