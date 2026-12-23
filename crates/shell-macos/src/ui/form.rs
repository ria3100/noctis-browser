// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings-style forms: rows with a label, an optional description and a control on the right,
//! grouped in headed cards: the tour's, and Settings' bordered groups whose heading lines up with
//! the row titles.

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

/// Leading and trailing inset of the rows in a Settings group, and of the text outside its card
/// (page titles, headings, notes), which lines that text up with the row titles.
pub(crate) const TEXT_INSET: f64 = spacing::LARGE;
/// Between a group's heading (or note) and its card.
const GROUP_HEADING_GAP: f64 = spacing::STANDARD;

/// Between a row title and its "?" button.
const HELP_GAP: f64 = spacing::SMALL;

/// Priority of a fitted popup's width: below the row labels' compression resistance, above the
/// popup's own (lowered, as its natural width is its longest choice).
const FITTED_POPUP_PRIORITY: f32 = 500.0;

/// Switches use the small size, as in the system's settings.
const SWITCH_SIZE: NSControlSize = NSControlSize::Small;

/// How much narrower than the card a description wraps in a row with side insets `inset` whose
/// control is `control_width`.
fn row_margin(inset: f64, control_width: f64) -> f64 {
    inset * 2.0 + ROW_SPACING + control_width
}

/// How much narrower than the card a description wraps in a Settings row (`row_with_help`) whose
/// control is `control_width`.
pub(crate) fn description_margin(control_width: f64) -> f64 {
    row_margin(TEXT_INSET, control_width)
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
    indented_row(
        mtm,
        title,
        None,
        description,
        control,
        card_width,
        (ROW_HORIZONTAL_INSET, 0.0),
    )
}

/// A row of a Settings group, with a "?" button (`ui::help_button`) after its title, nested under
/// the row above when `nested`.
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
        (TEXT_INSET, indent),
    )
}

fn indented_row(
    mtm: MainThreadMarker,
    title: &str,
    help: Option<&NSView>,
    description: Option<&NSTextField>,
    control: &NSView,
    card_width: f64,
    (inset, indent): (f64, f64),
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
        description.setPreferredMaxLayoutWidth(
            card_width - row_margin(inset, control.fittingSize().width),
        );
        labels.addArrangedSubview(description);
    }
    // Above `FITTED_POPUP_PRIORITY`, so a fitted popup narrows first.
    labels.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultHigh,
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
            .constraintEqualToAnchor_constant(&line.leadingAnchor(), inset + indent),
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
            .constraintEqualToAnchor_constant(&line.trailingAnchor(), -inset),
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
    let card = card(mtm, rows, ROW_HORIZONTAL_INSET);
    stack.addArrangedSubview(&card);
    match card_width {
        Some(width) => card.widthAnchor().constraintEqualToConstant(width),
        None => card
            .widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor()),
    }
    .setActive(true);
}

/// A rounded card holding `rows`, separated by lines `separator_inset` short of each side.
fn card(mtm: MainThreadMarker, rows: &[Retained<NSView>], separator_inset: f64) -> Retained<NSBox> {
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
                .constraintEqualToAnchor_constant(&list.widthAnchor(), -separator_inset * 2.0)
                .setActive(true);
        }
        list.addArrangedSubview(line);
        line.widthAnchor()
            .constraintEqualToAnchor(&list.widthAnchor())
            .setActive(true);
    }
    let inner = card.contentView().expect("NSBox has a content view");
    inner.addSubview(&list);
    for constraint in [
        list.leadingAnchor()
            .constraintEqualToAnchor(&inner.leadingAnchor()),
        list.trailingAnchor()
            .constraintEqualToAnchor(&inner.trailingAnchor()),
        list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
        list.bottomAnchor()
            .constraintEqualToAnchor(&inner.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    card
}

/// `view` in a holder `TEXT_INSET` narrower on each side, so text outside a card lines up with
/// the row titles inside it.
pub(crate) fn text_inset(mtm: MainThreadMarker, view: &NSView) -> Retained<NSView> {
    let holder = NSStackView::new(mtm);
    holder.setEdgeInsets(objc2_foundation::NSEdgeInsets {
        top: 0.0,
        left: TEXT_INSET,
        bottom: 0.0,
        right: TEXT_INSET,
    });
    holder.addArrangedSubview(view);
    Retained::into_super(holder)
}

/// A Settings group: its heading (and `icon`), then `note` when there is one, then a bordered card
/// holding `rows` with lines from edge to edge. The heading and the note line up with the row
/// titles, so the card reaches `TEXT_INSET` further out on each side.
pub(crate) fn group(
    mtm: MainThreadMarker,
    heading: Option<&str>,
    icon: Option<&NSImage>,
    note: Option<&NSView>,
    rows: &[Retained<NSView>],
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(GROUP_HEADING_GAP);
    let mut views: Vec<Retained<NSView>> = Vec::new();
    if heading.is_some() || icon.is_some() {
        let line = NSStackView::new(mtm);
        line.setSpacing(SECTION_ICON_GAP);
        line.setAlignment(NSLayoutAttribute::FirstBaseline);
        if let Some(icon) = icon {
            let image = NSImageView::imageViewWithImage(icon, mtm);
            image.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            for side in [image.widthAnchor(), image.heightAnchor()] {
                side.constraintEqualToConstant(SECTION_ICON_SIZE)
                    .setActive(true);
            }
            line.addArrangedSubview(&image);
        }
        if let Some(heading) = heading {
            let label = NSTextField::wrappingLabelWithString(&NSString::from_str(heading), mtm);
            // SAFETY: Reads an AppKit-defined constant.
            let weight = unsafe { objc2_app_kit::NSFontWeightSemibold };
            label.setFont(Some(&NSFont::systemFontOfSize_weight(text::body(), weight)));
            label.setTextColor(Some(&color::text()));
            label.setContentCompressionResistancePriority_forOrientation(
                250.0,
                NSLayoutConstraintOrientation::Horizontal,
            );
            line.addArrangedSubview(&label);
        }
        views.push(text_inset(mtm, &line));
    }
    if let Some(note) = note {
        views.push(text_inset(mtm, note));
    }
    if !rows.is_empty() {
        let card = card(mtm, rows, 0.0);
        card.setBorderWidth(1.0);
        card.setBorderColor(&fill::border());
        card.setFillColor(&fill::color(fill::CARD));
        views.push(Retained::into_super(card));
    }
    for view in &views {
        stack.addArrangedSubview(view);
        view.widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
    }
    Retained::into_super(stack)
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
/// Widens `popup` (from `popup`) to its longest choice, between `min` and `max`. Short of room
/// it narrows back towards `min` before the row title is cut off.
pub(crate) fn fit_popup_width(popup: &NSPopUpButton, min: f64, max: f64) {
    let width = popup.intrinsicContentSize().width.clamp(min, max);
    for constraint in &popup.constraints() {
        if constraint.firstAttribute() == NSLayoutAttribute::Width {
            constraint.setActive(false);
        }
    }
    popup.setContentCompressionResistancePriority_forOrientation(
        objc2_app_kit::NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    let fitted = popup.widthAnchor().constraintEqualToConstant(width);
    fitted.setPriority(FITTED_POPUP_PRIORITY);
    for constraint in [
        fitted,
        popup
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(min),
    ] {
        constraint.setActive(true);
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
