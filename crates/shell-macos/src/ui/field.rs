// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Text fields drawn by the app: an input field (rounded, the hover fill and the border; the
//! border turns red on an error) and a search field (a capsule with the magnifier at the
//! leading end). Only their cells draw differently, so text input, input methods, the focus
//! ring, the clear button and VoiceOver stay the standard fields'.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSCell, NSControlSize, NSEvent, NSFont, NSSearchField, NSSearchFieldCell, NSText,
    NSTextField, NSTextFieldCell, NSView,
};
use objc2_foundation::{NSInteger, NSObject, NSRect, NSSize, NSString};

use super::tokens::{color, fill, radius, spacing, text};

/// Height of input and search fields.
const HEIGHT: f64 = 28.0;
/// Height of the large search field, the main control of a screen.
pub(crate) const LARGE_HEIGHT: f64 = 48.0;
/// Inset of the large search field's magnifier from the leading end, and the gap between the
/// magnifier and the text.
const LARGE_LEADING_INSET: f64 = spacing::LARGE;
const LARGE_ICON_GAP: f64 = spacing::STANDARD;
/// The large field's magnifier, sized to its text.
const LARGE_MAGNIFIER_SIZE: f64 = 18.0;
const LARGE_MAGNIFIER_POINT_SIZE: f64 = text::HEADING;
/// Inset of a multi-line field's text from the top and bottom, which puts its first line where a
/// single-line field's text is.
const MULTILINE_VERTICAL_INSET: f64 = 6.0;

#[derive(Default)]
struct FieldState {
    error: Cell<bool>,
    multiline: Cell<bool>,
}

/// Fills and outlines `frame`, rounded by `corner`; the border is red on an error.
fn draw_box(frame: NSRect, corner: f64, error: bool) {
    let inset = NSRect::new(
        objc2_foundation::NSPoint::new(frame.origin.x + 0.5, frame.origin.y + 0.5),
        NSSize::new(frame.size.width - 1.0, frame.size.height - 1.0),
    );
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(inset, corner, corner);
    fill::color(fill::HOVER).setFill();
    path.fill();
    let border = if error {
        color::danger()
    } else {
        fill::border()
    };
    border.setStroke();
    path.setLineWidth(1.0);
    path.stroke();
}

fn rounded(frame: NSRect, corner: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, corner, corner)
}

define_class!(
    #[unsafe(super(NSTextFieldCell, NSCell, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFieldCell"]
    #[ivars = FieldState]
    struct FieldCell;

    impl FieldCell {
        /// The text's area: inset at the sides, and centered vertically on one line or inset
        /// from the top on several.
        #[unsafe(method(drawingRectForBounds:))]
        fn drawing_rect_for_bounds(&self, rect: NSRect) -> NSRect {
            let multiline = self.ivars().multiline.get();
            let vertical = if multiline { MULTILINE_VERTICAL_INSET } else { 0.0 };
            let mut inner = NSRect::new(
                objc2_foundation::NSPoint::new(
                    rect.origin.x + spacing::STANDARD,
                    rect.origin.y + vertical,
                ),
                NSSize::new(
                    (rect.size.width - spacing::STANDARD * 2.0).max(0.0),
                    (rect.size.height - vertical * 2.0).max(0.0),
                ),
            );
            // SAFETY: Calls NSTextFieldCell's implementation of the same method.
            inner = unsafe { msg_send![super(self), drawingRectForBounds: inner] };
            if !multiline {
                // SAFETY: Calls NSCell's implementation, which measures the text without the inset.
                let size: NSSize = unsafe { msg_send![super(self), cellSizeForBounds: rect] };
                let height = size.height.min(rect.size.height);
                inner.origin.y = rect.origin.y + (rect.size.height - height) / 2.0;
                inner.size.height = height;
            }
            inner
        }

        #[unsafe(method(cellSizeForBounds:))]
        fn cell_size_for_bounds(&self, rect: NSRect) -> NSSize {
            let vertical = if self.ivars().multiline.get() {
                MULTILINE_VERTICAL_INSET * 2.0
            } else {
                0.0
            };
            let inner = NSRect::new(
                rect.origin,
                NSSize::new((rect.size.width - spacing::STANDARD * 2.0).max(0.0), rect.size.height),
            );
            // SAFETY: Calls NSTextFieldCell's implementation of the same method.
            let size: NSSize = unsafe { msg_send![super(self), cellSizeForBounds: inner] };
            NSSize::new(
                size.width + spacing::STANDARD * 2.0,
                (size.height + vertical).max(HEIGHT),
            )
        }

        #[unsafe(method(drawWithFrame:inView:))]
        fn draw_with_frame(&self, frame: NSRect, view: &NSView) {
            draw_box(frame, radius::ROW, self.ivars().error.get());
            self.drawInteriorWithFrame_inView(frame, view);
        }

        #[unsafe(method(drawFocusRingMaskWithFrame:inView:))]
        fn draw_focus_ring_mask(&self, frame: NSRect, _view: &NSView) {
            rounded(frame, radius::ROW).fill();
        }

        #[unsafe(method(focusRingMaskBoundsForFrame:inView:))]
        fn focus_ring_mask_bounds(&self, frame: NSRect, _view: &NSView) -> NSRect {
            frame
        }

        #[unsafe(method(editWithFrame:inView:editor:delegate:event:))]
        fn edit_with_frame(
            &self,
            rect: NSRect,
            view: &NSView,
            editor: &NSText,
            delegate: Option<&AnyObject>,
            event: Option<&NSEvent>,
        ) {
            let inner = self.drawingRectForBounds(rect);
            // SAFETY: Calls NSTextFieldCell's implementation with the text's area and the
            // arguments AppKit passed.
            unsafe {
                let _: () = msg_send![super(self), editWithFrame: inner, inView: view, editor: editor, delegate: delegate, event: event];
            }
        }

        #[unsafe(method(selectWithFrame:inView:editor:delegate:start:length:))]
        fn select_with_frame(
            &self,
            rect: NSRect,
            view: &NSView,
            editor: &NSText,
            delegate: Option<&AnyObject>,
            start: NSInteger,
            length: NSInteger,
        ) {
            let inner = self.drawingRectForBounds(rect);
            // SAFETY: Calls NSTextFieldCell's implementation with the text's area and the
            // arguments AppKit passed.
            unsafe {
                let _: () = msg_send![super(self), selectWithFrame: inner, inView: view, editor: editor, delegate: delegate, start: start, length: length];
            }
        }
    }
);

define_class!(
    #[unsafe(super(NSSearchFieldCell, NSTextFieldCell, NSCell, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSearchFieldCell"]
    struct SearchFieldCell;

    impl SearchFieldCell {
        #[unsafe(method(searchButtonRectForBounds:))]
        fn search_button_rect(&self, bounds: NSRect) -> NSRect {
            // SAFETY: Calls NSSearchFieldCell's implementation of the same method.
            let rect: NSRect = unsafe { msg_send![super(self), searchButtonRectForBounds: bounds] };
            if self.is_large() { large_magnifier_rect(bounds) } else { rect }
        }

        #[unsafe(method(searchTextRectForBounds:))]
        fn search_text_rect(&self, bounds: NSRect) -> NSRect {
            // SAFETY: Calls NSSearchFieldCell's implementation of the same method.
            let rect: NSRect = unsafe { msg_send![super(self), searchTextRectForBounds: bounds] };
            if self.is_large() {
                let magnifier = large_magnifier_rect(bounds);
                let leading = magnifier.origin.x + magnifier.size.width + LARGE_ICON_GAP;
                let trailing = self.large_cancel_rect(bounds).origin.x - spacing::SMALL;
                centered(bounds, NSRect::new(
                    objc2_foundation::NSPoint::new(leading, rect.origin.y),
                    NSSize::new((trailing - leading).max(0.0), self.line_height()),
                ))
            } else {
                rect
            }
        }

        #[unsafe(method(cancelButtonRectForBounds:))]
        fn cancel_button_rect(&self, bounds: NSRect) -> NSRect {
            if self.is_large() {
                self.large_cancel_rect(bounds)
            } else {
                // SAFETY: Calls NSSearchFieldCell's implementation of the same method.
                unsafe { msg_send![super(self), cancelButtonRectForBounds: bounds] }
            }
        }

        /// Draws the capsule in place of the system bezel; the magnifier, text and clear button
        /// are the cell's own.
        #[unsafe(method(drawWithFrame:inView:))]
        fn draw_with_frame(&self, frame: NSRect, view: &NSView) {
            draw_box(frame, radius::capsule(frame.size.height), false);
            self.drawInteriorWithFrame_inView(frame, view);
        }

        #[unsafe(method(drawFocusRingMaskWithFrame:inView:))]
        fn draw_focus_ring_mask(&self, frame: NSRect, _view: &NSView) {
            rounded(frame, radius::capsule(frame.size.height)).fill();
        }

        #[unsafe(method(focusRingMaskBoundsForFrame:inView:))]
        fn focus_ring_mask_bounds(&self, frame: NSRect, _view: &NSView) -> NSRect {
            frame
        }
    }
);

impl SearchFieldCell {
    /// The system's clear button, moved in from the trailing end as far as the magnifier is.
    fn large_cancel_rect(&self, bounds: NSRect) -> NSRect {
        // SAFETY: Calls NSSearchFieldCell's implementation of cancelButtonRectForBounds:.
        let rect: NSRect = unsafe { msg_send![super(self), cancelButtonRectForBounds: bounds] };
        let x = bounds.origin.x + bounds.size.width - LARGE_LEADING_INSET - rect.size.width
            + spacing::SMALL;
        centered(
            bounds,
            NSRect::new(objc2_foundation::NSPoint::new(x, rect.origin.y), rect.size),
        )
    }

    fn is_large(&self) -> bool {
        self.controlSize() == NSControlSize::Large
    }

    fn line_height(&self) -> f64 {
        self.font().map_or(HEIGHT, |font| {
            (font.ascender() - font.descender() + font.leading()).ceil()
        })
    }
}

fn large_magnifier_rect(bounds: NSRect) -> NSRect {
    centered(
        bounds,
        NSRect::new(
            objc2_foundation::NSPoint::new(bounds.origin.x + LARGE_LEADING_INSET, bounds.origin.y),
            NSSize::new(LARGE_MAGNIFIER_SIZE, LARGE_MAGNIFIER_SIZE),
        ),
    )
}

/// `rect` moved to the vertical middle of `bounds`.
fn centered(bounds: NSRect, rect: NSRect) -> NSRect {
    NSRect::new(
        objc2_foundation::NSPoint::new(
            rect.origin.x,
            (bounds.origin.y + (bounds.size.height - rect.size.height) / 2.0).round(),
        ),
        rect.size,
    )
}

/// An editable single-line input field showing `value`.
pub(crate) fn text_field(mtm: MainThreadMarker, value: &str) -> Retained<NSTextField> {
    let cell = FieldCell::alloc(mtm).set_ivars(FieldState::default());
    // SAFETY: Calls NSTextFieldCell's designated initializer.
    let cell: Retained<FieldCell> =
        unsafe { msg_send![super(cell), initTextCell: &*NSString::from_str(value)] };
    let field = NSTextField::new(mtm);
    field.setCell(Some(&cell));
    field.setEditable(true);
    field.setSelectable(true);
    field.setBezeled(false);
    field.setDrawsBackground(false);
    field.setFont(Some(&NSFont::systemFontOfSize(text::body())));
    field.setTextColor(Some(&color::text()));
    cell.setScrollable(true);
    cell.setUsesSingleLineMode(true);
    field
}

/// An editable field showing `value` that wraps its text over several lines.
pub(crate) fn multiline_text_field(mtm: MainThreadMarker, value: &str) -> Retained<NSTextField> {
    let field = text_field(mtm, value);
    if let Some(cell) = field.cell() {
        if let Ok(cell) = cell.clone().downcast::<FieldCell>() {
            cell.ivars().multiline.set(true);
        }
        cell.setUsesSingleLineMode(false);
        cell.setScrollable(false);
        cell.setWraps(true);
    }
    field
}

/// Shows whether `field` (from `text_field`) holds an error; put the reason in a label below it.
pub(crate) fn set_error(field: &NSTextField, error: bool) {
    if let Some(cell) = field.cell()
        && let Ok(cell) = cell.downcast::<FieldCell>()
        && cell.ivars().error.replace(error) != error
    {
        NSView::setNeedsDisplay(field, true);
    }
}

/// The label below a field that gives the reason for its error: small, in the danger color.
pub(crate) fn error_label(mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(text::caption())));
    label.setTextColor(Some(&color::danger()));
    label
}

/// A search field: a capsule with the magnifier at the leading end and a clear button.
pub(crate) fn search_field(mtm: MainThreadMarker) -> Retained<NSSearchField> {
    let field = make_search_field(mtm, NSControlSize::Regular, text::body());
    field
        .heightAnchor()
        .constraintEqualToConstant(HEIGHT)
        .setActive(true);
    field
}

/// The search field in the heading size, for a screen built around it. Placed by its frame,
/// `LARGE_HEIGHT` tall.
pub(crate) fn large_search_field(mtm: MainThreadMarker) -> Retained<NSSearchField> {
    let field = make_search_field(mtm, NSControlSize::Large, text::HEADING);
    let magnifier = super::symbol_image("magnifyingglass", "").map(|image| {
        let configuration =
            objc2_app_kit::NSImageSymbolConfiguration::configurationWithPointSize_weight(
                LARGE_MAGNIFIER_POINT_SIZE,
                // SAFETY: Reads an immutable AppKit-defined constant.
                unsafe { objc2_app_kit::NSFontWeightRegular },
            );
        image
            .imageWithSymbolConfiguration(&configuration)
            .unwrap_or(image)
    });
    if let Some(cell) = field
        .cell()
        .and_then(|cell| cell.downcast::<NSSearchFieldCell>().ok())
        && let Some(button) = cell.searchButtonCell()
        && let Some(magnifier) = magnifier
    {
        button.setImage(Some(&magnifier));
        button.setImageScaling(objc2_app_kit::NSImageScaling::ScaleProportionallyDown);
    }
    field
}

fn make_search_field(
    mtm: MainThreadMarker,
    size: NSControlSize,
    font_size: f64,
) -> Retained<NSSearchField> {
    // SAFETY: Calls NSSearchFieldCell's designated initializer.
    let cell: Retained<SearchFieldCell> =
        unsafe { msg_send![SearchFieldCell::alloc(mtm), initTextCell: &*NSString::new()] };
    cell.setControlSize(size);
    let field = NSSearchField::new(mtm);
    field.setCell(Some(&cell));
    field.setEditable(true);
    field.setSelectable(true);
    field.setBezeled(true);
    field.setFont(Some(&NSFont::systemFontOfSize(font_size)));
    cell.setScrollable(true);
    cell.setUsesSingleLineMode(true);
    field
}
