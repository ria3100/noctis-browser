// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings-style forms: rows with a label, an optional description and a control on the right,
//! grouped in headed cards (the tour) or in split sections with the heading in a column on the
//! left (Settings).

use super::tokens::{color, fill, radius, spacing, text};
use crate::cocoa::TargetAction;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{ClassType, MainThreadMarker};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSControlSize, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSImage, NSImageScaling, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSPopUpButton, NSStackView, NSSwitch, NSTextField,
    NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSObjectProtocol, NSSize, NSString};

/// Card corner radius and fill (opacity relative to the label color).
pub(crate) const CARD_CORNER_RADIUS: f64 = radius::PANEL;

/// Between a section heading and its card.
const SECTION_TITLE_GAP: f64 = spacing::STANDARD;

/// Row minimum height and insets.
const ROW_MIN_HEIGHT: f64 = 44.0;
const ROW_VERTICAL_INSET: f64 = spacing::MEDIUM;
/// Space above and below a control: where a regular-size control (24pt) sits in a row of the
/// minimum height, so a taller control keeps the same distance to the rows around it.
const ROW_CONTROL_INSET: f64 = (ROW_MIN_HEIGHT - 24.0) / 2.0;
pub(crate) const ROW_HORIZONTAL_INSET: f64 = spacing::MEDIUM;

/// Gap between a row's labels and its control, and between the title and the description.
const ROW_SPACING: f64 = spacing::LARGE;
const ROW_LABEL_SPACING: f64 = spacing::TIGHT;

/// Extra leading inset of rows nested under another row.
pub(crate) const NESTED_ROW_INDENT: f64 = spacing::SECTION;

/// Section heading icon size and its gap to the heading text.
const SECTION_ICON_SIZE: f64 = 16.0;
const SECTION_ICON_GAP: f64 = spacing::STANDARD;

/// Width of a split section's heading column, and the gap between it and the rows.
pub(crate) const SPLIT_HEADING_WIDTH: f64 = 180.0;
const SPLIT_GAP: f64 = spacing::SECTION;
/// Space between a split section's line and its content, and below the content.
const SPLIT_PADDING: f64 = spacing::SECTION;
/// Gap between the heading and the rows when the heading sits above them.
const SPLIT_STACKED_GAP: f64 = spacing::STANDARD;

/// Between a row title and its "?" button.
const HELP_GAP: f64 = spacing::SMALL;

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
    field.setFont(Some(&NSFont::systemFontOfSize(text::caption())));
    field.setTextColor(Some(&color::secondary_text()));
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
    indented_row(mtm, title, None, description, control, card_width, 0.0)
}

/// A row with a "?" button (`ui::help_button`) after its title, nested under the row above when
/// `nested`.
pub(crate) fn row_with_help(
    mtm: MainThreadMarker,
    title: &str,
    help: Option<&NSView>,
    description: Option<&NSTextField>,
    control: &NSView,
    card_width: f64,
    nested: bool,
) -> Retained<NSView> {
    let indent = if nested { NESTED_ROW_INDENT } else { 0.0 };
    indented_row(
        mtm,
        title,
        help,
        description,
        control,
        card_width - indent,
        indent,
    )
}

fn indented_row(
    mtm: MainThreadMarker,
    title: &str,
    help: Option<&NSView>,
    description: Option<&NSTextField>,
    control: &NSView,
    card_width: f64,
    indent: f64,
) -> Retained<NSView> {
    let labels = NSStackView::new(mtm);
    labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    labels.setAlignment(NSLayoutAttribute::Leading);
    labels.setSpacing(ROW_LABEL_SPACING);
    let title_label = NSTextField::labelWithString(&NSString::from_str(title), mtm);
    let title_line: Retained<NSView> = if let Some(help) = help {
        let line = NSStackView::new(mtm);
        line.setSpacing(HELP_GAP);
        line.addArrangedSubview(&title_label);
        line.addArrangedSubview(help);
        Retained::into_super(line)
    } else {
        Retained::into_super(Retained::into_super(title_label.clone()))
    };
    labels.addArrangedSubview(&title_line);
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
    // A control of several lines (a stack) lines its first line up with the title, instead of
    // both being centered.
    let first_line = control
        .downcast_ref::<NSStackView>()
        .filter(|stack| stack.orientation() == NSUserInterfaceLayoutOrientation::Vertical)
        .and_then(|stack| stack.arrangedSubviews().firstObject());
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
            .trailingAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&control.leadingAnchor(), -ROW_SPACING),
        control
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&line.trailingAnchor(), -ROW_HORIZONTAL_INSET),
        control
            .topAnchor()
            .constraintGreaterThanOrEqualToAnchor_constant(&line.topAnchor(), ROW_CONTROL_INSET),
        control
            .bottomAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&line.bottomAnchor(), -ROW_CONTROL_INSET),
    ] {
        constraint.setActive(true);
    }
    let vertical = match &first_line {
        Some(first) => [
            title_line
                .centerYAnchor()
                .constraintEqualToAnchor(&first.centerYAnchor()),
            control
                .topAnchor()
                .constraintEqualToAnchor_constant(&line.topAnchor(), ROW_CONTROL_INSET),
        ],
        None => [
            labels
                .centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
            control
                .centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
        ],
    };
    for constraint in vertical {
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
        label.setFont(Some(&NSFont::boldSystemFontOfSize(text::body())));
        label.setTextColor(Some(&color::secondary_text()));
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
    card.setFillColor(&fill::color(fill::HOVER));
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

/// A section with a line above it, its heading (and `icon`) in a column on the left and `rows`
/// on the right, below `note` when there is one. `set_split_stacked` puts the heading above the
/// rows instead, for narrow widths.
pub(crate) fn split_section(
    mtm: MainThreadMarker,
    heading: Option<&str>,
    icon: Option<&NSImage>,
    note: Option<&NSView>,
    rows: &[Retained<NSView>],
) -> Retained<NSStackView> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Custom);
    line.setTitlePosition(NSTitlePosition::NoTitle);
    line.setBorderWidth(0.0);
    line.setFillColor(&fill::border());
    line.heightAnchor()
        .constraintEqualToConstant(1.0)
        .setActive(true);

    let heading_column = NSStackView::new(mtm);
    heading_column.setSpacing(SECTION_ICON_GAP);
    heading_column.setAlignment(NSLayoutAttribute::FirstBaseline);
    heading_column.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: ROW_VERTICAL_INSET,
        left: 0.0,
        bottom: 0.0,
        right: 0.0,
    });
    if let Some(icon) = icon {
        let image = NSImageView::imageViewWithImage(icon, mtm);
        image.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        for side in [image.widthAnchor(), image.heightAnchor()] {
            side.constraintEqualToConstant(SECTION_ICON_SIZE)
                .setActive(true);
        }
        heading_column.addArrangedSubview(&image);
    }
    if let Some(heading) = heading {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(heading), mtm);
        // SAFETY: Reads an AppKit-defined constant.
        let weight = unsafe { objc2_app_kit::NSFontWeightSemibold };
        label.setFont(Some(&NSFont::systemFontOfSize_weight(text::body(), weight)));
        label.setTextColor(Some(&color::text()));
        label.setPreferredMaxLayoutWidth(SPLIT_HEADING_WIDTH - SECTION_ICON_SIZE);
        heading_column.addArrangedSubview(&label);
    }
    heading_column
        .widthAnchor()
        .constraintEqualToConstant(SPLIT_HEADING_WIDTH)
        .setActive(true);

    let rows_column = NSStackView::new(mtm);
    rows_column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    rows_column.setAlignment(NSLayoutAttribute::Leading);
    rows_column.setSpacing(0.0);
    let mut lines: Vec<&NSView> = note.into_iter().collect();
    lines.extend(rows.iter().map(|row| &**row));
    for view in lines {
        rows_column.addArrangedSubview(view);
        view.widthAnchor()
            .constraintEqualToAnchor(&rows_column.widthAnchor())
            .setActive(true);
    }
    rows_column
        .setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);

    let body = NSStackView::new(mtm);
    body.setAlignment(NSLayoutAttribute::Top);
    body.setSpacing(SPLIT_GAP);
    body.addArrangedSubview(&heading_column);
    body.addArrangedSubview(&rows_column);
    // Only holds while stacked; side by side, the heading column takes its share first.
    let fill_width = rows_column
        .widthAnchor()
        .constraintEqualToAnchor(&body.widthAnchor());
    fill_width.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
    fill_width.setActive(true);

    let section = NSStackView::new(mtm);
    section.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    section.setAlignment(NSLayoutAttribute::Leading);
    section.setSpacing(SPLIT_PADDING);
    section.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: 0.0,
        left: 0.0,
        bottom: SPLIT_PADDING,
        right: 0.0,
    });
    let line: Retained<NSView> = Retained::into_super(line);
    let body_view: Retained<NSView> = Retained::into_super(body);
    for view in [&line, &body_view] {
        section.addArrangedSubview(view);
        view.widthAnchor()
            .constraintEqualToAnchor(&section.widthAnchor())
            .setActive(true);
    }
    section
}

/// Puts a `split_section`'s heading above its rows, or back in its column on the left.
pub(crate) fn set_split_stacked(section: &NSStackView, stacked: bool) {
    let Some(body) = section
        .arrangedSubviews()
        .iter()
        .nth(1)
        .and_then(|view| view.downcast::<NSStackView>().ok())
    else {
        return;
    };
    body.setOrientation(if stacked {
        NSUserInterfaceLayoutOrientation::Vertical
    } else {
        NSUserInterfaceLayoutOrientation::Horizontal
    });
    body.setAlignment(if stacked {
        NSLayoutAttribute::Leading
    } else {
        NSLayoutAttribute::Top
    });
    body.setSpacing(if stacked {
        SPLIT_STACKED_GAP
    } else {
        SPLIT_GAP
    });
    if let Some(heading) = body.arrangedSubviews().firstObject() {
        heading.setHidden(stacked && heading.subviews().is_empty());
    }
}

/// Width of a `split_section`'s rows in a section `width` wide.
pub(crate) fn split_rows_width(width: f64, stacked: bool) -> f64 {
    if stacked {
        width
    } else {
        width - SPLIT_HEADING_WIDTH - SPLIT_GAP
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
/// Widens `popup` (from `popup`) to its longest choice, between `min` and `max`.
pub(crate) fn fit_popup_width(popup: &NSPopUpButton, min: f64, max: f64) {
    let width = popup.intrinsicContentSize().width.clamp(min, max);
    for constraint in &popup.constraints() {
        if constraint.firstAttribute() == NSLayoutAttribute::Width {
            constraint.setConstant(width);
        }
    }
}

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
        crate::cocoa::add_popup_item(&popup, title);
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
