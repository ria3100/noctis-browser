// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A clickable row in a list: an icon, a title and a detail at the trailing end (a time, a
//! count), filled like other clickable rows. It is a button, so Space presses it with the focus
//! and VoiceOver reads it as one element.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSButton, NSControl, NSEvent, NSFont, NSImage, NSImageScaling,
    NSImageView, NSLayoutConstraintOrientation, NSLineBreakMode, NSResponder, NSStackView,
    NSTextField, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSString};

use super::tokens::{color, radius, spacing, text};
use crate::cocoa::TargetAction as _;

/// Height of a row.
pub(crate) const HEIGHT: f64 = 32.0;
const ICON_SIZE: f64 = 16.0;
/// Space between the icon and the title, and between the title and the detail.
const GAP: f64 = spacing::MEDIUM;

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisListRow"]
    #[ivars = Cell<bool>]
    pub(crate) struct ListRow;

    impl ListRow {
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

        /// Clicks on the icon and labels press the row.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls NSView's hitTest: with the same argument; it returns a view or nil.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(Retained::into_super(Retained::into_super(self.retain()))))
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().set(true);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().set(false);
            NSView::setNeedsDisplay(self, true);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _rect: NSRect) {
            let fill = if self.isHighlighted() {
                super::row::selected_fill(self.ivars().get())
            } else {
                super::row::fill(self.ivars().get())
            };
            fill.setFill();
            self.shape().fill();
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

impl ListRow {
    fn shape(&self) -> Retained<NSBezierPath> {
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
            self.bounds(),
            radius::ROW,
            radius::ROW,
        )
    }
}

/// A row showing `icon`, `title` and `detail` that sends `action` to `target`. VoiceOver reads
/// `label`, which should name the title and the detail. Size it with `HEIGHT` and any width.
pub(crate) fn list_row(
    mtm: MainThreadMarker,
    icon: &NSImage,
    title: &str,
    detail: &str,
    label: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let this = ListRow::alloc(mtm).set_ivars(Cell::new(false));
    // SAFETY: Calls NSButton's designated initializer inherited from NSView.
    let this: Retained<ListRow> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
    this.setBordered(false);
    this.setTitle(&NSString::new());
    this.setAccessibilityLabel(Some(&NSString::from_str(label)));
    this.set_target_action(target, action);

    let image = NSImageView::imageViewWithImage(icon, mtm);
    image.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    for side in [image.widthAnchor(), image.heightAnchor()] {
        side.constraintEqualToConstant(ICON_SIZE).setActive(true);
    }
    let title = label_with(mtm, title, text::body(), &color::text());
    title.setContentCompressionResistancePriority_forOrientation(
        1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    // Takes the free width, which puts the detail at the trailing end.
    title.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    let detail = label_with(mtm, detail, text::caption(), &color::secondary_text());
    detail.setContentHuggingPriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let stack = NSStackView::new(mtm);
    stack.setSpacing(GAP);
    stack.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: 0.0,
        left: spacing::STANDARD,
        bottom: 0.0,
        right: spacing::MEDIUM,
    });
    stack.addArrangedSubview(&image);
    stack.addArrangedSubview(&title);
    stack.addArrangedSubview(&detail);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    stack.setAccessibilityElement(false);
    this.addSubview(&stack);
    for (a, b) in [
        (stack.leadingAnchor(), this.leadingAnchor()),
        (stack.trailingAnchor(), this.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    for (a, b) in [
        (stack.topAnchor(), this.topAnchor()),
        (stack.bottomAnchor(), this.bottomAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    Retained::into_super(this)
}

fn label_with(
    mtm: MainThreadMarker,
    value: &str,
    size: f64,
    text_color: &objc2_app_kit::NSColor,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(value), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(size)));
    label.setTextColor(Some(text_color));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setAccessibilityElement(false);
    label
}

/// Shows `row` (from `list_row`) as if the pointer were over it, for the design gallery.
pub(crate) fn show_hover(row: &NSButton) {
    if let Some(row) = row.downcast_ref::<ListRow>() {
        row.ivars().set(true);
        NSView::setNeedsDisplay(row, true);
    }
}
