// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Text buttons drawn by the app: primary (the text color filled, with the title in the page
//! color; one per screen), normal (the hover fill) and destructive (the hover fill with the
//! title in the danger color). They stay `NSButton`s, so key equivalents, keyboard focus,
//! VoiceOver and the enabled state work as usual; only the drawing is the app's.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSButton, NSColor, NSControl, NSControlSize, NSEvent, NSFont,
    NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext, NSResponder,
    NSStringDrawing, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_core_graphics::CGContext;
use objc2_foundation::{NSDictionary, NSObject, NSPoint, NSRect, NSSize, NSString};

use super::tokens::{color, fill, radius, spacing, text};
use crate::cocoa::TargetAction;

/// Height of regular and large buttons, as the system's push buttons.
const HEIGHT: f64 = 24.0;
const LARGE_HEIGHT: f64 = 32.0;

/// Opacity of a primary button under the pointer, of any button while pressed, and of a
/// disabled one.
const PRIMARY_HOVER_ALPHA: f64 = 0.88;
const PRESSED_ALPHA: f64 = 0.75;
pub(crate) const DISABLED_ALPHA: f64 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Primary,
    Normal,
    Destructive,
}

pub(crate) struct State {
    kind: Cell<Kind>,
    hovered: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisButton"]
    #[ivars = State]
    pub(crate) struct Button;

    impl Button {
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
            self.ivars().hovered.set(true);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().hovered.set(false);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            let title = self.title_size();
            let height = if self.controlSize() == NSControlSize::Large {
                LARGE_HEIGHT
            } else {
                HEIGHT
            };
            NSSize::new(title.width.ceil() + spacing::MEDIUM * 2.0, height)
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _rect: NSRect) {
            let look = Look {
                kind: self.ivars().kind.get(),
                enabled: self.isEnabled(),
                hovered: self.ivars().hovered.get(),
                pressed: self.isHighlighted(),
            };
            let context = NSGraphicsContext::currentContext().map(|context| context.CGContext());
            CGContext::save_g_state(context.as_deref());
            CGContext::set_alpha(context.as_deref(), look.alpha());
            look.fill().setFill();
            self.shape().fill();
            self.draw_title(&look.title_color());
            CGContext::restore_g_state(context.as_deref());
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            self.shape().fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }
    }
);

/// How a button is drawn in its current state.
#[derive(Clone, Copy)]
struct Look {
    kind: Kind,
    enabled: bool,
    hovered: bool,
    pressed: bool,
}

impl Look {
    fn alpha(self) -> f64 {
        if !self.enabled {
            DISABLED_ALPHA
        } else if self.pressed {
            PRESSED_ALPHA
        } else if self.hovered && self.kind == Kind::Primary {
            PRIMARY_HOVER_ALPHA
        } else {
            1.0
        }
    }

    fn fill(self) -> Retained<NSColor> {
        match self.kind {
            Kind::Primary => color::text(),
            Kind::Normal | Kind::Destructive => {
                let strong = self.enabled && (self.hovered || self.pressed);
                fill::color(if strong { fill::SELECTED } else { fill::HOVER })
            }
        }
    }

    fn title_color(self) -> Retained<NSColor> {
        match self.kind {
            Kind::Primary => color::page(),
            Kind::Normal => color::text(),
            Kind::Destructive => color::danger(),
        }
    }
}

impl Button {
    fn shape(&self) -> Retained<NSBezierPath> {
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            self.bounds(),
            radius::BUTTON,
            radius::BUTTON,
        )
    }

    fn attributes(color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
        let font = NSFont::systemFontOfSize(text::body());
        // SAFETY: Reads AppKit's attribute name constants.
        let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let values: [&AnyObject; 2] = [&font, color];
        NSDictionary::from_slices(&keys, &values)
    }

    fn title_size(&self) -> NSSize {
        // SAFETY: The attributes are a font and a color under their own keys.
        unsafe {
            self.title()
                .sizeWithAttributes(Some(&Self::attributes(&color::text())))
        }
    }

    fn draw_title(&self, color: &NSColor) {
        let bounds = self.bounds();
        let size = self.title_size();
        let origin = NSPoint::new(
            bounds.origin.x + ((bounds.size.width - size.width) / 2.0).max(spacing::MEDIUM),
            bounds.origin.y + (bounds.size.height - size.height) / 2.0,
        );
        // SAFETY: The attributes are a font and a color under their own keys.
        unsafe {
            self.title()
                .drawAtPoint_withAttributes(origin, Some(&Self::attributes(color)));
        }
    }
}

/// A text button of `kind` titled `title`. A primary button usually also gets Return as its key
/// equivalent.
pub(crate) fn button(
    mtm: MainThreadMarker,
    kind: Kind,
    title: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let this = Button::alloc(mtm).set_ivars(State {
        kind: Cell::new(kind),
        hovered: Cell::new(false),
    });
    // SAFETY: Calls NSButton's designated initializer inherited from NSView.
    let this: Retained<Button> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
    this.setBordered(false);
    this.setTitle(&NSString::from_str(title));
    this.set_target_action(target, action);
    Retained::into_super(this)
}

/// Shows `button` (from `button`) as if the pointer were over it, for the design gallery.
pub(crate) fn show_hover(button: &NSButton) {
    if let Some(button) = button.downcast_ref::<Button>() {
        button.ivars().hovered.set(true);
        NSView::setNeedsDisplay(button, true);
    }
}
