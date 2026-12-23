// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A borderless button with a rounded background under the pointer, while pressed and while its
//! context menu is open. Used by tab rows (close or unpin, and audio) and by the row of space dots
//! (the dots and New Space), whose dots can also be dragged. The background is centered and narrowed to the button when the button
//! is smaller.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSButton, NSColor, NSControl, NSEvent, NSEventModifierFlags, NSImageScaling,
    NSMenu, NSResponder, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use crate::cocoa::TargetAction;

/// Side of the background, and of the tab rows' buttons.
pub(crate) const HOVER_BUTTON_SIZE: f64 = 22.0;
const CORNER_RADIUS: f64 = 6.0;
/// Space between the button and a menu it opens below itself.
const MENU_GAP: f64 = 4.0;
/// Background alpha under the pointer and while pressed, applied to the label color.
const HOVER_ALPHA: f64 = 0.1;
const PRESSED_ALPHA: f64 = 0.18;

#[derive(Default)]
pub(crate) struct State {
    hovered: Cell<bool>,
    menu_open: Cell<bool>,
    /// Whether the symbol turns from secondary to label color under the pointer.
    tints: Cell<bool>,
    /// A space's dot, whose presses may drag it (see `WindowController::press_space_dot`).
    reorders_spaces: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisHoverButton"]
    #[ivars = State]
    pub(crate) struct HoverButton;

    impl HoverButton {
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

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let handled = self.ivars().reorders_spaces.get()
                && !event.modifierFlags().contains(NSEventModifierFlags::Control)
                && super::controller_for_view(self)
                    .is_some_and(|app| app.press_space_dot(self, event));
            if !handled {
                // SAFETY: Calls NSButton's implementation with the received event unchanged.
                let () = unsafe { msg_send![super(self), mouseDown: event] };
            }
        }

        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, _menu: &NSMenu, _event: &NSEvent) {
            self.ivars().menu_open.set(true);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(didCloseMenu:withEvent:))]
        fn did_close_menu(&self, _menu: &NSMenu, _event: Option<&NSEvent>) {
            self.ivars().menu_open.set(false);
            self.sync_hover();
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, rect: NSRect) {
            let ivars = self.ivars();
            let pressed = self.isHighlighted();
            if ivars.hovered.get() || ivars.menu_open.get() || pressed {
                let alpha = if pressed { PRESSED_ALPHA } else { HOVER_ALPHA };
                NSColor::labelColor().colorWithAlphaComponent(alpha).setFill();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    background_rect(self.bounds().size),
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

/// The background in a button of `size`: centered, at most `HOVER_BUTTON_SIZE` square.
fn background_rect(size: NSSize) -> NSRect {
    let width = HOVER_BUTTON_SIZE.min(size.width);
    let height = HOVER_BUTTON_SIZE.min(size.height);
    NSRect::new(
        NSPoint::new((size.width - width) / 2.0, (size.height - height) / 2.0),
        NSSize::new(width, height),
    )
}

impl HoverButton {
    fn make(mtm: MainThreadMarker, target: &AnyObject, action: Sel) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State::default());
        // SAFETY: Calls NSButton's designated initializer inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // Keeps the visible rect, and with it the tracked area, inside the bounds.
        this.setClipsToBounds(true);
        this.setBordered(false);
        this.set_target_action(target, action);
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this
    }

    /// For a symbol set by the caller, secondary until the pointer is over it.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        label: &str,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::make(mtm, target, action);
        this.setImageScaling(NSImageScaling::ScaleNone);
        this.setToolTip(Some(&NSString::from_str(label)));
        this.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        this.ivars().tints.set(true);
        this
    }

    /// Without an image or title; the caller adds what it shows.
    pub(crate) fn new_empty(
        mtm: MainThreadMarker,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::make(mtm, target, action);
        this.setTitle(&NSString::new());
        this
    }

    pub(crate) fn set_reorders_spaces(&self, reorders: bool) {
        self.ivars().reorders_spaces.set(reorders);
    }

    /// Opens `menu` just below the button, keeping the background while it is open.
    pub(crate) fn pop_up_below(&self, menu: &NSMenu) {
        self.ivars().menu_open.set(true);
        NSView::setNeedsDisplay(self, true);
        let height = self.bounds().size.height;
        let below = if self.isFlipped() {
            NSPoint::new(0.0, height + MENU_GAP)
        } else {
            NSPoint::new(0.0, -MENU_GAP)
        };
        menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(self));
        self.ivars().menu_open.set(false);
        self.sync_hover();
        NSView::setNeedsDisplay(self, true);
    }

    /// Matches the hover state to the pointer. Buttons that move under the pointer (a tab above
    /// closes, the row of dots scrolls or is rearranged) or are hidden under it get no enter or
    /// exit events.
    pub(crate) fn sync_hover(&self) {
        let inside = super::sidebar_hover::pointer_over(self);
        if self.ivars().hovered.get() != inside {
            self.set_hovered(inside);
        }
    }

    fn set_hovered(&self, hovered: bool) {
        self.ivars().hovered.set(hovered);
        if self.ivars().tints.get() {
            let tint = if hovered {
                NSColor::labelColor()
            } else {
                NSColor::secondaryLabelColor()
            };
            self.setContentTintColor(Some(&tint));
        }
        NSView::setNeedsDisplay(self, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_is_centered_and_fits_the_button() {
        let full = background_rect(NSSize::new(47.0, 30.0));
        assert_eq!(full.size, NSSize::new(HOVER_BUTTON_SIZE, HOVER_BUTTON_SIZE));
        assert_eq!(full.origin, NSPoint::new(12.5, 4.0));
        let narrow = background_rect(NSSize::new(17.0, 30.0));
        assert_eq!(narrow.size, NSSize::new(17.0, HOVER_BUTTON_SIZE));
        assert_eq!(narrow.origin.x, 0.0);
        let row = background_rect(NSSize::new(HOVER_BUTTON_SIZE, HOVER_BUTTON_SIZE));
        assert_eq!(row.origin, NSPoint::ZERO);
    }
}
