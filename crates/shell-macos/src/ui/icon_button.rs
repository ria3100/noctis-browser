// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A borderless icon button with a rounded background: the hover fill under the pointer, the
//! selected fill while pressed, while its menu is open and while it is on. Its icon is secondary
//! at rest and takes the text color under the pointer and while on. The focus ring follows the
//! background.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSButton, NSControl, NSEvent, NSImageScaling, NSMenu, NSResponder,
    NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use super::tokens::{color, fill, radius};
use crate::cocoa::TargetAction;

/// Side of the background of small buttons, such as those in rows.
pub(crate) const SIZE: f64 = 22.0;

/// Handles a press before the button does; returns whether it did.
pub(crate) type PressHandler = fn(&IconButton, &NSEvent) -> bool;

pub(crate) struct State {
    hovered: Cell<bool>,
    on: Cell<bool>,
    menu_open: Cell<bool>,
    /// Whether the icon turns from secondary to the text color under the pointer and while on.
    tints: Cell<bool>,
    /// The background's largest side; it is centered and narrowed to a smaller button.
    side: Cell<f64>,
    /// Centers the background on the icon rather than the bounds (AppKit draws some icons
    /// slightly off center).
    centers_on_image: Cell<bool>,
    press: Cell<Option<PressHandler>>,
}

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisIconButton"]
    #[ivars = State]
    pub(crate) struct IconButton;

    impl IconButton {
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

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: Calls NSResponder's implementation of the same method.
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            super::reveal::focus_changed(self, became);
            became
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: Calls NSResponder's implementation of the same method.
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            super::reveal::focus_changed(self, !resigned);
            resigned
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
            let handled = self
                .ivars()
                .press
                .get()
                .is_some_and(|press| press(self, event));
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
            let look = Look {
                hovered: ivars.hovered.get(),
                pressed: self.isHighlighted() || ivars.menu_open.get(),
                on: ivars.on.get(),
            };
            if self.isEnabled()
                && let Some(alphas) = look.fill()
            {
                fill::color(alphas).setFill();
                self.background_path().fill();
            }
            // SAFETY: Calls NSButton's implementation of the same method, which draws the icon.
            let () = unsafe { msg_send![super(self), drawRect: rect] };
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            self.background_path().fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.background_rect()
        }
    }
);

/// What the background shows.
#[derive(Clone, Copy)]
struct Look {
    hovered: bool,
    pressed: bool,
    on: bool,
}

impl Look {
    /// The fill as (light, dark) alphas, if any.
    fn fill(self) -> Option<(f64, f64)> {
        let add = |a: (f64, f64), b: (f64, f64)| (a.0 + b.0, a.1 + b.1);
        match (self.on, self.pressed, self.hovered) {
            (true, true, _) | (true, false, true) => Some(add(fill::SELECTED, fill::HOVER)),
            (true, false, false) | (false, true, _) => Some(fill::SELECTED),
            (false, false, true) => Some(fill::HOVER),
            (false, false, false) => None,
        }
    }
}

/// The background in a button of `bounds`: at most `largest` square, centered on `middle`.
fn background_rect(bounds: NSSize, largest: f64, middle: f64) -> NSRect {
    let width = largest.min(bounds.width);
    let height = largest.min(bounds.height);
    let y = (middle - height / 2.0).clamp(0.0, bounds.height - height);
    NSRect::new(
        NSPoint::new((bounds.width - width) / 2.0, y),
        NSSize::new(width, height),
    )
}

impl IconButton {
    fn make(mtm: MainThreadMarker, target: &AnyObject, action: Sel) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State {
            hovered: Cell::new(false),
            on: Cell::new(false),
            menu_open: Cell::new(false),
            tints: Cell::new(false),
            side: Cell::new(SIZE),
            centers_on_image: Cell::new(false),
            press: Cell::new(None),
        });
        // SAFETY: Calls NSButton's designated initializer inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        // Keeps the visible rect, and with it the tracked area, inside the bounds.
        this.setClipsToBounds(true);
        this.setBordered(false);
        this.set_target_action(target, action);
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this
    }

    /// For a symbol set by the caller; `label` is its tooltip.
    pub(crate) fn new(
        mtm: MainThreadMarker,
        label: &str,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::make(mtm, target, action);
        this.setImageScaling(NSImageScaling::ScaleNone);
        this.setToolTip(Some(&NSString::from_str(label)));
        this.ivars().tints.set(true);
        this.refresh_tint();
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

    /// Sets the background's largest side, and whether it centers on the icon.
    pub(crate) fn set_background(&self, side: f64, centers_on_image: bool) {
        self.ivars().side.set(side);
        self.ivars().centers_on_image.set(centers_on_image);
        NSView::setNeedsDisplay(self, true);
    }

    /// Shows the button as turned on (a panel it opens is shown, an option is on).
    pub(crate) fn set_on(&self, on: bool) {
        if self.ivars().on.replace(on) != on {
            self.refresh_tint();
            NSView::setNeedsDisplay(self, true);
        }
    }

    /// Shows the button as if the pointer were over it, for the design gallery.
    pub(crate) fn show_hover(&self) {
        self.set_hovered(true);
    }

    pub(crate) fn set_press_handler(&self, press: Option<PressHandler>) {
        self.ivars().press.set(press);
    }

    /// Matches the hover state to the pointer. Buttons that move under the pointer or are hidden
    /// under it get no enter or exit events.
    pub(crate) fn sync_hover(&self) {
        let inside = super::hover::pointer_over(self);
        if self.ivars().hovered.get() != inside {
            self.set_hovered(inside);
        }
    }

    fn set_hovered(&self, hovered: bool) {
        self.ivars().hovered.set(hovered);
        self.refresh_tint();
        NSView::setNeedsDisplay(self, true);
    }

    fn refresh_tint(&self) {
        let ivars = self.ivars();
        if ivars.tints.get() {
            let tint = if ivars.hovered.get() || ivars.on.get() {
                color::text()
            } else {
                color::secondary_text()
            };
            self.setContentTintColor(Some(&tint));
        }
    }

    fn background_rect(&self) -> NSRect {
        let bounds = self.bounds();
        let center_y = if self.ivars().centers_on_image.get() {
            self.cell().map_or(bounds.size.height / 2.0, |cell| {
                let image = cell.imageRectForBounds(bounds);
                image.origin.y + image.size.height / 2.0
            })
        } else {
            bounds.size.height / 2.0
        };
        background_rect(bounds.size, self.ivars().side.get(), center_y)
    }

    fn background_path(&self) -> Retained<NSBezierPath> {
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            self.background_rect(),
            radius::BUTTON,
            radius::BUTTON,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_is_centered_and_fits_the_button() {
        let full = background_rect(NSSize::new(47.0, 30.0), SIZE, 15.0);
        assert_eq!(full.size, NSSize::new(SIZE, SIZE));
        assert_eq!(full.origin, NSPoint::new(12.5, 4.0));
        let narrow = background_rect(NSSize::new(17.0, 30.0), SIZE, 15.0);
        assert_eq!(narrow.size, NSSize::new(17.0, SIZE));
        assert_eq!(narrow.origin.x, 0.0);
        let row = background_rect(NSSize::new(SIZE, SIZE), SIZE, SIZE / 2.0);
        assert_eq!(row.origin, NSPoint::ZERO);
        // Centered on an icon drawn low, but kept inside the bounds.
        let low = background_rect(NSSize::new(29.0, 33.0), 29.0, 14.0);
        assert_eq!(low.origin.y, 0.0);
    }

    #[test]
    fn on_and_pressed_buttons_are_filled_more_than_hovered_ones() {
        let look = |on, pressed, hovered| {
            Look {
                hovered,
                pressed,
                on,
            }
            .fill()
        };
        assert_eq!(look(false, false, false), None);
        assert_eq!(look(false, false, true), Some(fill::HOVER));
        assert_eq!(look(false, true, true), Some(fill::SELECTED));
        assert_eq!(look(true, false, false), Some(fill::SELECTED));
        let (light, _) = look(true, false, true).unwrap();
        assert!((light - 0.15).abs() < 1e-9);
    }
}
