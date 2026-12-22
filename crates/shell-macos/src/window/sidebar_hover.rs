// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The background of the sidebar's clickable rows under the pointer: tab rows, space headers
//! that switch spaces, folder and site group headers, and the New Tab rows. Small buttons use
//! `HoverButton` instead.
//!
//! Rows are checked against the pointer whenever one reports it entered or left, the list is
//! rearranged or scrolled, a menu closes or the window's key state changes, so a background never
//! stays on a row that moved away from the pointer or under another window.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSColor, NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSViewBoundsDidChangeNotification, NSWindow,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSPoint, NSRect};

use super::WindowController;

/// Fill alpha a row gains under the pointer, in light and dark mode.
pub(crate) const HOVER_FILL_ALPHA: (f64, f64) = (0.05, 0.09);

/// A row's fill: `base` (light and dark alpha) for a selected or current row, plus the hover fill
/// under the pointer.
pub(crate) fn row_fill(base: Option<(f64, f64)>, hovered: bool) -> Retained<NSColor> {
    fill_alphas(base, hovered).map_or_else(NSColor::clearColor, |(light, dark)| {
        crate::ui::label_fill_color(light, dark)
    })
}

fn fill_alphas(base: Option<(f64, f64)>, hovered: bool) -> Option<(f64, f64)> {
    let hover = hovered.then_some(HOVER_FILL_ALPHA);
    match (base, hover) {
        (Some(base), Some(hover)) => Some((base.0 + hover.0, base.1 + hover.1)),
        (Some(alphas), None) | (None, Some(alphas)) => Some(alphas),
        (None, None) => None,
    }
}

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

impl WindowController {
    /// Refreshes the backgrounds whenever `clip` scrolls; the returned observer must be kept.
    pub(crate) fn observe_tab_list_scroll(
        &self,
        clip: &NSView,
    ) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
        clip.setPostsBoundsChangedNotifications(true);
        let this = Weak::from(self);
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            if let Some(this) = this.load() {
                this.refresh_sidebar_hover();
            }
        });
        // SAFETY: The clip view posts this on the main thread, and without a queue the block runs
        // there synchronously; it holds the controller weakly, and the window keeps the observer.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSViewBoundsDidChangeNotification),
                Some(clip),
                None,
                &block,
            )
        }
    }

    /// Matches every row's and button's background in the sidebar to the pointer.
    pub(crate) fn refresh_sidebar_hover(&self) {
        let ivars = self.ivars();
        self.hover_tab_row_under_pointer();
        for header in ivars.space_headers.borrow().iter() {
            header.refresh_hover();
        }
        for header in ivars.folder_headers.borrow().iter() {
            header
                .view
                .setFillColor(&row_fill(None, pointer_over(&header.view)));
        }
        for view in self.stack_header_views() {
            view.setFillColor(&row_fill(None, pointer_over(&view)));
        }
        for row in ivars.new_tab_rows.borrow().iter() {
            row.refresh_hover();
        }
        if let Some(row) = ivars.private_new_tab_row.get() {
            row.refresh_hover();
        }
        for row in ivars.tab_rows.borrow().iter() {
            row.close.sync_hover();
            row.audio.sync_hover();
            row.compact_close_button.sync_hover();
        }
        self.sync_space_strip_hover();
    }
}

#[cfg(test)]
mod tests {
    use objc2_foundation::NSSize;

    use super::{NSPoint, NSRect, fill_alphas, shows_point};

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

    #[test]
    fn hovering_adds_to_a_selected_rows_fill() {
        assert_eq!(fill_alphas(None, false), None);
        assert_eq!(fill_alphas(None, true), Some((0.05, 0.09)));
        assert_eq!(fill_alphas(Some((0.1, 0.18)), false), Some((0.1, 0.18)));
        let (light, dark) = fill_alphas(Some((0.1, 0.18)), true).unwrap();
        assert!((light - 0.15).abs() < 1e-9 && (dark - 0.27).abs() < 1e-9);
    }
}
