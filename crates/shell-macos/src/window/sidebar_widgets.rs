// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sidebar bottom widgets (agents, downloads, media, clock).
//!
//! Rounded cards stacked below the tab list. All but the clock appear only when they have
//! content. Visibility and order are set in "Appearance" settings or the widgets' context menu.
//! Hidden in icon-only compact mode and while the sidebar is hidden.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSBox, NSBoxType, NSButton, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSFontDescriptorSystemDesignMonospaced,
    NSFontDescriptorSystemDesignRounded, NSFontDescriptorSystemDesignSerif, NSFontWeight,
    NSFontWeightBold, NSFontWeightLight, NSFontWeightMedium, NSFontWeightRegular, NSImage,
    NSImageView, NSLayoutAttribute, NSLayoutConstraintOrientation, NSLineBreakMode, NSMenu,
    NSPopUpButton, NSStackView, NSTextAlignment, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSWorkspace,
};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSEdgeInsets, NSLocale, NSSize, NSString, NSTimer, NSURL,
    NSUserDefaults,
};
use serde_json::{Value, json};

use super::settings_window::{Pane, Row, Section};
use super::{TabId, WindowController};
use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::space::SpaceId;
use crate::ui::{secondary_symbol_button, symbol_image};
use crate::webkit::{is_muted, is_playing_audio, set_muted, tab_label};

const WIDGET_SPACING: f64 = 8.0;

/// Card corner radius and fill alpha (relative to the label color).
const WIDGET_CORNER_RADIUS: f64 = 10.0;
const WIDGET_FILL_ALPHA: f64 = 0.06;

const WIDGET_INSET: f64 = 10.0;
const WIDGET_ROW_SPACING: f64 = 6.0;

const WIDGET_TITLE_FONT_SIZE: f64 = 12.0;
const WIDGET_DETAIL_FONT_SIZE: f64 = 10.0;

const WIDGET_ICON_SIZE: f64 = 16.0;
const WIDGET_ICON_GAP: f64 = 8.0;

const WIDGET_MAX_ROWS: usize = 4;

/// Widgets are off for now: the sidebar gets an empty container and Settings has no widget section.
pub(super) const WIDGETS_ENABLED: bool = false;

/// Content refresh interval in seconds; also drives the clock and download progress.
const REFRESH_INTERVAL: f64 = 1.0;

/// Row button tag = card index × this + row index.
const ROW_TAG_STRIDE: isize = 1000;

const CLOCK_LINES: usize = 3;

const CLOCK_LINE_SPACING: f64 = 2.0;

const CLOCK_FORMAT_FIELD_WIDTH: f64 = 150.0;

const CLOCK_FONT_SIZES: [f64; 14] = [
    9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 28.0, 32.0, 40.0,
];

/// Date-format templates of the default clock lines (time, then date with weekday).
const CLOCK_DEFAULT_TEMPLATES: [&str; 2] = ["jmm", "MMMMdEEEE"];

/// NSUserDefaults key; value like "agents,-media,…", where a leading - hides the widget.
const DEFAULTS_WIDGETS: &str = "SidebarWidgets";

/// NSUserDefaults key; value is JSON.
const DEFAULTS_CLOCK: &str = "SidebarClock";

/// Resumes the paused media element in the page, or plays the first one.
const PLAY_SCRIPT: &str = "(() => { const media = [...document.querySelectorAll('video, audio')]; \
     const target = media.find((m) => m.paused && m.currentTime > 0) || media[0]; \
     if (target) { target.play().catch(() => {}); } })();";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WidgetKind {
    Agents,
    Downloads,
    Media,
    Clock,
}

impl WidgetKind {
    const ALL: [Self; 4] = [Self::Agents, Self::Downloads, Self::Media, Self::Clock];

    fn key(self) -> &'static str {
        match self {
            Self::Agents => "agents",
            Self::Downloads => "downloads",
            Self::Media => "media",
            Self::Clock => "clock",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Agents => tr!("sidebar-widget-agents"),
            Self::Downloads => tr!("sidebar-widget-downloads"),
            Self::Media => tr!("sidebar-widget-media"),
            Self::Clock => tr!("sidebar-widget-clock"),
        }
    }

    fn description(self) -> String {
        match self {
            Self::Agents => tr!("sidebar-widget-agents-description"),
            Self::Downloads => tr!("sidebar-widget-downloads-description"),
            Self::Media => tr!("sidebar-widget-media-description"),
            Self::Clock => tr!("sidebar-widget-clock-description"),
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    pub(crate) fn tag(self) -> isize {
        isize::try_from(self.index()).unwrap_or(0)
    }

    pub(crate) fn from_tag(tag: isize) -> Option<Self> {
        usize::try_from(tag)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }
}

/// Parses the saved order and visibility; unknown kinds are dropped, missing ones appended as visible.
fn parse_layout(saved: Option<&str>) -> Vec<(WidgetKind, bool)> {
    let mut layout: Vec<(WidgetKind, bool)> = Vec::new();
    for item in saved.unwrap_or_default().split(',') {
        let item = item.trim();
        let (key, on) = match item.strip_prefix('-') {
            Some(key) => (key, false),
            None => (item, true),
        };
        if let Some(kind) = WidgetKind::ALL.into_iter().find(|k| k.key() == key)
            && !layout.iter().any(|(k, _)| *k == kind)
        {
            layout.push((kind, on));
        }
    }
    for kind in WidgetKind::ALL {
        if !layout.iter().any(|(k, _)| *k == kind) {
            layout.push((kind, true));
        }
    }
    layout
}

fn format_layout(layout: &[(WidgetKind, bool)]) -> String {
    layout
        .iter()
        .map(|(kind, on)| {
            if *on {
                kind.key().to_owned()
            } else {
                format!("-{}", kind.key())
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn move_in_layout(layout: &mut [(WidgetKind, bool)], kind: WidgetKind, up: bool) {
    let Some(index) = layout.iter().position(|(k, _)| *k == kind) else {
        return;
    };
    let other = if up {
        index.checked_sub(1)
    } else {
        Some(index + 1).filter(|i| *i < layout.len())
    };
    if let Some(other) = other {
        layout.swap(index, other);
    }
}

thread_local! {
    /// Cached so it is not reread every second; replaced on change.
    static LAYOUT: RefCell<Option<Vec<(WidgetKind, bool)>>> = const { RefCell::new(None) };
    /// Cached clock style; its change count tells each window's clock whether to rebuild.
    static CLOCK: RefCell<Option<ClockStyle>> = const { RefCell::new(None) };
    static CLOCK_VERSION: Cell<u64> = const { Cell::new(0) };
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
}

pub(crate) fn widget_layout() -> Vec<(WidgetKind, bool)> {
    LAYOUT.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                let saved = NSUserDefaults::standardUserDefaults()
                    .stringForKey(&NSString::from_str(DEFAULTS_WIDGETS))
                    .map(|s| s.to_string());
                parse_layout(saved.as_deref())
            })
            .clone()
    })
}

fn save_layout(layout: Vec<(WidgetKind, bool)>) {
    // SAFETY: Only stores an NSString value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&format_layout(&layout))),
            &NSString::from_str(DEFAULTS_WIDGETS),
        );
    }
    LAYOUT.with(|cell| *cell.borrow_mut() = Some(layout));
    widgets_changed();
}

pub(crate) fn set_widget_enabled(kind: WidgetKind, on: bool) {
    let mut layout = widget_layout();
    if let Some(entry) = layout.iter_mut().find(|(k, _)| *k == kind) {
        entry.1 = on;
    }
    save_layout(layout);
}

pub(crate) fn toggle_widget(kind: WidgetKind) {
    let on = widget_layout().iter().any(|(k, on)| *k == kind && *on);
    set_widget_enabled(kind, !on);
}

/// Moves `kind` to `index` in the sidebar order.
pub(crate) fn move_widget_to(kind: WidgetKind, index: usize) {
    let mut layout = widget_layout();
    if let Some(from) = layout.iter().position(|(k, _)| *k == kind) {
        let entry = layout.remove(from);
        layout.insert(index.min(layout.len()), entry);
        save_layout(layout);
    }
}

pub(crate) fn move_widget(kind: WidgetKind, up: bool) {
    let mut layout = widget_layout();
    move_in_layout(&mut layout, kind, up);
    save_layout(layout);
}

fn widgets_changed() {
    for controller in super::all_controllers() {
        controller.arrange_sidebar_widgets();
        controller.refresh_sidebar_widgets();
        controller.refresh_settings_pane(Pane::Appearance);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClockWeight {
    Light,
    Regular,
    Medium,
    Bold,
}

impl ClockWeight {
    const ALL: [Self; 4] = [Self::Light, Self::Regular, Self::Medium, Self::Bold];

    fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Regular => "regular",
            Self::Medium => "medium",
            Self::Bold => "bold",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Light => tr!("sidebar-clock-weight-light"),
            Self::Regular => tr!("sidebar-clock-weight-regular"),
            Self::Medium => tr!("sidebar-clock-weight-medium"),
            Self::Bold => tr!("sidebar-clock-weight-bold"),
        }
    }

    fn font_weight(self) -> NSFontWeight {
        // SAFETY: Only reads constants defined by AppKit.
        unsafe {
            match self {
                Self::Light => NSFontWeightLight,
                Self::Regular => NSFontWeightRegular,
                Self::Medium => NSFontWeightMedium,
                Self::Bold => NSFontWeightBold,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClockDesign {
    Default,
    Rounded,
    Monospaced,
    Serif,
}

impl ClockDesign {
    const ALL: [Self; 4] = [Self::Default, Self::Rounded, Self::Monospaced, Self::Serif];

    fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Rounded => "rounded",
            Self::Monospaced => "monospaced",
            Self::Serif => "serif",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Default => tr!("sidebar-clock-design-default"),
            Self::Rounded => tr!("sidebar-clock-design-rounded"),
            Self::Monospaced => tr!("sidebar-clock-design-monospaced"),
            Self::Serif => tr!("sidebar-clock-design-serif"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClockAlignment {
    Leading,
    Center,
}

impl ClockAlignment {
    const ALL: [Self; 2] = [Self::Leading, Self::Center];

    fn key(self) -> &'static str {
        match self {
            Self::Leading => "leading",
            Self::Center => "center",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Leading => tr!("sidebar-clock-alignment-leading"),
            Self::Center => tr!("sidebar-clock-alignment-center"),
        }
    }
}

/// Hidden when the format is empty.
#[derive(Clone, PartialEq, Debug)]
struct ClockLine {
    /// NSDateFormatter dateFormat, e.g. H:mm.
    format: String,
    size: f64,
    weight: ClockWeight,
}

#[derive(Clone, PartialEq, Debug)]
struct ClockStyle {
    lines: [ClockLine; CLOCK_LINES],
    design: ClockDesign,
    alignment: ClockAlignment,
}

impl Default for ClockStyle {
    fn default() -> Self {
        let [time, date] = CLOCK_DEFAULT_TEMPLATES.map(clock_format_from_template);
        Self {
            lines: [
                ClockLine {
                    format: time,
                    size: 22.0,
                    weight: ClockWeight::Medium,
                },
                ClockLine {
                    format: date,
                    size: 11.0,
                    weight: ClockWeight::Regular,
                },
                ClockLine {
                    format: String::new(),
                    size: 11.0,
                    weight: ClockWeight::Regular,
                },
            ],
            design: ClockDesign::Default,
            alignment: ClockAlignment::Leading,
        }
    }
}

impl ClockStyle {
    fn from_json(value: &Value) -> Self {
        let mut style = Self::default();
        let key_of = |v: &Value, name: &str| v.get(name).and_then(Value::as_str).map(str::to_owned);
        if let Some(design) = key_of(value, "design")
            && let Some(found) = ClockDesign::ALL.into_iter().find(|d| d.key() == design)
        {
            style.design = found;
        }
        if let Some(alignment) = key_of(value, "alignment")
            && let Some(found) = ClockAlignment::ALL
                .into_iter()
                .find(|a| a.key() == alignment)
        {
            style.alignment = found;
        }
        if let Some(lines) = value.get("lines").and_then(Value::as_array) {
            for (line, saved) in style.lines.iter_mut().zip(lines) {
                if let Some(format) = key_of(saved, "format") {
                    line.format = format;
                }
                if let Some(size) = saved.get("size").and_then(Value::as_f64) {
                    line.size = size.clamp(CLOCK_FONT_SIZES[0], CLOCK_FONT_SIZES[13]);
                }
                if let Some(weight) = key_of(saved, "weight")
                    && let Some(found) = ClockWeight::ALL.into_iter().find(|w| w.key() == weight)
                {
                    line.weight = found;
                }
            }
        }
        style
    }

    fn to_json(&self) -> Value {
        json!({
            "design": self.design.key(),
            "alignment": self.alignment.key(),
            "lines": self.lines.iter().map(|line| json!({
                "format": line.format,
                "size": line.size,
                "weight": line.weight.key(),
            })).collect::<Vec<_>>(),
        })
    }

    fn font(&self, line: &ClockLine) -> Retained<NSFont> {
        let base = NSFont::systemFontOfSize_weight(line.size, line.weight.font_weight());
        // SAFETY: Only reads constants defined by AppKit.
        let design = unsafe {
            match self.design {
                ClockDesign::Default => return base,
                ClockDesign::Rounded => NSFontDescriptorSystemDesignRounded,
                ClockDesign::Monospaced => NSFontDescriptorSystemDesignMonospaced,
                ClockDesign::Serif => NSFontDescriptorSystemDesignSerif,
            }
        };
        base.fontDescriptor()
            .fontDescriptorWithDesign(design)
            .and_then(|descriptor| NSFont::fontWithDescriptor_size(&descriptor, line.size))
            .unwrap_or(base)
    }
}

/// The UI language's locale, so weekday and month names match the UI.
pub(super) fn clock_locale() -> Retained<NSLocale> {
    let identifier = crate::i18n::language().replace('-', "_");
    NSLocale::localeWithLocaleIdentifier(&NSString::from_str(&identifier))
}

fn clock_format_from_template(template: &str) -> String {
    NSDateFormatter::dateFormatFromTemplate_options_locale(
        &NSString::from_str(template),
        0,
        Some(&clock_locale()),
    )
    .map_or_else(|| template.to_owned(), |format| format.to_string())
}

fn clock_style() -> ClockStyle {
    CLOCK.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                NSUserDefaults::standardUserDefaults()
                    .stringForKey(&NSString::from_str(DEFAULTS_CLOCK))
                    .and_then(|s| serde_json::from_str::<Value>(&s.to_string()).ok())
                    .map_or_default(|v| ClockStyle::from_json(&v))
            })
            .clone()
    })
}

fn update_clock(change: impl FnOnce(&mut ClockStyle)) {
    let mut style = clock_style();
    change(&mut style);
    // SAFETY: Only stores an NSString value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&style.to_json().to_string())),
            &NSString::from_str(DEFAULTS_CLOCK),
        );
    }
    CLOCK.with(|cell| *cell.borrow_mut() = Some(style));
    CLOCK_VERSION.with(|v| v.set(v.get() + 1));
    widgets_changed();
}

pub(crate) fn set_clock_format(line: isize, format: &str) {
    if let Some(line) = usize::try_from(line).ok().filter(|l| *l < CLOCK_LINES) {
        update_clock(|style| format.trim().clone_into(&mut style.lines[line].format));
    }
}

pub(crate) fn set_clock_size(line: isize, index: isize) {
    let size = usize::try_from(index)
        .ok()
        .and_then(|i| CLOCK_FONT_SIZES.get(i).copied());
    if let (Some(line), Some(size)) = (
        usize::try_from(line).ok().filter(|l| *l < CLOCK_LINES),
        size,
    ) {
        update_clock(|style| style.lines[line].size = size);
    }
}

pub(crate) fn set_clock_weight(line: isize, index: isize) {
    let weight = usize::try_from(index)
        .ok()
        .and_then(|i| ClockWeight::ALL.get(i).copied());
    if let (Some(line), Some(weight)) = (
        usize::try_from(line).ok().filter(|l| *l < CLOCK_LINES),
        weight,
    ) {
        update_clock(|style| style.lines[line].weight = weight);
    }
}

pub(crate) fn set_clock_design(index: isize) {
    if let Some(design) = usize::try_from(index)
        .ok()
        .and_then(|i| ClockDesign::ALL.get(i).copied())
    {
        update_clock(|style| style.design = design);
    }
}

pub(crate) fn set_clock_alignment(index: isize) {
    if let Some(alignment) = usize::try_from(index)
        .ok()
        .and_then(|i| ClockAlignment::ALL.get(i).copied())
    {
        update_clock(|style| style.alignment = alignment);
    }
}

#[derive(Clone, PartialEq, Debug)]
enum RowTarget {
    Tab(TabId),
    /// Switches to the tab and opens its agent column (when awaiting confirmation).
    TabChat(TabId),
    SpaceTerminal {
        space: SpaceId,
        index: usize,
    },
    OpenFile(PathBuf),
    Downloads,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Normal,
    Attention,
}

struct Entry {
    icon: Option<Retained<NSImage>>,
    title: String,
    detail: String,
    tone: Tone,
    target: RowTarget,
    /// For media tabs: the tab (shows play/pause and mute buttons), whether it is playing, and whether it is muted.
    media: Option<(TabId, bool, bool)>,
}

impl Entry {
    fn signature(&self) -> String {
        format!(
            "{}\u{1}{}\u{1}{:?}\u{1}{:?}\u{1}{:?}",
            self.title, self.detail, self.tone, self.target, self.media
        )
    }
}

struct Card {
    kind: WidgetKind,
    view: Retained<NSBox>,
    list: Retained<NSStackView>,
    /// Summary of the current content; unchanged means no rebuild.
    signature: RefCell<String>,
    targets: RefCell<Vec<RowTarget>>,
}

pub(crate) struct SidebarWidgets {
    stack: Retained<NSStackView>,
    /// Same order as `WidgetKind::ALL`.
    cards: Vec<Card>,
    clock: RefCell<Vec<(Retained<NSTextField>, Retained<NSDateFormatter>)>>,
    clock_version: Cell<Option<u64>>,
    /// Tabs paused from the widget, kept visible after the sound stops so they can be resumed.
    paused: RefCell<Vec<TabId>>,
}

fn start_timer() {
    TIMER.with(|cell| {
        if cell.borrow().is_some() {
            return;
        }
        let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
            for controller in super::all_controllers() {
                controller.refresh_sidebar_widgets();
            }
        });
        // SAFETY: The block runs on the main thread's run loop and the timer lives until exit.
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(REFRESH_INTERVAL, true, &block)
        };
        *cell.borrow_mut() = Some(timer);
    });
}

fn small_label(
    mtm: MainThreadMarker,
    text: &str,
    font: &NSFont,
    color: &NSColor,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(font));
    label.setTextColor(Some(color));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}

impl WindowController {
    /// Creates the widget container at the bottom of `sidebar` and returns it, for anchoring the tab list's bottom.
    pub(super) fn make_sidebar_widgets(&self, sidebar: &NSView, padding: f64) -> Retained<NSView> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(WIDGET_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&stack);
        for constraint in [
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), padding),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -padding),
            stack
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&sidebar.bottomAnchor(), -padding),
        ] {
            constraint.setActive(true);
        }
        if !WIDGETS_ENABLED {
            return Retained::into_super(stack);
        }
        let cards = WidgetKind::ALL
            .into_iter()
            .map(|kind| self.make_widget_card(kind))
            .collect();
        let widgets = SidebarWidgets {
            stack: stack.clone(),
            cards,
            clock: RefCell::new(Vec::new()),
            clock_version: Cell::new(None),
            paused: RefCell::new(Vec::new()),
        };
        let _ = self.ivars().sidebar_widgets.set(widgets);
        self.arrange_sidebar_widgets();
        start_timer();
        Retained::into_super(stack)
    }

    fn make_widget_card(&self, kind: WidgetKind) -> Card {
        let mtm = self.mtm();
        let view = NSBox::new(mtm);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setCornerRadius(WIDGET_CORNER_RADIUS);
        view.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(WIDGET_FILL_ALPHA));
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.setHidden(true);
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(NSLayoutAttribute::Leading);
        list.setSpacing(WIDGET_ROW_SPACING);
        list.setEdgeInsets(NSEdgeInsets {
            top: WIDGET_INSET,
            left: WIDGET_INSET,
            bottom: WIDGET_INSET,
            right: WIDGET_INSET,
        });
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = view.contentView().expect("NSBox has a content view");
        inner.addSubview(&list);
        for constraint in [
            list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
            list.leadingAnchor()
                .constraintEqualToAnchor(&inner.leadingAnchor()),
            list.trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            list.bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        Card {
            kind,
            view,
            list,
            signature: RefCell::new(String::new()),
            targets: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn arrange_sidebar_widgets(&self) {
        let Some(widgets) = self.ivars().sidebar_widgets.get() else {
            return;
        };
        for view in &widgets.stack.arrangedSubviews() {
            widgets.stack.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let layout = widget_layout();
        for (kind, _) in &layout {
            let card = &widgets.cards[kind.index()];
            widgets.stack.addArrangedSubview(&card.view);
            card.view
                .widthAnchor()
                .constraintEqualToAnchor(&widgets.stack.widthAnchor())
                .setActive(true);
        }
        let menu = NSMenu::new(self.mtm());
        for (kind, on) in &layout {
            let item = menu_item(
                self.mtm(),
                &kind.title(),
                Some(sel!(sidebarWidgetMenuToggled:)),
                "",
            );
            // SAFETY: The target is weak; self lives until the window closes.
            unsafe { item.setTarget(Some(self)) };
            item.setTag(kind.tag());
            item.setState(if *on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
        }
        menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(self.mtm()));
        let settings = menu_item(
            self.mtm(),
            &tr!("sidebar-widget-settings"),
            Some(sel!(showWidgetSettings:)),
            "",
        );
        // SAFETY: The target is weak; self lives until the window closes.
        unsafe { settings.setTarget(Some(self)) };
        menu.addItem(&settings);
        // SAFETY: The view retains the menu; the items' target self lives until the window closes.
        unsafe { widgets.stack.setMenu(Some(&menu)) };
    }

    /// Updates card contents, hiding empty cards and all cards in compact mode.
    pub(crate) fn refresh_sidebar_widgets(&self) {
        let ivars = self.ivars();
        let Some(widgets) = ivars.sidebar_widgets.get() else {
            return;
        };
        let collapsed = ivars.sidebar_compact.get() || ivars.sidebar_hidden.get();
        for (kind, on) in widget_layout() {
            let card = &widgets.cards[kind.index()];
            let visible = !collapsed && on && self.fill_widget_card(widgets, card);
            if card.view.isHidden() == visible {
                card.view.setHidden(!visible);
            }
        }
    }

    fn fill_widget_card(&self, widgets: &SidebarWidgets, card: &Card) -> bool {
        let entries = match card.kind {
            WidgetKind::Clock => {
                self.fill_clock(widgets, card);
                return true;
            }
            WidgetKind::Agents => self.agent_entries(),
            WidgetKind::Downloads => self.download_entries(),
            WidgetKind::Media => self.media_entries(widgets),
        };
        let signature = entries
            .iter()
            .map(Entry::signature)
            .collect::<Vec<_>>()
            .join("\u{2}");
        if *card.signature.borrow() != signature {
            self.rebuild_widget_card(card, &entries);
            *card.signature.borrow_mut() = signature;
        }
        !entries.is_empty()
    }

    fn rebuild_widget_card(&self, card: &Card, entries: &[Entry]) {
        let mtm = self.mtm();
        for view in &card.list.arrangedSubviews() {
            card.list.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let mut targets = Vec::new();
        for (index, entry) in entries.iter().take(WIDGET_MAX_ROWS).enumerate() {
            let tag = card.kind.tag() * ROW_TAG_STRIDE + isize::try_from(index).unwrap_or(0);
            let row = self.make_widget_row(entry, tag);
            card.list.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor_constant(&card.list.widthAnchor(), -WIDGET_INSET * 2.0)
                .setActive(true);
            targets.push(entry.target.clone());
        }
        if entries.len() > WIDGET_MAX_ROWS {
            let more = small_label(
                mtm,
                &tr!(
                    "sidebar-widget-more",
                    count = entries.len() - WIDGET_MAX_ROWS
                ),
                &NSFont::systemFontOfSize(WIDGET_DETAIL_FONT_SIZE),
                &NSColor::tertiaryLabelColor(),
            );
            card.list.addArrangedSubview(&more);
        }
        *card.targets.borrow_mut() = targets;
    }

    fn make_widget_row(&self, entry: &Entry, tag: isize) -> Retained<NSView> {
        let mtm = self.mtm();
        let row = NSView::new(mtm);
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        let icon = NSImageView::new(mtm);
        icon.setImage(entry.icon.as_deref());
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(&icon);
        let labels = NSStackView::new(mtm);
        labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        labels.setAlignment(NSLayoutAttribute::Leading);
        labels.setSpacing(0.0);
        labels.setTranslatesAutoresizingMaskIntoConstraints(false);
        labels.addArrangedSubview(&small_label(
            mtm,
            &entry.title,
            &NSFont::systemFontOfSize(WIDGET_TITLE_FONT_SIZE),
            &NSColor::labelColor(),
        ));
        let detail_color = match entry.tone {
            Tone::Normal => NSColor::secondaryLabelColor(),
            Tone::Attention => NSColor::systemOrangeColor(),
        };
        labels.addArrangedSubview(&small_label(
            mtm,
            &entry.detail,
            &NSFont::systemFontOfSize(WIDGET_DETAIL_FONT_SIZE),
            &detail_color,
        ));
        row.addSubview(&labels);
        // Transparent button covering the row; the right-side buttons sit on top of it.
        let hit = NSButton::new(mtm);
        hit.setBordered(false);
        hit.setTitle(&NSString::from_str(""));
        hit.setTag(tag);
        hit.set_target_action(self, sel!(sidebarWidgetRowClicked:));
        hit.setToolTip(Some(&NSString::from_str(&entry.title)));
        hit.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(&hit);
        let buttons = self.media_buttons(entry);
        row.addSubview(&buttons);
        for constraint in [
            icon.leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
            icon.widthAnchor()
                .constraintEqualToConstant(WIDGET_ICON_SIZE),
            icon.heightAnchor()
                .constraintEqualToConstant(WIDGET_ICON_SIZE),
            labels
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), WIDGET_ICON_GAP),
            labels.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
            labels
                .bottomAnchor()
                .constraintEqualToAnchor(&row.bottomAnchor()),
            labels
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&buttons.leadingAnchor(), -4.0),
            buttons
                .trailingAnchor()
                .constraintEqualToAnchor(&row.trailingAnchor()),
            buttons
                .centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
            hit.leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            hit.trailingAnchor()
                .constraintEqualToAnchor(&row.trailingAnchor()),
            hit.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
            hit.bottomAnchor()
                .constraintEqualToAnchor(&row.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        row
    }

    fn media_buttons(&self, entry: &Entry) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let buttons = NSStackView::new(mtm);
        buttons.setSpacing(2.0);
        buttons.setTranslatesAutoresizingMaskIntoConstraints(false);
        if let Some((tab, playing, muted)) = entry.media {
            let (symbol, label) = if playing {
                ("pause.fill", tr!("sidebar-media-pause"))
            } else {
                ("play.fill", tr!("sidebar-media-play"))
            };
            buttons.addArrangedSubview(&self.widget_button(
                symbol,
                &label,
                tab.tag(),
                sel!(sidebarMediaPlayPause:),
            ));
            let (symbol, label) = if muted {
                ("speaker.slash.fill", tr!("sidebar-media-unmute"))
            } else {
                ("speaker.wave.2.fill", tr!("sidebar-media-mute"))
            };
            buttons.addArrangedSubview(&self.widget_button(
                symbol,
                &label,
                tab.tag(),
                sel!(sidebarMediaMute:),
            ));
        }
        buttons
    }

    fn widget_button(
        &self,
        symbol: &str,
        label: &str,
        tag: isize,
        action: Sel,
    ) -> Retained<NSButton> {
        let button = secondary_symbol_button(self.mtm(), symbol, label, self, action);
        button.setToolTip(Some(&NSString::from_str(label)));
        button.setTag(tag);
        button
    }

    /// Updates clock lines to the current time, rebuilding them if the style changed.
    fn fill_clock(&self, widgets: &SidebarWidgets, card: &Card) {
        let version = CLOCK_VERSION.with(Cell::get);
        if widgets.clock_version.get() != Some(version) {
            widgets.clock_version.set(Some(version));
            self.rebuild_clock(widgets, card);
        }
        let now = NSDate::now();
        for (label, formatter) in widgets.clock.borrow().iter() {
            let text = formatter.stringFromDate(&now);
            if label.stringValue() != text {
                label.setStringValue(&text);
            }
        }
    }

    fn rebuild_clock(&self, widgets: &SidebarWidgets, card: &Card) {
        let mtm = self.mtm();
        let style = clock_style();
        for view in &card.list.arrangedSubviews() {
            card.list.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let center = style.alignment == ClockAlignment::Center;
        card.list.setAlignment(if center {
            NSLayoutAttribute::CenterX
        } else {
            NSLayoutAttribute::Leading
        });
        card.list.setSpacing(CLOCK_LINE_SPACING);
        let locale = clock_locale();
        let mut lines = Vec::new();
        for line in style.lines.iter().filter(|l| !l.format.is_empty()) {
            let formatter = NSDateFormatter::new();
            formatter.setLocale(Some(&locale));
            formatter.setDateFormat(Some(&NSString::from_str(&line.format)));
            let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
            label.setFont(Some(&style.font(line)));
            label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            label.setAlignment(if center {
                NSTextAlignment::Center
            } else {
                NSTextAlignment::Left
            });
            label.setContentCompressionResistancePriority_forOrientation(
                250.0,
                NSLayoutConstraintOrientation::Horizontal,
            );
            card.list.addArrangedSubview(&label);
            label
                .widthAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &card.list.widthAnchor(),
                    -WIDGET_INSET * 2.0,
                )
                .setActive(true);
            lines.push((label, formatter));
        }
        *widgets.clock.borrow_mut() = lines;
    }

    fn agent_entries(&self) -> Vec<Entry> {
        let ivars = self.ivars();
        let mut entries = Vec::new();
        for tab in ivars.tabs.borrow().iter() {
            let session = tab
                .chat_session
                .as_deref()
                .and_then(crate::agent::session_for_key);
            let (detail, tone, target) = if session.is_some_and(crate::agent::has_pending_approval)
            {
                (
                    tr!("sidebar-agent-awaiting-approval"),
                    Tone::Attention,
                    RowTarget::TabChat(tab.id),
                )
            } else if tab.agent_operated {
                (
                    tr!("sidebar-agent-operating"),
                    Tone::Normal,
                    RowTarget::Tab(tab.id),
                )
            } else if session.is_some_and(crate::agent::is_busy) {
                (
                    tr!("sidebar-agent-responding"),
                    Tone::Normal,
                    RowTarget::TabChat(tab.id),
                )
            } else if tab.terminal.as_ref().is_some_and(|view| view.is_working()) {
                (
                    tr!("sidebar-terminal-running"),
                    Tone::Normal,
                    RowTarget::Tab(tab.id),
                )
            } else {
                continue;
            };
            entries.push(Entry {
                icon: Some(
                    tab.favicon
                        .clone()
                        .unwrap_or_else(super::sidebar::default_favicon),
                ),
                title: tab_title(tab),
                detail,
                tone,
                target,
                media: None,
            });
        }
        let mut spaces: Vec<(SpaceId, usize)> = Vec::new();
        for (space, entry) in ivars.space_terminals.borrow().iter() {
            for (index, view) in entry.views.iter().enumerate() {
                if view.is_working() {
                    spaces.push((space.clone(), index));
                }
            }
        }
        spaces.sort();
        for (space, index) in spaces {
            let name = crate::space::get(&space).map_or_else(String::new, |s| s.name);
            entries.push(Entry {
                icon: symbol_image("terminal", &tr!("sidebar-terminal")),
                title: tr!("sidebar-space-terminal", space = name, number = index + 1),
                detail: tr!("sidebar-terminal-running"),
                tone: Tone::Normal,
                target: RowTarget::SpaceTerminal { space, index },
                media: None,
            });
        }
        entries
    }

    fn download_entries(&self) -> Vec<Entry> {
        let workspace = NSWorkspace::sharedWorkspace();
        crate::downloads::manager(self.mtm())
            .summaries()
            .into_iter()
            .map(|item| {
                let (detail, target, icon) = match &item.finished {
                    Some(path) => (
                        tr!("sidebar-download-finished"),
                        RowTarget::OpenFile(path.clone()),
                        workspace.iconForFile(&NSString::from_str(&path.to_string_lossy())),
                    ),
                    None => (
                        item.fraction.map_or_else(
                            || tr!("sidebar-download-in-progress"),
                            |f| format!("{}%", (f * 100.0).floor()),
                        ),
                        RowTarget::Downloads,
                        // Generic document icon until the destination is known.
                        workspace.iconForFile(&NSString::from_str("/")),
                    ),
                };
                Entry {
                    icon: Some(icon),
                    title: item.name,
                    detail,
                    tone: Tone::Normal,
                    target,
                    media: None,
                }
            })
            .collect()
    }

    /// Tabs playing sound, and tabs paused from the widget.
    fn media_entries(&self, widgets: &SidebarWidgets) -> Vec<Entry> {
        let tabs = self.ivars().tabs.borrow();
        widgets
            .paused
            .borrow_mut()
            .retain(|id| tabs.iter().any(|t| t.id == *id && t.pending.is_none()));
        let paused = widgets.paused.borrow();
        tabs.iter()
            .filter_map(|tab| {
                let playing = tab.pending.is_none() && is_playing_audio(&tab.web_view);
                if !playing && !paused.contains(&tab.id) {
                    return None;
                }
                let muted = is_muted(&tab.web_view);
                let detail = match (playing, muted) {
                    (true, false) => tr!("sidebar-media-playing"),
                    (false, false) => tr!("sidebar-media-paused"),
                    (true, true) => tr!("sidebar-media-playing-muted"),
                    (false, true) => tr!("sidebar-media-paused-muted"),
                };
                Some(Entry {
                    icon: Some(
                        tab.favicon
                            .clone()
                            .unwrap_or_else(super::sidebar::default_favicon),
                    ),
                    title: tab_title(tab),
                    detail,
                    tone: Tone::Normal,
                    target: RowTarget::Tab(tab.id),
                    media: Some((tab.id, playing, muted)),
                })
            })
            .collect()
    }

    pub(crate) fn sidebar_widget_row_clicked(&self, tag: isize) {
        let Some(widgets) = self.ivars().sidebar_widgets.get() else {
            return;
        };
        let Some(card) =
            WidgetKind::from_tag(tag / ROW_TAG_STRIDE).map(|k| &widgets.cards[k.index()])
        else {
            return;
        };
        let target = usize::try_from(tag % ROW_TAG_STRIDE)
            .ok()
            .and_then(|i| card.targets.borrow().get(i).cloned());
        match target {
            Some(RowTarget::Tab(id)) => self.activate_tab(id),
            Some(RowTarget::TabChat(id)) => {
                self.activate_tab(id);
                self.show_chat();
            }
            Some(RowTarget::SpaceTerminal { space, index }) => {
                self.show_space_terminal_of(&space, index);
            }
            Some(RowTarget::OpenFile(path)) => {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
            Some(RowTarget::Downloads) => self.show_downloads_page(),
            None => {}
        }
    }

    pub(super) fn show_space_terminal_of(&self, space: &SpaceId, index: usize) {
        let tab = {
            let tabs = self.ivars().tabs.borrow();
            let in_space = |t: &&super::Tab| {
                t.scope
                    .space()
                    .cloned()
                    .unwrap_or_else(crate::space::first_id)
                    == *space
            };
            let active = self.ivars().active_tab.get();
            tabs.iter()
                .filter(in_space)
                .find(|t| Some(t.id) == active)
                .or_else(|| tabs.iter().find(in_space))
                .map(|t| t.id)
        };
        if let Some(id) = tab {
            self.activate_tab(id);
            self.select_terminal(Some(index));
        }
    }

    pub(crate) fn sidebar_media_play_pause(&self, tag: isize) {
        let Some(id) = TabId::from_tag(tag) else {
            return;
        };
        let Some(web_view) = self.tab_web_view(id) else {
            return;
        };
        if let Some(widgets) = self.ivars().sidebar_widgets.get() {
            let mut paused = widgets.paused.borrow_mut();
            if !paused.contains(&id) {
                paused.push(id);
            }
        }
        if is_playing_audio(&web_view) {
            web_view.pause_all_media();
        } else {
            web_view.evaluate_script(PLAY_SCRIPT, None);
        }
    }

    pub(crate) fn sidebar_media_mute(&self, tag: isize) {
        let Some(web_view) = TabId::from_tag(tag).and_then(|id| self.tab_web_view(id)) else {
            return;
        };
        set_muted(&web_view, !is_muted(&web_view));
        self.refresh_tab_list();
        self.refresh_sidebar_widgets();
    }

    fn tab_web_view(&self, id: TabId) -> Option<Retained<objc2_web_kit::WKWebView>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.web_view.clone())
    }

    /// One row per widget in sidebar order; the clock's style is nested under it while it is on.
    pub(super) fn widget_settings_section(&self) -> Section {
        let layout = widget_layout();
        let mut section = Section::new(
            "widgets",
            Some(tr!("settings-sidebar-widgets")),
            self.widget_settings_rows(&layout),
        );
        if let Some(index) = layout
            .iter()
            .position(|(kind, on)| *kind == WidgetKind::Clock && *on)
        {
            section.children.push((index, self.clock_settings_rows()));
        }
        section
    }

    fn widget_settings_rows(&self, layout: &[(WidgetKind, bool)]) -> Vec<Row> {
        let mtm = self.mtm();
        let last = layout.len().saturating_sub(1);
        layout
            .iter()
            .enumerate()
            .map(|(index, (kind, on))| {
                let controls = NSStackView::new(mtm);
                controls.setSpacing(6.0);
                let up = self.widget_button(
                    "chevron.up",
                    &tr!("sidebar-widget-move-up"),
                    kind.tag(),
                    sel!(sidebarWidgetMoveUp:),
                );
                up.setEnabled(index > 0);
                let down = self.widget_button(
                    "chevron.down",
                    &tr!("sidebar-widget-move-down"),
                    kind.tag(),
                    sel!(sidebarWidgetMoveDown:),
                );
                down.setEnabled(index < last);
                let switch = crate::ui::form::switch(mtm, *on, self, sel!(sidebarWidgetSwitched:));
                switch.setTag(kind.tag());
                controls.addArrangedSubview(&super::widget_drag::WidgetGrip::new(mtm, *kind));
                controls.addArrangedSubview(&up);
                controls.addArrangedSubview(&down);
                controls.addArrangedSubview(&switch);
                Row {
                    title: kind.title(),
                    description: Some(kind.description()),
                    control: Retained::into_super(controls),
                }
            })
            .collect()
    }

    fn clock_settings_rows(&self) -> Vec<Row> {
        let style = clock_style();
        let design = ClockDesign::ALL
            .iter()
            .position(|d| *d == style.design)
            .unwrap_or(0);
        let alignment = ClockAlignment::ALL
            .iter()
            .position(|a| *a == style.alignment)
            .unwrap_or(0);
        let mut rows = vec![
            Row {
                title: tr!("sidebar-clock-design"),
                description: None,
                control: self.widget_popup(
                    &ClockDesign::ALL.map(ClockDesign::title),
                    design,
                    0,
                    sel!(clockDesignChanged:),
                ),
            },
            Row {
                title: tr!("sidebar-clock-alignment"),
                description: None,
                control: self.widget_popup(
                    &ClockAlignment::ALL.map(ClockAlignment::title),
                    alignment,
                    0,
                    sel!(clockAlignmentChanged:),
                ),
            },
        ];
        for (index, line) in style.lines.iter().enumerate() {
            rows.push(Row {
                title: tr!("sidebar-clock-line", number = index + 1),
                description: (index == 0).then(|| tr!("sidebar-clock-format-description")),
                control: self.clock_line_controls(index, line),
            });
        }
        rows
    }

    fn clock_line_controls(&self, index: usize, line: &ClockLine) -> Retained<NSView> {
        let mtm = self.mtm();
        let line_tag = isize::try_from(index).unwrap_or(0);
        let controls = NSStackView::new(mtm);
        controls.setSpacing(6.0);
        let field = NSTextField::textFieldWithString(&NSString::from_str(&line.format), mtm);
        field.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "sidebar-clock-format-placeholder"
        ))));
        field.setTag(line_tag);
        field.set_target_action(self, sel!(clockFormatChanged:));
        // Also apply when the field loses focus.
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        field
            .widthAnchor()
            .constraintEqualToConstant(CLOCK_FORMAT_FIELD_WIDTH)
            .setActive(true);
        let sizes: Vec<String> = CLOCK_FONT_SIZES
            .iter()
            .map(|size| tr!("settings-terminal-points", size = size.to_string()))
            .collect();
        let size_index = CLOCK_FONT_SIZES
            .iter()
            .position(|s| (*s - line.size).abs() < 0.5)
            .unwrap_or(0);
        let weight_index = ClockWeight::ALL
            .iter()
            .position(|w| *w == line.weight)
            .unwrap_or(0);
        let number = index + 1;
        let size = self.widget_popup(&sizes, size_index, line_tag, sel!(clockSizeChanged:));
        let weight = self.widget_popup(
            &ClockWeight::ALL.map(ClockWeight::title),
            weight_index,
            line_tag,
            sel!(clockWeightChanged:),
        );
        for (view, label) in [
            (
                &*field as &NSView,
                tr!("sidebar-clock-line-format", number = number),
            ),
            (&*size, tr!("sidebar-clock-line-size", number = number)),
            (&*weight, tr!("sidebar-clock-line-weight", number = number)),
        ] {
            view.setAccessibilityLabel(Some(&NSString::from_str(&label)));
            controls.addArrangedSubview(view);
        }
        Retained::into_super(controls)
    }

    /// Item tags are indices; the popup's tag is `tag`.
    fn widget_popup(
        &self,
        titles: &[String],
        selected: usize,
        tag: isize,
        action: Sel,
    ) -> Retained<NSView> {
        let popup = NSPopUpButton::new(self.mtm());
        for (index, title) in titles.iter().enumerate() {
            popup.addItemWithTitle(&NSString::from_str(title));
            if let Some(item) = popup.lastItem() {
                item.setTag(isize::try_from(index).unwrap_or(0));
            }
        }
        popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        popup.setTag(tag);
        popup.set_target_action(self, action);
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }
}

/// Uses the saved title for unloaded tabs.
pub(super) fn tab_title(tab: &super::Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.title.clone(),
        None => tab_label(&tab.web_view),
    }
}

#[cfg(test)]
mod tests {
    use super::{WidgetKind, format_layout, move_in_layout, parse_layout};

    #[test]
    fn parses_and_formats_layout() {
        let all_on: Vec<_> = WidgetKind::ALL.iter().map(|k| (*k, true)).collect();
        assert_eq!(parse_layout(None), all_on);
        let layout = parse_layout(Some("clock,-media,unknown,clock"));
        assert_eq!(
            layout,
            vec![
                (WidgetKind::Clock, true),
                (WidgetKind::Media, false),
                (WidgetKind::Agents, true),
                (WidgetKind::Downloads, true),
            ]
        );
        assert_eq!(format_layout(&layout), "clock,-media,agents,downloads");
    }

    #[test]
    fn moves_within_bounds() {
        let mut layout = parse_layout(None);
        move_in_layout(&mut layout, WidgetKind::Agents, true);
        assert_eq!(layout[0].0, WidgetKind::Agents);
        move_in_layout(&mut layout, WidgetKind::Agents, false);
        assert_eq!(layout[1].0, WidgetKind::Agents);
        move_in_layout(&mut layout, WidgetKind::Clock, false);
        assert_eq!(layout[3].0, WidgetKind::Clock);
    }
}
