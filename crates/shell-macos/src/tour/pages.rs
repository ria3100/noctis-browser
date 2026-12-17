// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The tour's pages and the controls on them.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSBox, NSBoxType, NSButton, NSColor, NSControlSize, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSImageView, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSPopUpButton, NSProgressIndicator, NSProgressIndicatorStyle, NSStackView, NSSwitch,
    NSTextAlignment, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSRect, NSSize, NSString};

use super::{ClientRow, TourController, WINDOW_WIDTH, preview};
use crate::agent::client_config::{self, Client};
use crate::cocoa::{TargetAction, button};
use crate::ui::{FlippedView, symbol_image};

pub(super) const BUTTON_HEIGHT: f64 = 32.0;

/// Horizontal inset of page content.
const PAGE_INSET: f64 = 64.0;

/// Header: title top and font size, message font size and gap below the title.
const TITLE_TOP: f64 = 12.0;
const TITLE_FONT_SIZE: f64 = 26.0;
const MESSAGE_FONT_SIZE: f64 = 13.0;
const MESSAGE_GAP: f64 = 8.0;

/// Top of the content below the header.
const CONTENT_TOP: f64 = 112.0;

/// Gap between the two columns of the appearance and agents pages.
const COLUMN_GAP: f64 = 32.0;

/// Width of the single-column content (import).
const NARROW_WIDTH: f64 = 520.0;

/// Card: corner radius, fill (opacity relative to the label color), section heading gap and font.
const CARD_CORNER_RADIUS: f64 = 10.0;
const CARD_FILL_ALPHA: f64 = 0.06;
const HEADING_GAP: f64 = 6.0;
const HEADING_FONT_SIZE: f64 = 13.0;
const SECTION_SPACING: f64 = 18.0;

/// Card rows: minimum height, insets, label-control gap, description font size.
const ROW_MIN_HEIGHT: f64 = 40.0;
const ROW_VERTICAL_INSET: f64 = 9.0;
const ROW_HORIZONTAL_INSET: f64 = 14.0;
const ROW_SPACING: f64 = 12.0;
const ROW_DESCRIPTION_FONT_SIZE: f64 = 11.0;

/// Popup width on the appearance page.
const POPUP_WIDTH: f64 = 150.0;

/// Preview size on the appearance page.
const PREVIEW_WIDTH: f64 = 340.0;
const PREVIEW_HEIGHT: f64 = 230.0;

/// Welcome and done pages: icon size and top, gaps between the stacked items.
const ICON_SIZE: f64 = 112.0;
const ICON_TOP: f64 = 40.0;
const STACK_GAP: f64 = 16.0;
const CENTERED_TEXT_WIDTH: f64 = 560.0;
const LARGE_BUTTON_WIDTH: f64 = 180.0;
const HINT_FONT_SIZE: f64 = 11.0;

/// Done page tips: icon size and spacing.
const TIP_ICON_SIZE: f64 = 18.0;
const TIP_SPACING: f64 = 14.0;

pub(super) fn flipped_view(mtm: MainThreadMarker, frame: NSRect) -> Retained<FlippedView> {
    // SAFETY: FlippedView is an NSView subclass that is usable after init.
    let view: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
    view.setFrame(frame);
    view
}

/// Borderless box filled with `color`.
pub(super) fn filled_box(
    mtm: MainThreadMarker,
    frame: NSRect,
    radius: f64,
    color: &NSColor,
) -> Retained<NSBox> {
    let view = NSBox::initWithFrame(NSBox::alloc(mtm), frame);
    view.setBoxType(NSBoxType::Custom);
    view.setTitlePosition(NSTitlePosition::NoTitle);
    view.setBorderWidth(0.0);
    view.setCornerRadius(radius);
    view.setFillColor(color);
    view.setContentViewMargins(NSSize::new(0.0, 0.0));
    view
}

fn label(mtm: MainThreadMarker, text: &str, font: &NSFont) -> Retained<NSTextField> {
    let field = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    field.setFont(Some(font));
    field
}

/// Wrapping label sized to its text at `width`.
fn wrapping_label(
    mtm: MainThreadMarker,
    text: &str,
    font: &NSFont,
    width: f64,
) -> Retained<NSTextField> {
    let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    field.setFont(Some(font));
    field.setPreferredMaxLayoutWidth(width);
    field
}

/// Places `view` at (`x`, `y`) from the top left of `page`, `width` wide, using Auto Layout.
fn place(view: &NSView, page: &NSView, x: f64, y: f64, width: Option<f64>) {
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    page.addSubview(view);
    view.leadingAnchor()
        .constraintEqualToAnchor_constant(&page.leadingAnchor(), x)
        .setActive(true);
    view.topAnchor()
        .constraintEqualToAnchor_constant(&page.topAnchor(), y)
        .setActive(true);
    if let Some(width) = width {
        view.widthAnchor()
            .constraintEqualToConstant(width)
            .setActive(true);
    }
}

/// Places `view` centered horizontally at `y`.
fn place_centered(view: &NSView, page: &NSView, y: f64, width: Option<f64>) {
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    page.addSubview(view);
    view.centerXAnchor()
        .constraintEqualToAnchor(&page.centerXAnchor())
        .setActive(true);
    view.topAnchor()
        .constraintEqualToAnchor_constant(&page.topAnchor(), y)
        .setActive(true);
    if let Some(width) = width {
        view.widthAnchor()
            .constraintEqualToConstant(width)
            .setActive(true);
    }
}

fn header(page: &NSView, title: &str, message: &str) {
    let mtm = page.mtm();
    let width = WINDOW_WIDTH - PAGE_INSET * 2.0;
    let title = label(mtm, title, &NSFont::boldSystemFontOfSize(TITLE_FONT_SIZE));
    place(&title, page, PAGE_INSET, TITLE_TOP, None);
    let message = wrapping_label(
        mtm,
        message,
        &NSFont::systemFontOfSize(MESSAGE_FONT_SIZE),
        width,
    );
    message.setTextColor(Some(&NSColor::secondaryLabelColor()));
    message.setTranslatesAutoresizingMaskIntoConstraints(false);
    page.addSubview(&message);
    for constraint in [
        message
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&page.leadingAnchor(), PAGE_INSET),
        message
            .topAnchor()
            .constraintEqualToAnchor_constant(&title.bottomAnchor(), MESSAGE_GAP),
        message.widthAnchor().constraintEqualToConstant(width),
    ] {
        constraint.setActive(true);
    }
}

struct Row {
    title: String,
    description: Option<Retained<NSTextField>>,
    control: Retained<NSView>,
}

impl Row {
    fn new(
        mtm: MainThreadMarker,
        title: String,
        description: Option<&str>,
        control: Retained<NSView>,
    ) -> Self {
        let description = description.map(|text| description_label(mtm, text));
        Self {
            title,
            description,
            control,
        }
    }
}

fn description_label(mtm: MainThreadMarker, text: &str) -> Retained<NSTextField> {
    let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    field.setFont(Some(&NSFont::systemFontOfSize(ROW_DESCRIPTION_FONT_SIZE)));
    field.setTextColor(Some(&NSColor::secondaryLabelColor()));
    field
}

/// A section: optional heading above a rounded card of rows separated by lines, `width` wide.
fn section(
    mtm: MainThreadMarker,
    heading: Option<&str>,
    rows: Vec<Row>,
    width: f64,
) -> Retained<NSView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(HEADING_GAP);
    if let Some(heading) = heading {
        let heading = label(
            mtm,
            heading,
            &NSFont::boldSystemFontOfSize(HEADING_FONT_SIZE),
        );
        heading.setTextColor(Some(&NSColor::secondaryLabelColor()));
        stack.addArrangedSubview(&heading);
    }
    let card = filled_box(
        mtm,
        NSRect::ZERO,
        CARD_CORNER_RADIUS,
        &NSColor::labelColor().colorWithAlphaComponent(CARD_FILL_ALPHA),
    );
    card.setTranslatesAutoresizingMaskIntoConstraints(false);
    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setSpacing(0.0);
    list.setTranslatesAutoresizingMaskIntoConstraints(false);
    let count = rows.len();
    for (index, row) in rows.into_iter().enumerate() {
        let line = row_view(mtm, &row, width);
        list.addArrangedSubview(&line);
        line.widthAnchor()
            .constraintEqualToAnchor(&list.widthAnchor())
            .setActive(true);
        if index + 1 < count {
            let separator = NSBox::new(mtm);
            separator.setBoxType(NSBoxType::Separator);
            list.addArrangedSubview(&separator);
            separator
                .widthAnchor()
                .constraintEqualToAnchor_constant(&list.widthAnchor(), -ROW_HORIZONTAL_INSET * 2.0)
                .setActive(true);
        }
    }
    let inner = card.contentView().expect("NSBox has a content view");
    inner.addSubview(&list);
    stack.addArrangedSubview(&card);
    for constraint in [
        list.leadingAnchor()
            .constraintEqualToAnchor(&inner.leadingAnchor()),
        list.trailingAnchor()
            .constraintEqualToAnchor(&inner.trailingAnchor()),
        list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
        list.bottomAnchor()
            .constraintEqualToAnchor(&inner.bottomAnchor()),
        card.widthAnchor().constraintEqualToConstant(width),
    ] {
        constraint.setActive(true);
    }
    Retained::into_super(stack)
}

fn row_view(mtm: MainThreadMarker, row: &Row, width: f64) -> Retained<NSView> {
    let labels = NSStackView::new(mtm);
    labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    labels.setAlignment(NSLayoutAttribute::Leading);
    labels.setSpacing(2.0);
    labels.addArrangedSubview(&NSTextField::labelWithString(
        &NSString::from_str(&row.title),
        mtm,
    ));
    if let Some(description) = &row.description {
        // Set the wrap width up front, or the wrapped height comes out wrong.
        let control_width = row.control.fittingSize().width;
        description.setPreferredMaxLayoutWidth(
            width - ROW_HORIZONTAL_INSET * 2.0 - ROW_SPACING - control_width,
        );
        description.setContentCompressionResistancePriority_forOrientation(
            250.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        labels.addArrangedSubview(description);
    }
    labels.setContentCompressionResistancePriority_forOrientation(
        250.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    let line = NSView::new(mtm);
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    labels.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.control
        .setTranslatesAutoresizingMaskIntoConstraints(false);
    line.addSubview(&labels);
    line.addSubview(&row.control);
    for constraint in [
        line.heightAnchor()
            .constraintGreaterThanOrEqualToConstant(ROW_MIN_HEIGHT),
        labels
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&line.leadingAnchor(), ROW_HORIZONTAL_INSET),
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
            .constraintLessThanOrEqualToAnchor_constant(&row.control.leadingAnchor(), -ROW_SPACING),
        row.control
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&line.trailingAnchor(), -ROW_HORIZONTAL_INSET),
        row.control
            .centerYAnchor()
            .constraintEqualToAnchor(&line.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    line
}

/// Vertical stack of sections, placed at (`x`, `CONTENT_TOP`).
fn column(page: &NSView, sections: &[Retained<NSView>], x: f64) {
    let stack = NSStackView::new(page.mtm());
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(SECTION_SPACING);
    for section in sections {
        stack.addArrangedSubview(section);
    }
    place(&stack, page, x, CONTENT_TOP, None);
}

fn switch(
    mtm: MainThreadMarker,
    on: bool,
    target: &TourController,
    action: Sel,
) -> Retained<NSView> {
    let switch = NSSwitch::new(mtm);
    switch.setState(if on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    switch.set_target_action(target, action);
    Retained::into_super(Retained::into_super(switch))
}

fn popup(
    mtm: MainThreadMarker,
    titles: &[(String, isize)],
    selected: usize,
    target: &TourController,
    action: Sel,
) -> Retained<NSView> {
    let popup = NSPopUpButton::new(mtm);
    for (title, tag) in titles {
        popup.addItemWithTitle(&NSString::from_str(title));
        if let Some(item) = popup.lastItem() {
            item.setTag(*tag);
        }
    }
    popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
    popup.set_target_action(target, action);
    popup
        .widthAnchor()
        .constraintEqualToConstant(POPUP_WIDTH)
        .setActive(true);
    Retained::into_super(Retained::into_super(Retained::into_super(popup)))
}

fn large_button(
    mtm: MainThreadMarker,
    title: &str,
    target: &TourController,
    action: Sel,
) -> Retained<NSButton> {
    let button = button(mtm, title, target, action);
    button.setControlSize(NSControlSize::Large);
    button.setKeyEquivalent(&NSString::from_str("\r"));
    button
        .widthAnchor()
        .constraintGreaterThanOrEqualToConstant(LARGE_BUTTON_WIDTH)
        .setActive(true);
    button
}

fn app_icon(mtm: MainThreadMarker) -> Retained<NSImageView> {
    let image = objc2_app_kit::NSApplication::sharedApplication(mtm).applicationIconImage();
    let view = NSImageView::new(mtm);
    view.setImage(image.as_deref());
    view.widthAnchor()
        .constraintEqualToConstant(ICON_SIZE)
        .setActive(true);
    view.heightAnchor()
        .constraintEqualToConstant(ICON_SIZE)
        .setActive(true);
    view
}

/// Icon, title, message and the main button, stacked in the middle of the page.
fn centered_stack(page: &NSView, views: &[&NSView]) {
    let stack = NSStackView::new(page.mtm());
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::CenterX);
    stack.setSpacing(STACK_GAP);
    for view in views {
        stack.addArrangedSubview(view);
    }
    place_centered(&stack, page, ICON_TOP, None);
}

impl TourController {
    pub(super) fn welcome_page(&self, page: &NSView) {
        let mtm = self.mtm();
        let icon = app_icon(mtm);
        let title = label(
            mtm,
            &tr!("tour-welcome-title"),
            &NSFont::boldSystemFontOfSize(TITLE_FONT_SIZE + 4.0),
        );
        let message = wrapping_label(
            mtm,
            &tr!("tour-welcome-message"),
            &NSFont::systemFontOfSize(MESSAGE_FONT_SIZE + 1.0),
            CENTERED_TEXT_WIDTH,
        );
        message.setAlignment(NSTextAlignment::Center);
        message.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let start = large_button(mtm, &tr!("tour-start"), self, sel!(tourContinue:));
        let hint = label(
            mtm,
            &if self.ivars().first.get() {
                tr!("tour-welcome-hint")
            } else {
                tr!("tour-welcome-hint-later")
            },
            &NSFont::systemFontOfSize(HINT_FONT_SIZE),
        );
        hint.setTextColor(Some(&NSColor::tertiaryLabelColor()));
        centered_stack(page, &[&icon, &title, &message, &start, &hint]);
    }

    pub(super) fn import_page(&self, page: &NSView) {
        let mtm = self.mtm();
        header(page, &tr!("tour-import-title"), &tr!("tour-import-message"));
        let sources = crate::window::detect_sources();
        let x = (WINDOW_WIDTH - NARROW_WIDTH) / 2.0;
        if sources.is_empty() {
            let none = wrapping_label(
                mtm,
                &tr!("tour-import-none"),
                &NSFont::systemFontOfSize(MESSAGE_FONT_SIZE),
                NARROW_WIDTH,
            );
            none.setTextColor(Some(&NSColor::secondaryLabelColor()));
            place(&none, page, x, CONTENT_TOP, Some(NARROW_WIDTH));
            return;
        }
        let (card, radios) = self.source_card(&sources);

        let controls = NSStackView::new(mtm);
        controls.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        controls.setAlignment(NSLayoutAttribute::Leading);
        controls.setSpacing(12.0);
        controls.addArrangedSubview(&card);
        card.widthAnchor()
            .constraintEqualToConstant(NARROW_WIDTH)
            .setActive(true);

        // The destination only needs choosing when there are several spaces.
        let spaces = crate::space::all();
        let space_popup = (spaces.len() > 1).then(|| {
            let popup = NSPopUpButton::new(mtm);
            for space in &spaces {
                popup.addItemWithTitle(&NSString::from_str(&space.name));
            }
            let line = NSStackView::new(mtm);
            line.setSpacing(8.0);
            line.addArrangedSubview(&NSTextField::labelWithString(
                &NSString::from_str(&tr!("tour-import-space")),
                mtm,
            ));
            line.addArrangedSubview(&popup);
            controls.addArrangedSubview(&line);
            popup
        });

        let action_line = NSStackView::new(mtm);
        action_line.setSpacing(10.0);
        let import = button(mtm, &tr!("tour-import-button"), self, sel!(tourImport:));
        let spinner = NSProgressIndicator::new(mtm);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        spinner.setControlSize(NSControlSize::Small);
        spinner.setDisplayedWhenStopped(false);
        action_line.addArrangedSubview(&import);
        action_line.addArrangedSubview(&spinner);
        controls.addArrangedSubview(&action_line);

        let status = wrapping_label(
            mtm,
            "",
            &NSFont::systemFontOfSize(MESSAGE_FONT_SIZE - 1.0),
            NARROW_WIDTH,
        );
        status.setTextColor(Some(&NSColor::secondaryLabelColor()));
        status.setHidden(true);
        controls.addArrangedSubview(&status);
        let settings = button(
            mtm,
            &tr!("tour-import-open-settings"),
            self,
            sel!(tourOpenFullDiskAccess:),
        );
        settings.setHidden(true);
        controls.addArrangedSubview(&settings);
        place(&controls, page, x, CONTENT_TOP, None);

        let mut ui = self.ivars().import.borrow_mut();
        ui.sources = sources;
        ui.radios = radios;
        ui.space = space_popup;
        ui.button = Some(import);
        ui.spinner = Some(spinner);
        ui.status = Some(status);
        ui.settings = Some(settings);
    }

    /// The browsers as radio buttons in a card; the first is selected.
    fn source_card(
        &self,
        sources: &[noctis_storage::import::Source],
    ) -> (Retained<NSBox>, Vec<Retained<NSButton>>) {
        let mtm = self.mtm();
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(NSLayoutAttribute::Leading);
        list.setSpacing(10.0);
        list.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: 12.0,
            left: ROW_HORIZONTAL_INSET,
            bottom: 12.0,
            right: ROW_HORIZONTAL_INSET,
        });
        // Radio buttons with the same superview and action form a group (arrow keys, VoiceOver).
        let radios: Vec<Retained<NSButton>> = sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                // SAFETY: As for `cocoa::button`: weak target, action checked before sending.
                let radio = unsafe {
                    NSButton::radioButtonWithTitle_target_action(
                        &NSString::from_str(&crate::window::source_name(source)),
                        Some(self),
                        Some(sel!(tourImportSourceChanged:)),
                        mtm,
                    )
                };
                radio.setState(if index == 0 {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                list.addArrangedSubview(&radio);
                radio
            })
            .collect();
        let card = filled_box(
            mtm,
            NSRect::ZERO,
            CARD_CORNER_RADIUS,
            &NSColor::labelColor().colorWithAlphaComponent(CARD_FILL_ALPHA),
        );
        let inner = card.contentView().expect("NSBox has a content view");
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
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
        (card, radios)
    }

    /// Imports from the chosen browser; the work runs after the spinner has been drawn.
    pub(super) fn start_import(&self) {
        let (source, space) = {
            let ui = self.ivars().import.borrow();
            let index = ui
                .radios
                .iter()
                .position(|r| r.state() == NSControlStateValueOn)
                .unwrap_or(0);
            let Some(source) = ui.sources.get(index).cloned() else {
                return;
            };
            let spaces = crate::space::all();
            let space = ui
                .space
                .as_ref()
                .and_then(|p| usize::try_from(p.indexOfSelectedItem()).ok())
                .and_then(|i| spaces.get(i))
                .map_or_else(crate::space::first_id, |s| s.id.clone());
            if let Some(button) = &ui.button {
                button.setEnabled(false);
            }
            if let Some(spinner) = &ui.spinner {
                // SAFETY: The sender is unused and may be nil.
                unsafe { spinner.startAnimation(None) };
            }
            if let Some(status) = &ui.status {
                status.setStringValue(&NSString::from_str(&tr!("tour-import-importing")));
                status.setHidden(false);
            }
            if let Some(settings) = &ui.settings {
                settings.setHidden(true);
            }
            (source, space)
        };
        crate::agent::on_main(move || {
            let result = crate::window::import_everything(&source, &space);
            let Some(controller) = super::current() else {
                return;
            };
            let ui = controller.ivars().import.borrow();
            if let Some(spinner) = &ui.spinner {
                // SAFETY: The sender is unused and may be nil.
                unsafe { spinner.stopAnimation(None) };
            }
            if let Some(button) = &ui.button {
                button.setEnabled(true);
            }
            let (text, permission) = match result {
                Ok(summary) => (
                    tr!(
                        "tour-import-done",
                        browser = crate::window::source_name(&source),
                        summary = summary
                    ),
                    false,
                ),
                Err(failure) => (failure.message, failure.needs_permission),
            };
            if let Some(status) = &ui.status {
                status.setStringValue(&NSString::from_str(&text));
            }
            if let Some(settings) = &ui.settings {
                settings.setHidden(!permission);
            }
        });
    }

    pub(super) fn appearance_page(&self, page: &NSView) {
        let mtm = self.mtm();
        header(
            page,
            &tr!("tour-appearance-title"),
            &tr!("tour-appearance-message"),
        );
        let preview = preview::Preview::new(mtm, NSSize::new(PREVIEW_WIDTH, PREVIEW_HEIGHT));
        place(&preview.root, page, PAGE_INSET, CONTENT_TOP, None);
        preview
            .root
            .widthAnchor()
            .constraintEqualToConstant(PREVIEW_WIDTH)
            .setActive(true);
        preview
            .root
            .heightAnchor()
            .constraintEqualToConstant(PREVIEW_HEIGHT)
            .setActive(true);

        let width = WINDOW_WIDTH - PAGE_INSET * 2.0 - PREVIEW_WIDTH - COLUMN_GAP;
        let rows = self.appearance_rows();
        column(
            page,
            &[section(mtm, None, rows, width)],
            PAGE_INSET + PREVIEW_WIDTH + COLUMN_GAP,
        );
        self.ivars().preview.replace(Some(preview));
        self.refresh_preview();
    }

    /// Theme, space color, search engine, ad blocking and cookie consent rejection.
    fn appearance_rows(&self) -> Vec<Row> {
        let mtm = self.mtm();
        let theme = crate::window::Theme::load();
        let themes: Vec<(String, isize)> = crate::window::Theme::ALL
            .iter()
            .map(|t| (t.title(), t.tag()))
            .collect();
        let theme_index = crate::window::Theme::ALL
            .iter()
            .position(|t| *t == theme)
            .unwrap_or(0);
        let space = crate::space::get(&crate::space::first_id());
        let colors: Vec<(String, isize)> = crate::space::SpaceColor::ALL
            .iter()
            .map(|c| (c.title(), 0))
            .collect();
        let color_index = space
            .as_ref()
            .and_then(|s| {
                crate::space::SpaceColor::ALL
                    .iter()
                    .position(|c| *c == s.color)
            })
            .unwrap_or(0);
        let engine = crate::window::search_engine();
        let engines: Vec<(String, isize)> = noctis_core::SearchEngine::ALL
            .iter()
            .map(|e| (e.name().to_owned(), 0))
            .collect();
        let engine_index = noctis_core::SearchEngine::ALL
            .iter()
            .position(|e| *e == engine)
            .unwrap_or(0);
        let space_description = space
            .as_ref()
            .map(|s| tr!("tour-space-color-description", space = s.name.as_str()));
        vec![
            Row::new(
                mtm,
                tr!("tour-theme"),
                None,
                popup(mtm, &themes, theme_index, self, sel!(tourThemeChanged:)),
            ),
            Row::new(
                mtm,
                tr!("tour-space-color"),
                space_description.as_deref(),
                popup(
                    mtm,
                    &colors,
                    color_index,
                    self,
                    sel!(tourSpaceColorChanged:),
                ),
            ),
            Row::new(
                mtm,
                tr!("tour-search-engine"),
                None,
                popup(
                    mtm,
                    &engines,
                    engine_index,
                    self,
                    sel!(tourSearchEngineChanged:),
                ),
            ),
            Row::new(
                mtm,
                tr!("tour-blocking"),
                None,
                switch(
                    mtm,
                    crate::content_blocker::enabled(),
                    self,
                    sel!(tourBlockingChanged:),
                ),
            ),
            Row::new(
                mtm,
                tr!("tour-cookie-consent"),
                None,
                switch(
                    mtm,
                    crate::window::cookie_consent::enabled(),
                    self,
                    sel!(tourCookieConsentChanged:),
                ),
            ),
        ]
    }

    pub(super) fn refresh_preview(&self) {
        if let Some(preview) = self.ivars().preview.borrow().as_ref() {
            preview.refresh(self.mtm());
        }
    }

    pub(super) fn agents_page(&self, page: &NSView) {
        let mtm = self.mtm();
        header(page, &tr!("tour-agents-title"), &tr!("tour-agents-message"));
        let width = (WINDOW_WIDTH - PAGE_INSET * 2.0 - COLUMN_GAP) / 2.0;
        let mut statuses = Vec::new();
        let builtin: Vec<Row> = noctis_agent::adapter::AgentKind::ALL
            .iter()
            .map(|kind| {
                let status = NSTextField::labelWithString(
                    &NSString::from_str(&tr!("tour-agent-checking")),
                    mtm,
                );
                status.setTextColor(Some(&NSColor::secondaryLabelColor()));
                statuses.push(status.clone());
                Row {
                    title: kind.title().to_owned(),
                    description: None,
                    control: Retained::into_super(Retained::into_super(status)),
                }
            })
            .collect();
        self.ivars().agent_status.replace(statuses);
        let terminal = vec![Row::new(
            mtm,
            tr!("settings-use-terminal"),
            Some(&tr!("settings-use-terminal-description")),
            switch(
                mtm,
                crate::window::settings::terminal_enabled(),
                self,
                sel!(tourTerminalChanged:),
            ),
        )];
        column(
            page,
            &[
                section(mtm, Some(&tr!("tour-agents-builtin")), builtin, width),
                section(mtm, Some(&tr!("tour-development")), terminal, width),
            ],
            PAGE_INSET,
        );

        let mut clients = Vec::new();
        let external: Vec<Row> = Client::ALL
            .iter()
            .enumerate()
            .map(|(index, client)| {
                let description = description_label(mtm, "");
                let button = button(mtm, "", self, sel!(tourRegisterClient:));
                button.setTag(isize::try_from(index).unwrap_or(0));
                clients.push(ClientRow {
                    client: *client,
                    description: description.clone(),
                    button: button.clone(),
                });
                Row {
                    title: client.title().to_owned(),
                    description: Some(description),
                    control: Retained::into_super(Retained::into_super(button)),
                }
            })
            .collect();
        self.ivars().clients.replace(clients);
        self.refresh_clients();
        column(
            page,
            &[section(
                mtm,
                Some(&tr!("tour-agents-external")),
                external,
                width,
            )],
            PAGE_INSET + width + COLUMN_GAP,
        );
    }

    pub(super) fn show_agents_found(&self, found: &[bool]) {
        for (status, found) in self.ivars().agent_status.borrow().iter().zip(found) {
            let (text, color) = if *found {
                (tr!("tour-agent-found"), NSColor::systemGreenColor())
            } else {
                (tr!("tour-agent-missing"), NSColor::secondaryLabelColor())
            };
            status.setStringValue(&NSString::from_str(&text));
            status.setTextColor(Some(&color));
        }
    }

    /// Updates the external agent rows from their config files.
    fn refresh_clients(&self) {
        let bridge = crate::agent::bridge_path();
        for row in self.ivars().clients.borrow().iter() {
            let registered = client_config::registered(row.client)
                .is_some_and(|path| Some(&path) == bridge.as_ref());
            let location = row.client.location();
            let (description, title) = if registered {
                (
                    tr!("tour-agent-registered-description", file = location),
                    tr!("tour-agent-registered"),
                )
            } else {
                (
                    tr!("tour-agent-register-description", file = location),
                    tr!("tour-agent-register"),
                )
            };
            row.description
                .setStringValue(&NSString::from_str(&description));
            row.button.setTitle(&NSString::from_str(&title));
            row.button.setEnabled(!registered);
        }
    }

    pub(super) fn register_client_at(&self, index: isize) {
        let Some(client) = usize::try_from(index)
            .ok()
            .and_then(|i| Client::ALL.get(i).copied())
        else {
            return;
        };
        let result = client_config::register(client);
        self.refresh_clients();
        crate::window::agent_client_settings::refresh();
        if let Err(error) = result
            && let Some(window) = self.window()
        {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(&tr!(
                "agent-clients-change-failed",
                client = client.title()
            )));
            alert.setInformativeText(&NSString::from_str(&error));
            alert.beginSheetModalForWindow_completionHandler(&window, None);
        }
    }

    pub(super) fn done_page(&self, page: &NSView) {
        let mtm = self.mtm();
        let icon = app_icon(mtm);
        let title = label(
            mtm,
            &tr!("tour-done-title"),
            &NSFont::boldSystemFontOfSize(TITLE_FONT_SIZE + 4.0),
        );
        let message = label(
            mtm,
            &tr!("tour-done-message"),
            &NSFont::systemFontOfSize(MESSAGE_FONT_SIZE + 1.0),
        );
        message.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let tips = NSStackView::new(mtm);
        tips.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        tips.setAlignment(NSLayoutAttribute::Leading);
        tips.setSpacing(TIP_SPACING);
        for (symbol, text) in [
            ("command", tr!("tour-done-tip-tab")),
            ("square.stack", tr!("tour-done-tip-space")),
            ("gearshape", tr!("tour-done-tip-settings")),
        ] {
            let line = NSStackView::new(mtm);
            line.setSpacing(10.0);
            line.setAlignment(NSLayoutAttribute::Top);
            let image = NSImageView::new(mtm);
            image.setImage(symbol_image(symbol, "").as_deref());
            image.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
            image
                .widthAnchor()
                .constraintEqualToConstant(TIP_ICON_SIZE)
                .setActive(true);
            image
                .heightAnchor()
                .constraintEqualToConstant(TIP_ICON_SIZE)
                .setActive(true);
            line.addArrangedSubview(&image);
            line.addArrangedSubview(&wrapping_label(
                mtm,
                &text,
                &NSFont::systemFontOfSize(MESSAGE_FONT_SIZE),
                CENTERED_TEXT_WIDTH - TIP_ICON_SIZE - 10.0,
            ));
            tips.addArrangedSubview(&line);
        }
        let finish_title = if self.ivars().first.get() {
            tr!("tour-done-start")
        } else {
            tr!("tour-close")
        };
        let finish = large_button(mtm, &finish_title, self, sel!(tourEnd:));
        centered_stack(page, &[&icon, &title, &message, &tips, &finish]);
    }
}
