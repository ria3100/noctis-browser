// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A window for development that lays out every part in every state, and the scale's colors,
//! text sizes, spacing and corner radii, in the dark and the light theme side by side. It is
//! opened with `NOCTIS_DEBUG_DESIGN=1` and never shown otherwise, so its text is not localized.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSBox,
    NSBoxType, NSButton, NSColor, NSFont, NSFontWeightSemibold, NSLayoutAttribute, NSScrollView,
    NSStackView, NSStackViewDistribution, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectBlendingMode, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSSize, NSString};

use super::button::{self, Kind};
use super::icon_button::{self, IconButton};
use super::tokens::{color, fill, motion, radius, spacing, text};
use super::{field, form, help_button, list_row, reveal, row, symbol_image};

const ENV: &str = "NOCTIS_DEBUG_DESIGN";
const WINDOW_SIZE: NSSize = NSSize::new(1360.0, 900.0);
/// Width of the first column, which names the row.
const LABEL_WIDTH: f64 = 96.0;
/// Width of each state's column.
const STATE_WIDTH: f64 = 100.0;
const SWATCH_SIZE: NSSize = NSSize::new(72.0, 28.0);
const ROW_WIDTH: f64 = 280.0;
const ROW_HEIGHT: f64 = 32.0;
const FIELD_WIDTH: f64 = 92.0;
/// Width of the focus ring drawn around a part shown as focused.
const FOCUS_RING_WIDTH: f64 = 3.0;
/// Width of the form example and of its multi-line field.
const FORM_WIDTH: f64 = 600.0;
const MULTILINE_WIDTH: f64 = 240.0;
const MULTILINE_HEIGHT: f64 = 60.0;
/// Width of the large search field and the list rows below it.
const LARGE_WIDTH: f64 = 480.0;

define_class!(
    /// Receives the parts' actions, which do nothing here.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisGalleryTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(galleryNoop:))]
        fn noop(&self, _sender: Option<&AnyObject>) {}
    }
);

thread_local! {
    static OPEN: RefCell<Option<(Retained<NSWindow>, Retained<Target>)>> = const { RefCell::new(None) };
}

/// Opens the window when `NOCTIS_DEBUG_DESIGN` is set.
pub(crate) fn show_if_requested(mtm: MainThreadMarker) {
    if std::env::var_os(ENV).is_none() {
        return;
    }
    // SAFETY: Calls NSObject's `init`.
    let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
    let window = super::make_panel_window(
        mtm,
        WINDOW_SIZE,
        NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Resizable
            | NSWindowStyleMask::Miniaturizable,
        "Design System",
    );
    // SAFETY: Reads AppKit-defined constants.
    let (dark, light) = unsafe { (NSAppearanceNameDarkAqua, NSAppearanceNameAqua) };
    let columns: Vec<Retained<NSView>> = [(dark, "Dark"), (light, "Light")]
        .into_iter()
        .map(|(name, title)| theme_column(mtm, &target, name, title))
        .collect();
    let both = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Horizontal,
        0.0,
        &columns,
    );
    both.setDistribution(NSStackViewDistribution::FillEqually);
    both.setAlignment(NSLayoutAttribute::Top);
    // SAFETY: Calls NSView's `init`.
    let document: Retained<super::FlippedView> =
        unsafe { msg_send![super::FlippedView::alloc(mtm), init] };
    document.addSubview(&both);
    both.setTranslatesAutoresizingMaskIntoConstraints(false);
    for (a, b) in [
        (both.leadingAnchor(), document.leadingAnchor()),
        (both.trailingAnchor(), document.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    for (a, b) in [
        (both.topAnchor(), document.topAnchor()),
        (both.bottomAnchor(), document.bottomAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    let scroll = NSScrollView::new(mtm);
    scroll.setHasVerticalScroller(true);
    scroll.setDocumentView(Some(&document));
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document
        .widthAnchor()
        .constraintEqualToAnchor(&scroll.contentView().widthAnchor())
        .setActive(true);
    window.setContentView(Some(&scroll));
    window.center();
    window.orderFrontRegardless();
    OPEN.with(|open| open.replace(Some((window, target))));
}

/// One theme's half: every section, under `name`'s appearance.
fn theme_column(
    mtm: MainThreadMarker,
    target: &Target,
    name: &objc2_app_kit::NSAppearanceName,
    title: &str,
) -> Retained<NSView> {
    let sections = [
        heading(mtm, "Design System", text::TITLE),
        caption(mtm, title),
        heading(mtm, "Parts", text::HEADING),
        states_table(mtm, target),
        heading(mtm, "Form", text::HEADING),
        form_parts(mtm, target),
        heading(mtm, "Large search field and list rows", text::HEADING),
        large_parts(mtm, target),
        heading(mtm, "Rows", text::HEADING),
        rows(mtm),
        heading(mtm, "Floating surface", text::HEADING),
        floating(mtm),
        heading(mtm, "Colors", text::HEADING),
        colors(mtm),
        heading(mtm, "Text", text::HEADING),
        text_sizes(mtm),
        heading(mtm, "Spacing", text::HEADING),
        spacing_steps(mtm),
        heading(mtm, "Corner radius", text::HEADING),
        radius_steps(mtm),
        heading(mtm, "Motion", text::HEADING),
        caption(
            mtm,
            &format!(
                "Short {}s: color changes, showing and hiding. Standard {}s: panels opening and \
                 moving. None with Reduce Motion.",
                motion::SHORT,
                motion::STANDARD
            ),
        ),
    ];
    let column = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::MEDIUM,
        &sections,
    );
    column.setAlignment(NSLayoutAttribute::Leading);
    column.setEdgeInsets(NSEdgeInsets {
        top: spacing::SECTION,
        left: spacing::SECTION,
        bottom: spacing::SECTION,
        right: spacing::SECTION,
    });
    let page = backed(mtm, &column, &color::page(), 0.0, 0.0);
    page.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    page
}

/// `view` on a background of `fill`, rounded by `corner`, with a border `border` wide; the
/// view decides the size.
fn backed(
    mtm: MainThreadMarker,
    view: &NSView,
    fill_color: &NSColor,
    corner: f64,
    border: f64,
) -> Retained<NSView> {
    let background = NSBox::new(mtm);
    background.setBoxType(NSBoxType::Custom);
    background.setTitlePosition(NSTitlePosition::NoTitle);
    background.setBorderWidth(border);
    background.setBorderColor(&fill::border());
    background.setCornerRadius(corner);
    background.setFillColor(fill_color);
    let holder = NSView::new(mtm);
    for part in [&*background, view] {
        part.setTranslatesAutoresizingMaskIntoConstraints(false);
        holder.addSubview(part);
        for (a, b) in [
            (part.leadingAnchor(), holder.leadingAnchor()),
            (part.trailingAnchor(), holder.trailingAnchor()),
        ] {
            a.constraintEqualToAnchor(&b).setActive(true);
        }
        for (a, b) in [
            (part.topAnchor(), holder.topAnchor()),
            (part.bottomAnchor(), holder.bottomAnchor()),
        ] {
            a.constraintEqualToAnchor(&b).setActive(true);
        }
    }
    holder
}

fn stack(
    mtm: MainThreadMarker,
    orientation: NSUserInterfaceLayoutOrientation,
    gap: f64,
    views: &[Retained<NSView>],
) -> Retained<NSStackView> {
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(views), mtm);
    stack.setOrientation(orientation);
    stack.setSpacing(gap);
    stack
}

fn label(mtm: MainThreadMarker, value: &str, font: &NSFont, tint: &NSColor) -> Retained<NSView> {
    let label = NSTextField::labelWithString(&NSString::from_str(value), mtm);
    label.setFont(Some(font));
    label.setTextColor(Some(tint));
    Retained::into_super(Retained::into_super(label))
}

fn heading(mtm: MainThreadMarker, value: &str, size: f64) -> Retained<NSView> {
    // SAFETY: Reads an AppKit-defined constant.
    let weight = unsafe { NSFontWeightSemibold };
    label(
        mtm,
        value,
        &NSFont::systemFontOfSize_weight(size, weight),
        &color::text(),
    )
}

fn caption(mtm: MainThreadMarker, value: &str) -> Retained<NSView> {
    Retained::into_super(Retained::into_super(super::caption_label(mtm, value)))
}

/// A fixed-size cell of a table, with `view` at its leading edge.
fn cell(mtm: MainThreadMarker, view: &NSView, width: f64) -> Retained<NSView> {
    let cell = NSView::new(mtm);
    cell.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    cell.addSubview(view);
    for constraint in [
        cell.widthAnchor().constraintEqualToConstant(width),
        cell.heightAnchor()
            .constraintEqualToAnchor_constant(&view.heightAnchor(), spacing::STANDARD * 2.0),
        view.leadingAnchor()
            .constraintEqualToAnchor_constant(&cell.leadingAnchor(), FOCUS_RING_WIDTH),
        view.centerYAnchor()
            .constraintEqualToAnchor(&cell.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    cell
}

/// Draws a focus ring around `view` (only the first responder shows a real one).
fn focus_mark(mtm: MainThreadMarker, view: &NSView, corner: f64) -> Retained<NSView> {
    let ring = NSBox::new(mtm);
    ring.setBoxType(NSBoxType::Custom);
    ring.setTitlePosition(NSTitlePosition::NoTitle);
    ring.setBorderWidth(FOCUS_RING_WIDTH);
    ring.setBorderColor(&NSColor::keyboardFocusIndicatorColor());
    ring.setCornerRadius(corner + FOCUS_RING_WIDTH);
    ring.setTranslatesAutoresizingMaskIntoConstraints(false);
    let holder = NSView::new(mtm);
    holder.addSubview(&ring);
    holder.addSubview(view);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        ring.leadingAnchor()
            .constraintEqualToAnchor_constant(&view.leadingAnchor(), -FOCUS_RING_WIDTH),
        ring.trailingAnchor()
            .constraintEqualToAnchor_constant(&view.trailingAnchor(), FOCUS_RING_WIDTH),
        ring.topAnchor()
            .constraintEqualToAnchor_constant(&view.topAnchor(), -FOCUS_RING_WIDTH),
        ring.bottomAnchor()
            .constraintEqualToAnchor_constant(&view.bottomAnchor(), FOCUS_RING_WIDTH),
        view.leadingAnchor()
            .constraintEqualToAnchor(&holder.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&holder.trailingAnchor()),
        view.topAnchor()
            .constraintEqualToAnchor(&holder.topAnchor()),
        view.bottomAnchor()
            .constraintEqualToAnchor(&holder.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    holder
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Normal,
    Hovered,
    Pressed,
    Focused,
    Disabled,
}

const STATES: [(Shown, &str); 5] = [
    (Shown::Normal, "Normal"),
    (Shown::Hovered, "Pointer"),
    (Shown::Pressed, "Pressed"),
    (Shown::Focused, "Focus"),
    (Shown::Disabled, "Disabled"),
];

/// Builds one part shown in a state, and its corner radius for the focus ring.
type MakePart<'a> = &'a dyn Fn(Shown) -> (Retained<NSView>, f64);

/// Every part in every state: a row per part, a column per state.
#[expect(clippy::too_many_lines, reason = "one flat table of parts")]
fn states_table(mtm: MainThreadMarker, target: &Target) -> Retained<NSView> {
    let action = sel!(galleryNoop:);
    let header: Vec<Retained<NSView>> = std::iter::once(cell(mtm, &caption(mtm, ""), LABEL_WIDTH))
        .chain(
            STATES
                .iter()
                .map(|(_, name)| cell(mtm, &caption(mtm, name), STATE_WIDTH)),
        )
        .collect();
    let mut lines = vec![Retained::into_super(stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Horizontal,
        0.0,
        &header,
    ))];
    let parts: [(&str, MakePart<'_>); 9] = [
        ("Primary", &|shown| {
            text_button(mtm, target, Kind::Primary, "Save", shown)
        }),
        ("Normal", &|shown| {
            text_button(mtm, target, Kind::Normal, "Cancel", shown)
        }),
        ("Destructive", &|shown| {
            text_button(mtm, target, Kind::Destructive, "Delete", shown)
        }),
        ("Icon", &|shown| {
            let button = IconButton::new(mtm, "Add", target, action);
            button.setImage(symbol_image("plus", "Add").as_deref());
            for side in [button.widthAnchor(), button.heightAnchor()] {
                side.constraintEqualToConstant(icon_button::SIZE)
                    .setActive(true);
            }
            match shown {
                Shown::Hovered => button.show_hover(),
                Shown::Pressed => button.setHighlighted(true),
                Shown::Disabled => button.setEnabled(false),
                Shown::Normal | Shown::Focused => {}
            }
            (into_view(&button), radius::BUTTON)
        }),
        ("Icon, on", &|shown| {
            let button = IconButton::new(mtm, "Agent", target, action);
            button.setImage(symbol_image("bubble.left.and.text.bubble.right", "Agent").as_deref());
            for side in [button.widthAnchor(), button.heightAnchor()] {
                side.constraintEqualToConstant(icon_button::SIZE)
                    .setActive(true);
            }
            button.set_on(true);
            match shown {
                Shown::Hovered => button.show_hover(),
                Shown::Pressed => button.setHighlighted(true),
                Shown::Disabled => button.setEnabled(false),
                Shown::Normal | Shown::Focused => {}
            }
            (into_view(&button), radius::BUTTON)
        }),
        ("Input", &|shown| {
            let input = field::text_field(mtm, if shown == Shown::Pressed { "Text" } else { "" });
            input.setPlaceholderString(Some(&NSString::from_str("Name")));
            input.setEnabled(shown != Shown::Disabled);
            input
                .widthAnchor()
                .constraintEqualToConstant(FIELD_WIDTH)
                .setActive(true);
            (
                Retained::into_super(Retained::into_super(input)),
                radius::ROW,
            )
        }),
        ("Search", &|shown| {
            let search = field::search_field(mtm);
            search.setPlaceholderString(Some(&NSString::from_str("Find")));
            search.setEnabled(shown != Shown::Disabled);
            search
                .widthAnchor()
                .constraintEqualToConstant(FIELD_WIDTH)
                .setActive(true);
            (
                Retained::into_super(Retained::into_super(Retained::into_super(search))),
                radius::capsule(28.0),
            )
        }),
        ("Switch", &|shown| {
            let switch = form::switch(mtm, shown != Shown::Pressed, target, action);
            switch.setEnabled(shown != Shown::Disabled);
            let corner = radius::capsule(switch.fittingSize().height);
            (Retained::into_super(Retained::into_super(switch)), corner)
        }),
        ("Popup", &|shown| {
            let popup = form::popup(
                mtm,
                &[("Default", 0), ("Other", 1)],
                0,
                target,
                action,
                FIELD_WIDTH,
            );
            popup.setEnabled(shown != Shown::Disabled);
            (into_view(&popup), radius::BUTTON)
        }),
    ];
    for (name, make) in parts {
        let mut cells = vec![cell(mtm, &caption(mtm, name), LABEL_WIDTH)];
        for (shown, _) in STATES {
            let (view, corner) = make(shown);
            let view = if shown == Shown::Focused {
                focus_mark(mtm, &view, corner)
            } else {
                view
            };
            cells.push(cell(mtm, &view, STATE_WIDTH));
        }
        lines.push(Retained::into_super(stack(
            mtm,
            NSUserInterfaceLayoutOrientation::Horizontal,
            0.0,
            &cells,
        )));
    }
    let error = field::text_field(mtm, "my space!");
    field::set_error(&error, true);
    error
        .widthAnchor()
        .constraintEqualToConstant(FIELD_WIDTH * 2.0)
        .setActive(true);
    let reason = field::error_label(mtm);
    reason.setStringValue(&NSString::from_str("The key can't contain spaces or “!”."));
    lines.push(caption(
        mtm,
        "Switches and popups are the system's. An input with an error has a red border and \
         the reason below:",
    ));
    lines.push(Retained::into_super(stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::SMALL,
        &[
            Retained::into_super(Retained::into_super(error)),
            Retained::into_super(Retained::into_super(reason)),
        ],
    )));
    let table = stack(mtm, NSUserInterfaceLayoutOrientation::Vertical, 0.0, &lines);
    table.setAlignment(NSLayoutAttribute::Leading);
    Retained::into_super(table)
}

fn into_view(button: &NSButton) -> Retained<NSView> {
    Retained::into_super(Retained::into_super(button.retain()))
}

fn text_button(
    mtm: MainThreadMarker,
    target: &Target,
    kind: Kind,
    title: &str,
    shown: Shown,
) -> (Retained<NSView>, f64) {
    let control = button::button(mtm, kind, title, target, sel!(galleryNoop:));
    match shown {
        Shown::Hovered => button::show_hover(&control),
        Shown::Pressed => control.setHighlighted(true),
        Shown::Disabled => control.setEnabled(false),
        Shown::Normal | Shown::Focused => {}
    }
    (into_view(&control), radius::BUTTON)
}

/// A Settings group: a row with a "?" and a note, a row with a multi-line field, and rows whose
/// actions show only under the pointer or with the focus (the second shown as if pointed at).
fn form_parts(mtm: MainThreadMarker, target: &Target) -> Retained<NSView> {
    let action = sel!(galleryNoop:);
    let rows_width = FORM_WIDTH;
    let note = form::description_label(mtm, "A short note that matters stays on screen.");
    let help: Retained<NSView> =
        Retained::into_super(Retained::into_super(help_button::help_button(
            mtm,
            "About Setting",
            "Longer help moves behind the “?” button.",
        )));
    let switch: Retained<NSView> = Retained::into_super(Retained::into_super(form::switch(
        mtm, true, target, action,
    )));
    let setting = form::row_with_help(
        mtm,
        "Setting",
        Some(&help),
        Some(&note),
        &switch,
        rows_width,
        false,
    );
    let multiline = field::multiline_text_field(
        mtm,
        "A field that wraps its text over several lines when it is long.",
    );
    multiline
        .widthAnchor()
        .constraintEqualToConstant(MULTILINE_WIDTH)
        .setActive(true);
    multiline
        .heightAnchor()
        .constraintEqualToConstant(MULTILINE_HEIGHT)
        .setActive(true);
    let multiline: Retained<NSView> = Retained::into_super(Retained::into_super(multiline));
    let text = form::row_with_help(mtm, "Multi-line", None, None, &multiline, rows_width, false);
    let items: Vec<Retained<NSView>> = ["Item, actions hidden", "Item under the pointer"]
        .into_iter()
        .enumerate()
        .map(|(index, title)| {
            let actions = NSStackView::new(mtm);
            actions.setSpacing(spacing::STANDARD);
            for (kind, name) in [(Kind::Normal, "Edit"), (Kind::Destructive, "Delete…")] {
                actions.addArrangedSubview(&button::button(mtm, kind, name, target, action));
            }
            let line = form::row_with_help(mtm, title, None, None, &actions, rows_width, false);
            let line = reveal::reveal_row(mtm, &line, &actions);
            if index == 1 {
                reveal::show_actions(&line);
            }
            line
        })
        .collect();
    let rows: Vec<Retained<NSView>> = [setting, text].into_iter().chain(items).collect();
    let section = form::group(mtm, Some("Heading"), None, None, &rows);
    section
        .widthAnchor()
        .constraintEqualToConstant(FORM_WIDTH)
        .setActive(true);
    section
}

/// The large search field over list rows, the second shown as if pointed at.
fn large_parts(mtm: MainThreadMarker, target: &Target) -> Retained<NSView> {
    let search = field::large_search_field(mtm);
    search.setPlaceholderString(Some(&NSString::from_str("Search or enter an address")));
    search.setTranslatesAutoresizingMaskIntoConstraints(false);
    search
        .heightAnchor()
        .constraintEqualToConstant(field::LARGE_HEIGHT)
        .setActive(true);
    let mut views: Vec<Retained<NSView>> = vec![Retained::into_super(Retained::into_super(
        Retained::into_super(search),
    ))];
    for (index, (title, detail)) in [
        ("A closed page", "10:24"),
        ("Under the pointer", "Yesterday, 18:02"),
    ]
    .into_iter()
    .enumerate()
    {
        let icon = symbol_image("globe", "").unwrap_or_default();
        let line = list_row::list_row(mtm, &icon, title, detail, title, target, sel!(galleryNoop:));
        if index == 1 {
            list_row::show_hover(&line);
        }
        line.heightAnchor()
            .constraintEqualToConstant(list_row::HEIGHT)
            .setActive(true);
        views.push(Retained::into_super(Retained::into_super(line)));
    }
    let list = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::STANDARD,
        &views,
    );
    for view in &views {
        view.widthAnchor()
            .constraintEqualToConstant(LARGE_WIDTH)
            .setActive(true);
    }
    list.setEdgeInsets(NSEdgeInsets {
        top: spacing::LARGE,
        left: spacing::LARGE,
        bottom: spacing::LARGE,
        right: spacing::LARGE,
    });
    surface(mtm, &list, &color::page())
}

/// Sidebar rows on the window color: normal, under the pointer, selected, and selected with
/// the focus ring.
fn rows(mtm: MainThreadMarker) -> Retained<NSView> {
    let lines: Vec<Retained<NSView>> = [
        ("Normal", row::fill(false), false),
        ("Under the pointer", row::fill(true), false),
        ("Selected", row::selected_fill(false), false),
        ("Selected, focused", row::selected_fill(false), true),
    ]
    .into_iter()
    .map(|(title, background, focused)| {
        let icon = objc2_app_kit::NSImageView::new(mtm);
        icon.setImage(symbol_image("globe", "").as_deref());
        icon.setContentTintColor(Some(&color::secondary_text()));
        let content = stack(
            mtm,
            NSUserInterfaceLayoutOrientation::Horizontal,
            spacing::MEDIUM,
            &[
                Retained::into_super(Retained::into_super(icon)),
                label(
                    mtm,
                    title,
                    &NSFont::systemFontOfSize(text::SIDEBAR_ROW),
                    &color::text(),
                ),
            ],
        );
        content.setEdgeInsets(NSEdgeInsets {
            top: 0.0,
            left: spacing::MEDIUM,
            bottom: 0.0,
            right: spacing::MEDIUM,
        });
        let line = backed(mtm, &content, &background, radius::ROW, 0.0);
        line.setTranslatesAutoresizingMaskIntoConstraints(false);
        line.widthAnchor()
            .constraintEqualToConstant(ROW_WIDTH)
            .setActive(true);
        line.heightAnchor()
            .constraintEqualToConstant(ROW_HEIGHT)
            .setActive(true);
        if focused {
            focus_mark(mtm, &line, radius::ROW)
        } else {
            line
        }
    })
    .collect();
    let list = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::SMALL,
        &lines,
    );
    list.setEdgeInsets(NSEdgeInsets {
        top: spacing::STANDARD,
        left: spacing::STANDARD,
        bottom: spacing::STANDARD,
        right: spacing::STANDARD,
    });
    surface(mtm, &list, &color::window())
}

/// `view` on a rounded surface of `background`.
fn surface(mtm: MainThreadMarker, view: &NSView, background: &NSColor) -> Retained<NSView> {
    backed(mtm, view, background, radius::PANEL, 1.0)
}

/// A menu-like list on the floating material.
fn floating(mtm: MainThreadMarker) -> Retained<NSView> {
    let effect = NSVisualEffectView::new(mtm);
    effect.setMaterial(color::FLOATING);
    effect.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
    effect.setState(NSVisualEffectState::Active);
    super::round_corners(&effect, radius::PANEL);
    let items: Vec<Retained<NSView>> = [
        ("Open", false, color::text()),
        ("Rename", true, color::text()),
        ("Delete…", false, color::danger()),
    ]
    .into_iter()
    .map(|(title, selected, tint)| {
        let background = if selected {
            row::selected_fill(false)
        } else {
            row::fill(false)
        };
        let text = stack(
            mtm,
            NSUserInterfaceLayoutOrientation::Horizontal,
            0.0,
            &[label(
                mtm,
                title,
                &NSFont::systemFontOfSize(text::body()),
                &tint,
            )],
        );
        text.setEdgeInsets(NSEdgeInsets {
            top: spacing::SMALL,
            left: spacing::STANDARD,
            bottom: spacing::SMALL,
            right: spacing::STANDARD,
        });
        let item = backed(mtm, &text, &background, radius::BUTTON, 0.0);
        item.setTranslatesAutoresizingMaskIntoConstraints(false);
        item.widthAnchor()
            .constraintEqualToConstant(ROW_WIDTH - spacing::LARGE * 2.0)
            .setActive(true);
        item
    })
    .collect();
    let list = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::TIGHT,
        &items,
    );
    list.setEdgeInsets(NSEdgeInsets {
        top: spacing::STANDARD,
        left: spacing::STANDARD,
        bottom: spacing::STANDARD,
        right: spacing::STANDARD,
    });
    list.setTranslatesAutoresizingMaskIntoConstraints(false);
    effect.addSubview(&list);
    for (a, b) in [
        (list.leadingAnchor(), effect.leadingAnchor()),
        (list.trailingAnchor(), effect.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    for (a, b) in [
        (list.topAnchor(), effect.topAnchor()),
        (list.bottomAnchor(), effect.bottomAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    Retained::into_super(effect)
}

fn swatch(mtm: MainThreadMarker, background: &NSColor, name: &str, use_: &str) -> Retained<NSView> {
    let chip = NSBox::new(mtm);
    chip.setBoxType(NSBoxType::Custom);
    chip.setTitlePosition(NSTitlePosition::NoTitle);
    chip.setBorderWidth(1.0);
    chip.setBorderColor(&fill::border());
    chip.setCornerRadius(radius::BUTTON);
    chip.setFillColor(background);
    chip.setTranslatesAutoresizingMaskIntoConstraints(false);
    chip.widthAnchor()
        .constraintEqualToConstant(SWATCH_SIZE.width)
        .setActive(true);
    chip.heightAnchor()
        .constraintEqualToConstant(SWATCH_SIZE.height)
        .setActive(true);
    let views = [
        Retained::into_super(chip),
        label(
            mtm,
            name,
            &NSFont::systemFontOfSize(text::caption()),
            &color::text(),
        ),
        caption(mtm, use_),
    ];
    let item = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::TIGHT,
        &views,
    );
    item.setAlignment(NSLayoutAttribute::Leading);
    Retained::into_super(item)
}

fn swatch_line(mtm: MainThreadMarker, swatches: &[Retained<NSView>]) -> Retained<NSView> {
    let line = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Horizontal,
        spacing::LARGE,
        swatches,
    );
    line.setAlignment(NSLayoutAttribute::Top);
    Retained::into_super(line)
}

fn colors(mtm: MainThreadMarker) -> Retained<NSView> {
    let lines = [
        caption(mtm, "Text"),
        swatch_line(
            mtm,
            &[
                swatch(mtm, &color::text(), "Text", "Body, titles"),
                swatch(
                    mtm,
                    &color::secondary_text(),
                    "Secondary",
                    "Descriptions, icons",
                ),
                swatch(mtm, &color::tertiary_text(), "Tertiary", "Can go unread"),
            ],
        ),
        caption(mtm, "Surfaces"),
        swatch_line(
            mtm,
            &[
                swatch(mtm, &color::window(), "Window", "Sidebar, toolbar"),
                swatch(mtm, &color::page(), "Page", "Settings, new tab"),
            ],
        ),
        caption(mtm, "Fills"),
        swatch_line(
            mtm,
            &[
                swatch(mtm, &fill::color(fill::HOVER), "Hover", "Pointer, fields"),
                swatch(
                    mtm,
                    &fill::color(fill::SELECTED),
                    "Selected",
                    "Selected, pressed",
                ),
                swatch(mtm, &fill::color(fill::CARD), "Card", "Settings cards"),
                swatch(mtm, &fill::border(), "Border", "Borders, separators"),
            ],
        ),
        caption(mtm, "Meanings"),
        swatch_line(
            mtm,
            &[
                swatch(mtm, &color::accent(), "Accent", "On, focus, dots"),
                swatch(mtm, &color::danger(), "Danger", "Delete, errors"),
                swatch(mtm, &color::warning(), "Warning", "Needs a look"),
                swatch(mtm, &color::success(), "Success", "Done"),
            ],
        ),
    ];
    let list = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::STANDARD,
        &lines,
    );
    list.setAlignment(NSLayoutAttribute::Leading);
    Retained::into_super(list)
}

fn text_sizes(mtm: MainThreadMarker) -> Retained<NSView> {
    // SAFETY: Reads an AppKit-defined constant.
    let semibold = unsafe { NSFontWeightSemibold };
    let lines = [
        label(
            mtm,
            &format!("Title {} Semibold", text::TITLE),
            &NSFont::systemFontOfSize_weight(text::TITLE, semibold),
            &color::text(),
        ),
        label(
            mtm,
            &format!("Heading {} Semibold", text::HEADING),
            &NSFont::systemFontOfSize_weight(text::HEADING, semibold),
            &color::text(),
        ),
        label(
            mtm,
            &format!("Sidebar row {} Regular", text::SIDEBAR_ROW),
            &NSFont::systemFontOfSize(text::SIDEBAR_ROW),
            &color::text(),
        ),
        label(
            mtm,
            &format!("Subheading {} Semibold", text::body()),
            &NSFont::systemFontOfSize_weight(text::body(), semibold),
            &color::text(),
        ),
        label(
            mtm,
            &format!("Body {} Regular", text::body()),
            &NSFont::systemFontOfSize(text::body()),
            &color::text(),
        ),
        caption(mtm, &format!("Caption {} Regular", text::caption())),
        caption(
            mtm,
            "Up to three sizes on a screen. Set things apart by color first, then weight, then size.",
        ),
    ];
    let list = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::SMALL,
        &lines,
    );
    list.setAlignment(NSLayoutAttribute::Leading);
    Retained::into_super(list)
}

/// A bar `width` wide over its value and use.
fn step(mtm: MainThreadMarker, bar: &NSView, value: f64, use_: &str) -> Retained<NSView> {
    let views = [
        bar.retain(),
        caption(mtm, &format!("{value}")),
        caption(mtm, use_),
    ];
    let item = stack(
        mtm,
        NSUserInterfaceLayoutOrientation::Vertical,
        spacing::SMALL,
        &views,
    );
    item.setAlignment(NSLayoutAttribute::CenterX);
    Retained::into_super(item)
}

fn sized_box(
    mtm: MainThreadMarker,
    size: NSSize,
    corner: f64,
    background: &NSColor,
) -> Retained<NSView> {
    let shape = NSBox::new(mtm);
    shape.setBoxType(NSBoxType::Custom);
    shape.setTitlePosition(NSTitlePosition::NoTitle);
    shape.setBorderWidth(1.0);
    shape.setBorderColor(&fill::border());
    shape.setCornerRadius(corner);
    shape.setFillColor(background);
    shape.setTranslatesAutoresizingMaskIntoConstraints(false);
    shape
        .widthAnchor()
        .constraintEqualToConstant(size.width)
        .setActive(true);
    shape
        .heightAnchor()
        .constraintEqualToConstant(size.height)
        .setActive(true);
    Retained::into_super(shape)
}

fn spacing_steps(mtm: MainThreadMarker) -> Retained<NSView> {
    let steps: Vec<Retained<NSView>> = [
        (spacing::TIGHT, "Tight"),
        (spacing::SMALL, "Small"),
        (spacing::STANDARD, "Standard"),
        (spacing::MEDIUM, "Medium"),
        (spacing::LARGE, "Large"),
        (spacing::SECTION, "Section"),
    ]
    .into_iter()
    .map(|(value, use_)| {
        let bar = sized_box(
            mtm,
            NSSize::new(value, spacing::MEDIUM),
            0.0,
            &color::secondary_text(),
        );
        step(mtm, &bar, value, use_)
    })
    .collect();
    swatch_line(mtm, &steps)
}

fn radius_steps(mtm: MainThreadMarker) -> Retained<NSView> {
    let shape = NSSize::new(56.0, 40.0);
    let steps: Vec<Retained<NSView>> = [
        (radius::BUTTON, "Buttons"),
        (radius::ROW, "Rows, inputs"),
        (radius::PANEL, "Panels"),
        (radius::capsule(shape.height), "Capsule"),
    ]
    .into_iter()
    .map(|(value, use_)| {
        let bar = sized_box(mtm, shape, value, &fill::color(fill::HOVER));
        step(mtm, &bar, value, use_)
    })
    .collect();
    swatch_line(mtm, &steps)
}
