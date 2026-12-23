// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Toolbar icon button with a rounded hover background, and the toolbar item that hosts it.
//!
//! On macOS 26 bordered toolbar items get a Liquid Glass platter and borderless ones show no
//! hover, so a custom button provides hover feedback without the platter.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSButton, NSColor, NSControl, NSEvent, NSImage, NSImageScaling, NSResponder,
    NSStackView, NSToolbarItem, NSTrackingArea, NSTrackingAreaOptions,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use crate::cocoa::TargetAction;
use crate::ui::tokens::radius;
use crate::window::controller_for_window;
use crate::window::toolbar::toolbar_symbol;

/// Side of the square button, in points.
pub(crate) const TOOLBAR_BUTTON_SIZE: f64 = 29.0;

/// Leaves vertical room so the hover square, centered on the icon, does not clip
/// (AppKit draws the icon slightly off center).
pub(crate) const TOOLBAR_BUTTON_HEIGHT: f64 = 33.0;

const TOOLBAR_BUTTON_CORNER_RADIUS: f64 = radius::BUTTON;

/// Hover and pressed background alpha, applied to the label color.
const TOOLBAR_BUTTON_HOVER_ALPHA: f64 = 0.1;

const TOOLBAR_BUTTON_PRESSED_ALPHA: f64 = 0.18;

define_class!(
    /// Icon-only button with a rounded hover background. The ivar tracks hover state.
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisToolbarButton"]
    #[ivars = Cell<bool>]
    pub(crate) struct ToolbarButton;

    impl ToolbarButton {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            // Track the whole visible rect so resizing needs no update.
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveInActiveApp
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
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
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
            if self.isEnabled() && (self.ivars().get() || self.isHighlighted()) {
                let alpha = if self.isHighlighted() {
                    TOOLBAR_BUTTON_PRESSED_ALPHA
                } else {
                    TOOLBAR_BUTTON_HOVER_ALPHA
                };
                NSColor::labelColor().colorWithAlphaComponent(alpha).setFill();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    self.hover_rect(),
                    TOOLBAR_BUTTON_CORNER_RADIUS,
                    TOOLBAR_BUTTON_CORNER_RADIUS,
                )
                .fill();
            }
            // SAFETY: Calls NSButton's implementation of the same method, which draws the icon.
            let _: () = unsafe { msg_send![super(self), drawRect: rect] };
        }
    }
);

impl ToolbarButton {
    /// `identifier` is the name used to query enabled state (toolbar's `ITEM_*`).
    pub(crate) fn new(
        mtm: MainThreadMarker,
        identifier: &str,
        image: Option<&NSImage>,
        label: &str,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        let frame = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(TOOLBAR_BUTTON_SIZE, TOOLBAR_BUTTON_HEIGHT),
        );
        // SAFETY: Calls NSButton's designated initializer inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // Keeps the visible rect, and with it the tracked area, inside the bounds.
        this.setClipsToBounds(true);
        this.setIdentifier(Some(&NSString::from_str(identifier)));
        this.setBordered(false);
        this.setImage(image);
        this.setImageScaling(NSImageScaling::ScaleNone);
        this.setToolTip(Some(&NSString::from_str(label)));
        this.set_target_action(target, action);
        this.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this.widthAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_SIZE)
            .setActive(true);
        this.heightAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_HEIGHT)
            .setActive(true);
        this
    }

    fn hover_rect(&self) -> NSRect {
        let bounds = self.bounds();
        let center_y = self
            .cell()
            .map_or(bounds.origin.y + bounds.size.height / 2.0, |cell| {
                let image = cell.imageRectForBounds(bounds);
                image.origin.y + image.size.height / 2.0
            });
        let size = TOOLBAR_BUTTON_SIZE;
        let y = (center_y - size / 2.0)
            .clamp(bounds.origin.y, bounds.origin.y + bounds.size.height - size);
        NSRect::new(
            NSPoint::new(bounds.origin.x, y),
            NSSize::new(bounds.size.width, size),
        )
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

define_class!(
    /// Item hosting a ToolbarButton or an NSStackView of them. AppKit does not validate items
    /// with custom views, so each button's enabled state is queried from the window by its identifier.
    #[unsafe(super(NSToolbarItem, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisButtonToolbarItem"]
    pub(crate) struct ButtonToolbarItem;

    impl ButtonToolbarItem {
        #[unsafe(method(validate))]
        fn validate(&self) {
            let Some(view) = self.view() else {
                return;
            };
            let Some(controller) = view.window().and_then(|w| controller_for_window(&w)) else {
                return;
            };
            let buttons = match view.downcast::<NSStackView>() {
                Ok(stack) => stack.arrangedSubviews().to_vec(),
                Err(view) => vec![view],
            };
            for button in buttons {
                let Ok(button) = button.downcast::<NSButton>() else {
                    continue;
                };
                let Some(identifier) = button.identifier() else {
                    continue;
                };
                let (enabled, icon) = controller.toolbar_button_state(&identifier.to_string());
                button.setEnabled(enabled);
                if let Some((symbol, label)) = icon {
                    button.setImage(toolbar_symbol(symbol, &label).as_deref());
                    button.setToolTip(Some(&NSString::from_str(&label)));
                }
            }
        }
    }
);

impl ButtonToolbarItem {
    pub(crate) fn new(
        mtm: MainThreadMarker,
        identifier: &NSString,
        view: &NSView,
    ) -> Retained<Self> {
        // SAFETY: Calls NSToolbarItem's designated initializer.
        let this: Retained<Self> =
            unsafe { msg_send![Self::alloc(mtm), initWithItemIdentifier: identifier] };
        this.setView(Some(view));
        this
    }
}
