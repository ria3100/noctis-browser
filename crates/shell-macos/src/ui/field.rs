// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A search field drawn by the app: a capsule with the hover fill and the border, and the
//! magnifier at the leading end. Only its cell draws differently, so text input, input methods,
//! the focus ring, the clear button and VoiceOver stay the standard field's.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSCell, NSFont, NSSearchField, NSSearchFieldCell, NSTextFieldCell, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use super::tokens::{fill, radius, text};

const HEIGHT: f64 = 28.0;

fn capsule(frame: NSRect) -> Retained<NSBezierPath> {
    let corner = radius::capsule(frame.size.height);
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, corner, corner)
}

define_class!(
    #[unsafe(super(NSSearchFieldCell, NSTextFieldCell, NSCell, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSearchFieldCell"]
    struct SearchFieldCell;

    impl SearchFieldCell {
        /// Draws the capsule in place of the system bezel; the magnifier, text and clear button
        /// are the cell's own.
        #[unsafe(method(drawWithFrame:inView:))]
        fn draw_with_frame(&self, frame: NSRect, view: &NSView) {
            let corner = radius::capsule(frame.size.height);
            let inset = NSRect::new(
                NSPoint::new(frame.origin.x + 0.5, frame.origin.y + 0.5),
                NSSize::new(frame.size.width - 1.0, frame.size.height - 1.0),
            );
            let path =
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(inset, corner, corner);
            fill::color(fill::HOVER).setFill();
            path.fill();
            fill::border().setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            self.drawInteriorWithFrame_inView(frame, view);
        }

        #[unsafe(method(drawFocusRingMaskWithFrame:inView:))]
        fn draw_focus_ring_mask(&self, frame: NSRect, _view: &NSView) {
            capsule(frame).fill();
        }

        #[unsafe(method(focusRingMaskBoundsForFrame:inView:))]
        fn focus_ring_mask_bounds(&self, frame: NSRect, _view: &NSView) -> NSRect {
            frame
        }
    }
);

/// A search field: a capsule with the magnifier at the leading end and a clear button.
pub(crate) fn search_field(mtm: MainThreadMarker) -> Retained<NSSearchField> {
    // SAFETY: Calls NSSearchFieldCell's designated initializer.
    let cell: Retained<SearchFieldCell> =
        unsafe { msg_send![SearchFieldCell::alloc(mtm), initTextCell: &*NSString::new()] };
    let field = NSSearchField::new(mtm);
    field.setCell(Some(&cell));
    field.setEditable(true);
    field.setSelectable(true);
    field.setBezeled(true);
    field.setFont(Some(&NSFont::systemFontOfSize(text::body())));
    cell.setScrollable(true);
    cell.setUsesSingleLineMode(true);
    field
        .heightAnchor()
        .constraintEqualToConstant(HEIGHT)
        .setActive(true);
    field
}
