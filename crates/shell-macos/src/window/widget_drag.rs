// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reordering sidebar widgets in settings by dragging the grip at the start of a row's controls.
//! A line marks where the widget will go; the order is saved when the mouse is released.

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSControl, NSCursor, NSEvent, NSEventMask, NSEventType,
    NSImageView, NSResponder, NSStackView, NSTitlePosition, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::sidebar_widgets::{WidgetKind, move_widget_to};
use crate::ui::tokens::color;

const GRIP_SYMBOL: &str = "line.3.horizontal";

/// Thickness of the drop position line.
const MARKER_HEIGHT: f64 = 2.0;

define_class!(
    /// The grip of a widget row; its tag is the widget kind's tag.
    #[unsafe(super(NSImageView, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWidgetGrip"]
    pub(super) struct WidgetGrip;

    impl WidgetGrip {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            track_drag(self);
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::openHandCursor());
        }
    }
);

impl WidgetGrip {
    pub(super) fn new(mtm: MainThreadMarker, kind: WidgetKind) -> Retained<Self> {
        // SAFETY: WidgetGrip is an NSImageView subclass without ivars of its own, usable after init.
        let grip: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
        grip.setImage(crate::ui::symbol_image(GRIP_SYMBOL, "").as_deref());
        grip.setContentTintColor(Some(&color::tertiary_text()));
        grip.setTag(kind.tag());
        // The move up and down buttons next to it do the same for VoiceOver.
        if let Some(cell) = grip.cell() {
            cell.setAccessibilityElement(false);
        }
        grip
    }
}

/// The view containing `view`.
fn parent(view: &NSView) -> Option<Retained<NSView>> {
    // SAFETY: Reads the superview of a view on the main thread.
    unsafe { view.superview() }
}

/// The grip among `view`'s descendants, if any.
fn grip_in(view: &NSView) -> Option<Retained<WidgetGrip>> {
    view.subviews()
        .iter()
        .find_map(|subview| grip_in(&subview).or_else(|| subview.downcast::<WidgetGrip>().ok()))
}

/// Follows the mouse until it is released, showing where the row would go, then moves the widget.
fn track_drag(grip: &WidgetGrip) {
    let mtm = grip.mtm();
    let Some(kind) = WidgetKind::from_tag(grip.tag()) else {
        return;
    };
    // Grip → controls → row → the card's list of rows.
    let Some(list) = parent(grip)
        .and_then(|controls| parent(&controls))
        .and_then(|row| parent(&row))
        .and_then(|list| list.downcast::<NSStackView>().ok())
    else {
        return;
    };
    let Some(window) = grip.window() else {
        return;
    };
    // Rows with a grip, in order, with their kinds.
    let rows: Vec<(Retained<NSView>, isize)> = list
        .arrangedSubviews()
        .iter()
        .filter_map(|row| grip_in(&row).map(|g| (row.clone(), g.tag())))
        .collect();
    let Some(from) = rows.iter().position(|(_, tag)| *tag == kind.tag()) else {
        return;
    };
    let marker = NSBox::new(mtm);
    marker.setBoxType(NSBoxType::Custom);
    marker.setTitlePosition(NSTitlePosition::NoTitle);
    marker.setBorderWidth(0.0);
    marker.setFillColor(&color::accent());
    list.addSubview(&marker);
    let cursor = NSCursor::closedHandCursor();
    cursor.push();
    let mut target = from;
    while let Some(event) =
        window.nextEventMatchingMask(NSEventMask::LeftMouseDragged | NSEventMask::LeftMouseUp)
    {
        let point = list.convertPoint_fromView(event.locationInWindow(), None);
        target = drop_index(&list, &rows, point);
        let edge = rows
            .get(target)
            .map_or_else(|| list_end(&list), |(row, _)| top_edge(&list, &row.frame()));
        marker.setFrame(NSRect::new(
            NSPoint::new(0.0, edge - MARKER_HEIGHT / 2.0),
            NSSize::new(list.bounds().size.width, MARKER_HEIGHT),
        ));
        if event.r#type() == NSEventType::LeftMouseUp {
            break;
        }
    }
    NSCursor::pop(&cursor);
    marker.removeFromSuperview();
    let to = if target > from { target - 1 } else { target };
    if to != from {
        move_widget_to(kind, to);
    }
}

/// How many rows are above `point`.
fn drop_index(list: &NSView, rows: &[(Retained<NSView>, isize)], point: NSPoint) -> usize {
    rows.iter()
        .filter(|(row, _)| {
            let frame = row.frame();
            let middle = frame.origin.y + frame.size.height / 2.0;
            if list.isFlipped() {
                middle < point.y
            } else {
                middle > point.y
            }
        })
        .count()
}

/// The y of the upper edge of `frame` in `list`.
fn top_edge(list: &NSView, frame: &NSRect) -> f64 {
    if list.isFlipped() {
        frame.origin.y
    } else {
        frame.origin.y + frame.size.height
    }
}

/// The y of the bottom of the list.
fn list_end(list: &NSView) -> f64 {
    if list.isFlipped() {
        list.bounds().size.height
    } else {
        0.0
    }
}
