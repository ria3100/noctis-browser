// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Trailing buttons of a sidebar tab row (close or unpin, and audio), with a rounded background
//! under the pointer.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSButton, NSColor, NSControl, NSEvent, NSImageScaling, NSResponder,
    NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSObject, NSRect, NSString};

use crate::cocoa::TargetAction;

/// Side of the square button and its hover background.
pub(crate) const ROW_CLOSE_BUTTON_SIZE: f64 = 22.0;
const CORNER_RADIUS: f64 = 6.0;
/// Background alpha under the pointer and while pressed, applied to the label color.
const HOVER_ALPHA: f64 = 0.1;
const PRESSED_ALPHA: f64 = 0.18;

define_class!(
    /// The ivar tracks whether the pointer is over the button.
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisRowCloseButton"]
    #[ivars = Cell<bool>]
    pub(crate) struct RowCloseButton;

    impl RowCloseButton {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: The owner is self, which outlives the tracking area and removes it; no userInfo is passed.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            // SAFETY: Calls NSView's implementation of the same method.
            let () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.set_hovered(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.set_hovered(false);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, rect: NSRect) {
            if self.ivars().get() || self.isHighlighted() {
                let alpha = if self.isHighlighted() {
                    PRESSED_ALPHA
                } else {
                    HOVER_ALPHA
                };
                NSColor::labelColor().colorWithAlphaComponent(alpha).setFill();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    self.bounds(),
                    CORNER_RADIUS,
                    CORNER_RADIUS,
                )
                .fill();
            }
            // SAFETY: Calls NSButton's implementation of the same method, which draws the icon.
            let () = unsafe { msg_send![super(self), drawRect: rect] };
        }
    }
);

impl RowCloseButton {
    pub(crate) fn new(
        mtm: MainThreadMarker,
        label: &str,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        // SAFETY: Calls NSButton's designated initializer inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setBordered(false);
        this.setImageScaling(NSImageScaling::ScaleNone);
        this.setToolTip(Some(&NSString::from_str(label)));
        this.set_target_action(target, action);
        this.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this
    }

    /// Matches the hover state to the pointer. Rows that move under the pointer (after a tab
    /// above closes) or buttons hidden under it get no enter or exit events.
    pub(crate) fn sync_hover(&self) {
        let inside = !self.isHiddenOrHasHiddenAncestor()
            && self.window().is_some_and(|window| {
                let point =
                    self.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
                let bounds = self.bounds();
                point.x >= 0.0
                    && point.y >= 0.0
                    && point.x < bounds.size.width
                    && point.y < bounds.size.height
            });
        if self.ivars().get() != inside {
            self.set_hovered(inside);
        }
    }

    fn set_hovered(&self, hovered: bool) {
        self.ivars().set(hovered);
        let tint = if hovered {
            NSColor::labelColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.setContentTintColor(Some(&tint));
        NSView::setNeedsDisplay(self, true);
    }
}
