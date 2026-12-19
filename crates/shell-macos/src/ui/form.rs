// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings-style forms: headed cards of rows with a label, an optional description and a
//! control on the right, sized like the system's settings. Used by Settings and the tour.

use crate::cocoa::TargetAction;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{ClassType, MainThreadMarker};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSColor, NSControlSize, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSImage, NSImageScaling, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSPopUpButton, NSStackView, NSSwitch, NSTextField,
    NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSObjectProtocol, NSSize, NSString};

/// Card corner radius and fill (opacity relative to the label color).
pub(crate) const CARD_CORNER_RADIUS: f64 = 12.0;
pub(crate) const CARD_FILL_ALPHA: f64 = 0.05;

/// Section heading font size and the gap between a heading and its card.
const SECTION_TITLE_FONT_SIZE: f64 = 13.0;
const SECTION_TITLE_GAP: f64 = 6.0;

/// Row minimum height and insets.
const ROW_MIN_HEIGHT: f64 = 44.0;
const ROW_VERTICAL_INSET: f64 = 10.0;
pub(crate) const ROW_HORIZONTAL_INSET: f64 = 10.0;

/// Gap between a row's labels and its control, and between the title and the description.
const ROW_SPACING: f64 = 16.0;
const ROW_LABEL_SPACING: f64 = 2.0;

const ROW_DESCRIPTION_FONT_SIZE: f64 = 11.0;

/// Extra leading inset of rows nested under another row.
pub(crate) const NESTED_ROW_INDENT: f64 = 22.0;

/// Section heading icon size and its gap to the heading text.
const SECTION_ICON_SIZE: f64 = 16.0;
const SECTION_ICON_GAP: f64 = 6.0;

/// Switches use the small size, as in the system's settings.
const SWITCH_SIZE: NSControlSize = NSControlSize::Small;

/// Wrap width of a description in a card `card_width` wide whose row control is `control_width`.
pub(crate) fn description_width(card_width: f64, control_width: f64) -> f64 {
    card_width - description_margin(control_width)
}

/// How much narrower than the card a row description wraps when the row control is `control_width`.
pub(crate) fn description_margin(control_width: f64) -> f64 {
    ROW_HORIZONTAL_INSET * 2.0 + ROW_SPACING + control_width
}

/// A row description: small, secondary and wrapping.
pub(crate) fn description_label(mtm: MainThreadMarker, text: &str) -> Retained<NSTextField> {
    let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    field.setFont(Some(&NSFont::systemFontOfSize(ROW_DESCRIPTION_FONT_SIZE)));
    field.setTextColor(Some(&NSColor::secondaryLabelColor()));
    field.setContentCompressionResistancePriority_forOrientation(
        250.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    field
}

/// Names a row's switch or pop-up button (directly, or among the views of a stack) after the
/// row title, as they show no title of their own to VoiceOver.
fn label_unnamed_controls(title: &str, control: &NSView) {
    let label = NSString::from_str(title);
    let unnamed = |view: &NSView| {
        view.isKindOfClass(NSSwitch::class()) || view.isKindOfClass(NSPopUpButton::class())
    };
    if unnamed(control) {
        control.setAccessibilityLabel(Some(&label));
        return;
    }
    for view in &control.subviews() {
        if view.isKindOfClass(NSSwitch::class()) {
            view.setAccessibilityLabel(Some(&label));
        }
    }
}

/// A row in a card `card_width` wide: title and description on the left, `control` on the right.
pub(crate) fn row(
    mtm: MainThreadMarker,
    title: &str,
    description: Option<&NSTextField>,
    control: &NSView,
    card_width: f64,
) -> Retained<NSView> {
    indented_row(mtm, title, description, control, card_width, 0.0)
}

/// A row that belongs to the row above it, with its labels indented.
pub(crate) fn nested_row(
    mtm: MainThreadMarker,
    title: &str,
    description: Option<&NSTextField>,
    control: &NSView,
    card_width: f64,
) -> Retained<NSView> {
    indented_row(
        mtm,
        title,
        description,
        control,
        card_width - NESTED_ROW_INDENT,
        NESTED_ROW_INDENT,
    )
}

fn indented_row(
    mtm: MainThreadMarker,
    title: &str,
    description: Option<&NSTextField>,
    control: &NSView,
    card_width: f64,
    indent: f64,
) -> Retained<NSView> {
    let labels = NSStackView::new(mtm);
    labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    labels.setAlignment(NSLayoutAttribute::Leading);
    labels.setSpacing(ROW_LABEL_SPACING);
    labels.addArrangedSubview(&NSTextField::labelWithString(
        &NSString::from_str(title),
        mtm,
    ));
    if let Some(description) = description {
        // Set the wrap width up front, or the wrapped height comes out wrong.
        description
            .setPreferredMaxLayoutWidth(description_width(card_width, control.fittingSize().width));
        labels.addArrangedSubview(description);
    }
    labels.setContentCompressionResistancePriority_forOrientation(
        250.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label_unnamed_controls(title, control);
    let line = NSView::new(mtm);
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    labels.setTranslatesAutoresizingMaskIntoConstraints(false);
    control.setTranslatesAutoresizingMaskIntoConstraints(false);
    line.addSubview(&labels);
    line.addSubview(control);
    for constraint in [
        line.heightAnchor()
            .constraintGreaterThanOrEqualToConstant(ROW_MIN_HEIGHT),
        labels
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&line.leadingAnchor(), ROW_HORIZONTAL_INSET + indent),
        labels
            .topAnchor()
            .constraintGreaterThanOrEqualToAnchor_constant(&line.topAnchor(), ROW_VERTICAL_INSET),
        labels
            .bottomAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&line.bottomAnchor(), -ROW_VERTICAL_INSET),
        labels
            .centerYAnchor()
            .constraintEqualToAnchor(&line.centerYAnchor()),
        labels
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&control.leadingAnchor(), -ROW_SPACING),
        control
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&line.trailingAnchor(), -ROW_HORIZONTAL_INSET),
        control
            .centerYAnchor()
            .constraintEqualToAnchor(&line.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    line
}

/// What goes above a section's card.
#[derive(Default)]
pub(crate) struct Header<'a> {
    pub(crate) title: Option<&'a str>,
    pub(crate) icon: Option<&'a NSImage>,
    /// A wrapping label (see `description_label`) below the title.
    pub(crate) description: Option<&'a NSTextField>,
}

/// An optional heading above a rounded card holding `rows`, separated by lines. The card is
/// `card_width` wide, or as wide as the returned view when `None`.
pub(crate) fn section(
    mtm: MainThreadMarker,
    heading: Option<&str>,
    rows: &[Retained<NSView>],
    card_width: Option<f64>,
) -> Retained<NSView> {
    let header = Header {
        title: heading,
        ..Header::default()
    };
    section_with_header(mtm, &header, rows, card_width)
}

/// Like `section`, with an icon and a description around the heading.
pub(crate) fn section_with_header(
    mtm: MainThreadMarker,
    header: &Header<'_>,
    rows: &[Retained<NSView>],
    card_width: Option<f64>,
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(SECTION_TITLE_GAP);
    if let Some(heading) = header.title {
        let label = NSTextField::labelWithString(&NSString::from_str(heading), mtm);
        label.setFont(Some(&NSFont::boldSystemFontOfSize(SECTION_TITLE_FONT_SIZE)));
        label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        match header.icon {
            Some(icon) => {
                let image = NSImageView::imageViewWithImage(icon, mtm);
                image.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
                for constraint in [
                    image
                        .widthAnchor()
                        .constraintEqualToConstant(SECTION_ICON_SIZE),
                    image
                        .heightAnchor()
                        .constraintEqualToConstant(SECTION_ICON_SIZE),
                ] {
                    constraint.setActive(true);
                }
                let line = NSStackView::new(mtm);
                line.setSpacing(SECTION_ICON_GAP);
                line.addArrangedSubview(&image);
                line.addArrangedSubview(&label);
                stack.addArrangedSubview(&line);
            }
            None => stack.addArrangedSubview(&label),
        }
    }
    if let Some(description) = header.description {
        stack.addArrangedSubview(description);
    }
    if !rows.is_empty() {
        add_card(mtm, &stack, rows, card_width);
    }
    Retained::into_super(stack)
}

/// A rounded card holding `rows`, separated by lines, at the end of `stack`.
fn add_card(
    mtm: MainThreadMarker,
    stack: &NSStackView,
    rows: &[Retained<NSView>],
    card_width: Option<f64>,
) {
    let card = NSBox::new(mtm);
    card.setBoxType(NSBoxType::Custom);
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setBorderWidth(0.0);
    card.setCornerRadius(CARD_CORNER_RADIUS);
    card.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(CARD_FILL_ALPHA));
    card.setContentViewMargins(NSSize::new(0.0, 0.0));
    card.setTranslatesAutoresizingMaskIntoConstraints(false);
    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setSpacing(0.0);
    list.setTranslatesAutoresizingMaskIntoConstraints(false);
    for (index, line) in rows.iter().enumerate() {
        if index > 0 {
            let separator = NSBox::new(mtm);
            separator.setBoxType(NSBoxType::Separator);
            list.addArrangedSubview(&separator);
            separator
                .widthAnchor()
                .constraintEqualToAnchor_constant(&list.widthAnchor(), -ROW_HORIZONTAL_INSET * 2.0)
                .setActive(true);
        }
        list.addArrangedSubview(line);
        line.widthAnchor()
            .constraintEqualToAnchor(&list.widthAnchor())
            .setActive(true);
    }
    let inner = card.contentView().expect("NSBox has a content view");
    inner.addSubview(&list);
    stack.addArrangedSubview(&card);
    let card_width = match card_width {
        Some(width) => card.widthAnchor().constraintEqualToConstant(width),
        None => card
            .widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor()),
    };
    for constraint in [
        list.leadingAnchor()
            .constraintEqualToAnchor(&inner.leadingAnchor()),
        list.trailingAnchor()
            .constraintEqualToAnchor(&inner.trailingAnchor()),
        list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
        list.bottomAnchor()
            .constraintEqualToAnchor(&inner.bottomAnchor()),
        card_width,
    ] {
        constraint.setActive(true);
    }
}

pub(crate) fn switch(
    mtm: MainThreadMarker,
    on: bool,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSSwitch> {
    let switch = NSSwitch::new(mtm);
    switch.setControlSize(SWITCH_SIZE);
    switch.setState(if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    switch.set_target_action(target, action);
    switch
}

/// A popup `width` wide listing `items` (title, tag), with `selected` chosen.
pub(crate) fn popup(
    mtm: MainThreadMarker,
    items: &[(&str, isize)],
    selected: usize,
    target: &AnyObject,
    action: Sel,
    width: f64,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    for (title, tag) in items {
        popup.addItemWithTitle(&NSString::from_str(title));
        if let Some(item) = popup.lastItem() {
            item.setTag(*tag);
        }
    }
    popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
    popup.set_target_action(target, action);
    popup
        .widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
    popup
}
