// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Whether the pointer is over a view, for views whose look follows the pointer.

use objc2::{AllocAnyThread, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRect};

/// Whether the pointer is over the visible part of `view` and no other window covers it there.
pub(crate) fn pointer_over(view: &NSView) -> bool {
    let Some(window) = view.window() else {
        return false;
    };
    if view.isHiddenOrHasHiddenAncestor() {
        return false;
    }
    let screen = pointer_on_screen();
    if !window_is_on_top_at(&window, screen) {
        return false;
    }
    let point = view.convertPoint_fromView(window.convertPointFromScreen(screen), None);
    // A view that doesn't clip reports a visible rect reaching out to its clipping ancestor's.
    shows_point(view.bounds(), view.visibleRect(), point)
}

fn pointer_on_screen() -> NSPoint {
    NSEvent::mouseLocation()
}

fn window_is_on_top_at(window: &NSWindow, screen: NSPoint) -> bool {
    NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(screen, 0, window.mtm())
        == window.windowNumber()
}

/// Whether `point` is inside `bounds` and inside `visible` (the part not scrolled or clipped
/// away), all in the view's coordinates.
fn shows_point(bounds: NSRect, visible: NSRect, point: NSPoint) -> bool {
    let inside = |rect: NSRect| {
        point.x >= rect.origin.x
            && point.y >= rect.origin.y
            && point.x < rect.origin.x + rect.size.width
            && point.y < rect.origin.y + rect.size.height
    };
    inside(bounds) && inside(visible)
}

/// Sends `view` mouse-entered and mouse-exited events for its visible part. The view is made to
/// clip to its bounds, since otherwise its visible rect, and with it the tracked area, reaches out
/// to its clipping ancestor's.
pub(crate) fn track_hover(view: &NSView) {
    view.setClipsToBounds(true);
    // SAFETY: The view owns the tracking area, so it never outlives its owner; no userInfo.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            NSRect::ZERO,
            NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect,
            Some(view),
            None,
        )
    };
    view.addTrackingArea(&area);
}

#[cfg(test)]
mod tests {
    use objc2_foundation::NSSize;

    use super::{NSPoint, NSRect, shows_point};

    #[test]
    fn only_the_row_under_the_pointer_counts() {
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let bounds = rect(0.0, 0.0, 224.0, 24.0);
        // What AppKit reports for a row that does not clip, in a 240 × 690 list.
        let visible = rect(-8.0, -294.0, 240.0, 690.0);
        assert!(shows_point(bounds, visible, NSPoint::new(10.0, 12.0)));
        // The next row down and the next row up.
        assert!(!shows_point(bounds, visible, NSPoint::new(10.0, -16.0)));
        assert!(!shows_point(bounds, visible, NSPoint::new(10.0, 40.0)));
        // The list's padding beside the row.
        assert!(!shows_point(bounds, visible, NSPoint::new(-4.0, 12.0)));
        // Half scrolled out of view: only the shown half counts.
        let half = rect(0.0, 12.0, 224.0, 400.0);
        assert!(!shows_point(bounds, half, NSPoint::new(10.0, 6.0)));
        assert!(shows_point(bounds, half, NSPoint::new(10.0, 18.0)));
        assert!(!shows_point(
            bounds,
            rect(0.0, 0.0, 0.0, 0.0),
            NSPoint::new(1.0, 1.0)
        ));
    }
}
