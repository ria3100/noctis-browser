// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings, shown as an overlay below the toolbar: the pane list where the sidebar is and the selected
//! pane where the page is. While open the address bar shows `noctis://settings/<pane>`, which also opens it.

use crate::swift_ui::settings::Reread;
use std::cell::{Cell, RefCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAutoresizingMaskOptions, NSBox, NSBoxType,
    NSButton, NSColor, NSFont, NSImage, NSLayoutConstraint, NSResponder, NSScrollView,
    NSSearchField, NSStackView, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation,
    NSView, NSVisualEffectView, NSWindow, NSWindowOrderingMode,
};
use objc2_foundation::{NSEdgeInsets, NSObject, NSPoint, NSRect, NSSize, NSString, NSTimer};

use super::WindowController;
use super::layout::PAGE_MARGIN;
use super::settings_panes::POPUP_WIDTH;
use super::settings_search::SearchState;
use super::sidebar::SIDEBAR_WIDTH;
use crate::cocoa::{TargetAction as _, button};
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::form;
use crate::ui::tokens::{color, fill, motion, radius, spacing, text};
use crate::ui::{FlippedView, secondary_symbol_button};

/// Horizontal inset of the pane list (its width follows the sidebar width when opened).
const NAV_INSET: f64 = spacing::STANDARD;

/// Trailing inset of the close button.
const NAV_CLOSE_TRAILING: f64 = spacing::MEDIUM;

/// Top inset and font size of the Settings title; its leading edge lines up with the sidebar's
/// favicons.
const NAV_TITLE_TOP: f64 = spacing::MEDIUM;
const NAV_TITLE_LEADING: f64 = super::sidebar::SIDEBAR_PADDING + super::sidebar::TAB_ICON_LEADING;
const NAV_TITLE_FONT_SIZE: f64 = text::HEADING;

/// Gaps above and below the search field.
const NAV_SEARCH_TOP: f64 = spacing::MEDIUM;
const NAV_SEARCH_BOTTOM: f64 = spacing::STANDARD;

/// Followed by the pane slug.
const SETTINGS_URL_PREFIX: &str = "noctis://settings";

/// Width the pane list's icons are centered in, so the names start at the same place.
const NAV_ICON_WIDTH: f64 = 20.0;

/// Pane list row height and spacing.
const NAV_ROW_HEIGHT: f64 = 30.0;
const NAV_ROW_SPACING: f64 = spacing::TIGHT;

/// Insets of the right side.
const PANE_INSET: f64 = spacing::SECTION;
const PANE_TOP: f64 = spacing::SECTION * 2.0;

/// Pane title font size, and the gap below the title and between groups.
const PANE_TITLE_FONT_SIZE: f64 = text::TITLE;
const SECTION_SPACING: f64 = spacing::SECTION;

/// The cards fill the right side's width up to `CONTENT_MAX_WIDTH`, centered, which keeps row
/// titles near their controls; below `CONTENT_MIN_WIDTH` the content scrolls sideways.
const CONTENT_MIN_WIDTH: f64 = 320.0;
const CONTENT_MAX_WIDTH: f64 = 720.0;

/// Highlight of an item found by search or opened by a link: corner radius, how long it stays
/// and how long it fades.
const HIGHLIGHT_CORNER_RADIUS: f64 = radius::ROW;
const HIGHLIGHT_SECONDS: f64 = 1.2;
const HIGHLIGHT_FADE_SECONDS: f64 = motion::STANDARD;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pane {
    General,
    Appearance,
    Tabs,
    Browsing,
    Terminal,
    Agent,
    Privacy,
    Extensions,
    SitePermissions,
}

impl Pane {
    pub(crate) const ALL: [Self; 9] = [
        Self::General,
        Self::Appearance,
        Self::Tabs,
        Self::Browsing,
        Self::Terminal,
        Self::Agent,
        Self::Privacy,
        Self::Extensions,
        Self::SitePermissions,
    ];

    pub(super) fn title(self) -> String {
        match self {
            Self::General => tr!("settings-pane-general"),
            Self::Appearance => tr!("settings-pane-appearance"),
            Self::Tabs => tr!("settings-pane-tabs"),
            Self::Browsing => tr!("settings-pane-browsing"),
            Self::Terminal => tr!("settings-pane-terminal"),
            Self::Agent => tr!("settings-pane-agent"),
            Self::Privacy => tr!("settings-pane-privacy"),
            Self::Extensions => tr!("settings-pane-extensions"),
            Self::SitePermissions => tr!("settings-pane-site-permissions"),
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Appearance => "paintpalette",
            Self::Tabs => "square.on.square",
            Self::Browsing => "globe",
            Self::Terminal => "apple.terminal",
            Self::Agent => "sparkles",
            Self::Privacy => "hand.raised",
            Self::Extensions => "puzzlepiece.extension",
            Self::SitePermissions => "checkmark.shield",
        }
    }

    /// Whether the SwiftUI screen draws this pane (with `NOCTIS_SWIFT_UI=1`).
    pub(crate) fn in_swift(self) -> bool {
        matches!(
            self,
            Self::General
                | Self::Appearance
                | Self::Tabs
                | Self::Browsing
                | Self::Terminal
                | Self::Privacy
                | Self::Agent
                | Self::Extensions
                | Self::SitePermissions
        )
    }

    /// Pane name in the URL (`noctis://settings/<slug>`).
    pub(super) fn slug(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Tabs => "tabs",
            Self::Browsing => "browsing",
            Self::Terminal => "terminal",
            Self::Agent => "agent",
            Self::Privacy => "privacy",
            Self::Extensions => "extensions",
            Self::SitePermissions => "site-permissions",
        }
    }

    fn url(self) -> String {
        format!("{SETTINGS_URL_PREFIX}/{}", self.slug())
    }

    fn tag(self) -> isize {
        let index = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        isize::try_from(index).unwrap_or(0)
    }

    fn from_tag(tag: isize) -> Option<Self> {
        usize::try_from(tag)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }
}

/// A pane and optionally one of its sections (`noctis://settings/<pane>#<section>`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Location {
    pub(crate) pane: Pane,
    pub(crate) section: Option<String>,
}

/// Where to go if the address bar input is a settings URL (bare or unknown panes open General);
/// `None` if it is not a settings URL.
pub(crate) fn parse_settings_url(input: &str) -> Option<Location> {
    let input = input.trim();
    let rest = input
        .get(..SETTINGS_URL_PREFIX.len())
        .filter(|head| head.eq_ignore_ascii_case(SETTINGS_URL_PREFIX))
        .map(|_| &input[SETTINGS_URL_PREFIX.len()..])?;
    let path = match rest.strip_prefix('/') {
        Some(path) => path,
        None if rest.is_empty() || rest.starts_with('#') => rest,
        None => return None,
    };
    let (slug, section) = match path.split_once('#') {
        Some((slug, section)) => (slug, Some(section.to_ascii_lowercase())),
        None => (path, None),
    };
    let slug = slug.trim_end_matches('/');
    Some(Location {
        pane: Pane::ALL
            .into_iter()
            .find(|pane| pane.slug().eq_ignore_ascii_case(slug))
            .unwrap_or(Pane::General),
        section: section.filter(|s| !s.is_empty()),
    })
}

define_class!(
    /// Overlay over the window content while settings are open; blocks clicks to the tabs below and closes on Esc.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSettingsOverlay"]
    pub(crate) struct SettingsOverlay;

    unsafe impl NSObjectProtocol for SettingsOverlay {}

    impl SettingsOverlay {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel_operation(&self, _sender: Option<&AnyObject>) {
            if let Some(controller) = super::controller_for_view(self) {
                controller.close_settings();
            }
        }
    }
);

pub(crate) struct SettingsUi {
    overlay: Retained<SettingsOverlay>,
    /// Overlay background; its translucency follows window activity.
    backdrop: Retained<NSVisualEffectView>,
    /// Pane list width, matched to the sidebar width when opened.
    nav_width: Retained<NSLayoutConstraint>,
    /// Pane rows (background, button) in `Pane::ALL` order.
    pub(super) nav: Vec<(Retained<NSBox>, Retained<NSButton>)>,
    pub(super) search: Retained<NSSearchField>,
    pub(super) search_state: SearchState,
    plate: Retained<NSView>,
    scroll: Retained<NSScrollView>,
    pub(super) document: Retained<FlippedView>,
    /// Site permissions page, created on first selection.
    permissions: RefCell<Option<PermissionsPage>>,
    pane: Cell<Pane>,
    /// Width of the cards, for wrapping descriptions.
    card_width: Cell<f64>,
    /// Descriptions and how much narrower than the card they wrap, for updating the wrap width
    /// when the card resizes.
    descriptions: RefCell<Vec<(Retained<NSTextField>, f64)>>,
    /// Shown sections by ID, and shown rows by section ID and title.
    sections: RefCell<Vec<(String, Retained<NSView>)>>,
    lines: RefCell<Vec<(String, String, Retained<NSView>)>>,
    /// Whether the filter list section shows each list.
    filter_list_details: Cell<bool>,
    /// With `NOCTIS_SWIFT_UI=1`, the SwiftUI screen over the whole overlay: the category column
    /// and the panes built in Swift. The others are shown in `plate_box` above it.
    swift_screen: RefCell<Option<crate::swift_ui::SwiftView>>,
    /// Slow values the Swift screen was last sent; dropped when settings close.
    swift_slow: RefCell<crate::swift_ui::settings::SlowValues>,
    /// Counts the requests for settings.
    opening: std::cell::Cell<u64>,
    /// The space the Swift site permissions pane shows; the window's space until one is chosen
    /// there, and again each time the pane is shown.
    permissions_space: RefCell<Option<crate::space::SpaceId>>,
    plate_box: Retained<NSBox>,
    nav_column: Retained<NSView>,
}

/// The site permissions pane: title, defaults card and table.
struct PermissionsPage {
    holder: Retained<NSView>,
    title: Retained<NSTextField>,
    list: Retained<NSView>,
    page: crate::site_permissions_window::SitePermissionsPage,
    /// The table uses Auto Layout inside, so it is added once its container's size is known.
    table_added: bool,
    /// The defaults card and the constraints placing it, rebuilt each time the pane is shown.
    defaults: Option<(Retained<NSView>, Vec<Retained<NSLayoutConstraint>>)>,
}

pub(super) struct Row {
    pub(super) title: String,
    pub(super) description: Option<String>,
    /// Shown by a "?" button after the title, and found by search.
    pub(super) help: Option<String>,
    /// Whether the control holds the row's actions (edit, delete, reorder), shown only under
    /// the pointer or with the keyboard focus.
    pub(super) reveal: bool,
    pub(super) control: Retained<NSView>,
}

/// A card of rows with an optional heading.
pub(super) struct Section {
    /// Anchor in `noctis://settings/<pane>#<id>`, unique within the pane.
    pub(super) id: String,
    pub(super) heading: Option<String>,
    pub(super) icon: Option<Retained<NSImage>>,
    /// Shown between the heading and the card; a section without rows shows only this.
    pub(super) description: Option<String>,
    pub(super) rows: Vec<Row>,
    /// Rows indented below the row at the index, which they belong to.
    pub(super) children: Vec<(usize, Vec<Row>)>,
}

impl Section {
    pub(super) fn new(id: &str, heading: Option<String>, rows: Vec<Row>) -> Self {
        Self {
            id: id.to_owned(),
            heading,
            icon: None,
            description: None,
            rows,
            children: Vec::new(),
        }
    }

    /// Rows in display order, each with whether it is nested.
    pub(super) fn lines(&self) -> impl Iterator<Item = (&Row, bool)> {
        self.rows.iter().enumerate().flat_map(move |(index, row)| {
            std::iter::once((row, false)).chain(
                self.children
                    .iter()
                    .filter(move |(parent, _)| *parent == index)
                    .flat_map(|(_, rows)| rows.iter().map(|row| (row, true))),
            )
        })
    }
}

/// Pins `view` to all edges of `parent`; `insets` are top, left, bottom, right.
fn pin(view: &NSView, parent: &NSView, insets: (f64, f64, f64, f64)) {
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        view.topAnchor()
            .constraintEqualToAnchor_constant(&parent.topAnchor(), insets.0),
        view.leadingAnchor()
            .constraintEqualToAnchor_constant(&parent.leadingAnchor(), insets.1),
        view.bottomAnchor()
            .constraintEqualToAnchor_constant(&parent.bottomAnchor(), -insets.2),
        view.trailingAnchor()
            .constraintEqualToAnchor_constant(&parent.trailingAnchor(), -insets.3),
    ] {
        constraint.setActive(true);
    }
}

impl WindowController {
    fn make_settings_ui(&self) -> SettingsUi {
        let mtm = self.mtm();
        // SAFETY: SettingsOverlay is an NSView subclass that is usable after init.
        let overlay: Retained<SettingsOverlay> =
            unsafe { msg_send![SettingsOverlay::alloc(mtm), init] };
        let backdrop = crate::ui::chrome_backdrop(mtm);
        overlay.addSubview(&backdrop);
        pin(&backdrop, &overlay, (0.0, 0.0, 0.0, 0.0));

        let nav_column = NSView::new(mtm);
        nav_column.setTranslatesAutoresizingMaskIntoConstraints(false);
        overlay.addSubview(&nav_column);
        let search = self.make_settings_nav_header(&nav_column);
        let nav = self.make_settings_nav(&nav_column, &search);

        let plate_box = NSBox::new(mtm);
        plate_box.setBoxType(NSBoxType::Custom);
        plate_box.setTitlePosition(NSTitlePosition::NoTitle);
        plate_box.setBorderWidth(0.0);
        plate_box.setCornerRadius(radius::PANEL);
        plate_box.setFillColor(&color::page());
        plate_box.setContentViewMargins(NSSize::new(0.0, 0.0));
        plate_box.setTranslatesAutoresizingMaskIntoConstraints(false);
        overlay.addSubview(&plate_box);
        let plate = plate_box.contentView().expect("NSBox has a content view");

        let scroll = NSScrollView::new(mtm);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        // SAFETY: FlippedView is an NSView subclass that is usable after init.
        let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        scroll.setDocumentView(Some(&document));
        plate.addSubview(&scroll);
        pin(&scroll, &plate, (0.0, 0.0, 0.0, 0.0));
        let clip = scroll.contentView();
        let nav_width = nav_column
            .widthAnchor()
            .constraintEqualToConstant(SIDEBAR_WIDTH);
        nav_width.setActive(true);
        for constraint in [
            nav_column
                .leadingAnchor()
                .constraintEqualToAnchor(&overlay.leadingAnchor()),
            nav_column
                .topAnchor()
                .constraintEqualToAnchor(&overlay.topAnchor()),
            nav_column
                .bottomAnchor()
                .constraintEqualToAnchor(&overlay.bottomAnchor()),
            plate_box
                .leadingAnchor()
                .constraintEqualToAnchor(&nav_column.trailingAnchor()),
            plate_box
                .topAnchor()
                .constraintEqualToAnchor(&overlay.topAnchor()),
            plate_box
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&overlay.bottomAnchor(), -PAGE_MARGIN),
            plate_box
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&overlay.trailingAnchor(), -PAGE_MARGIN),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .trailingAnchor()
                .constraintEqualToAnchor(&clip.trailingAnchor()),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
        ] {
            constraint.setActive(true);
        }
        SettingsUi {
            overlay,
            backdrop,
            nav_width,
            nav,
            search,
            search_state: SearchState::default(),
            plate,
            scroll,
            document,
            permissions: RefCell::new(None),
            pane: Cell::new(Pane::General),
            card_width: Cell::new(CONTENT_MAX_WIDTH),
            descriptions: RefCell::new(Vec::new()),
            sections: RefCell::new(Vec::new()),
            lines: RefCell::new(Vec::new()),
            filter_list_details: Cell::new(false),
            swift_screen: RefCell::new(None),
            swift_slow: RefCell::default(),
            opening: std::cell::Cell::default(),
            permissions_space: RefCell::new(None),
            plate_box,
            nav_column,
        }
    }

    /// Close button, title and search field; returns the search field.
    fn make_settings_nav_header(&self, column: &NSView) -> Retained<NSSearchField> {
        let mtm = self.mtm();
        let close = secondary_symbol_button(
            mtm,
            "xmark",
            &tr!("settings-close"),
            self,
            sel!(closeSettings:),
        );
        close.setToolTip(Some(&NSString::from_str(&tr!("settings-close-tooltip"))));
        column.addSubview(&close);
        let title = NSTextField::labelWithString(&NSString::from_str(&tr!("settings-title")), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(NAV_TITLE_FONT_SIZE)));
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        column.addSubview(&title);
        let search = crate::ui::field::search_field(mtm);
        search.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "settings-search-placeholder"
        ))));
        search.set_target_action(self, sel!(settingsSearchChanged:));
        // SAFETY: `self` lives until the window closes; the delegate is weak.
        unsafe { search.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(self))) };
        search.setTranslatesAutoresizingMaskIntoConstraints(false);
        column.addSubview(&search);
        for constraint in [
            search
                .topAnchor()
                .constraintEqualToAnchor_constant(&title.bottomAnchor(), NAV_SEARCH_TOP),
            search
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&column.leadingAnchor(), NAV_INSET),
            search
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&column.trailingAnchor(), -NAV_INSET),
            close
                .centerYAnchor()
                .constraintEqualToAnchor(&title.centerYAnchor()),
            close
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&column.trailingAnchor(), -NAV_CLOSE_TRAILING),
            title
                .topAnchor()
                .constraintEqualToAnchor_constant(&column.topAnchor(), NAV_TITLE_TOP),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&column.leadingAnchor(), NAV_TITLE_LEADING),
        ] {
            constraint.setActive(true);
        }
        search
    }

    fn make_settings_nav(
        &self,
        column: &NSView,
        search: &NSView,
    ) -> Vec<(Retained<NSBox>, Retained<NSButton>)> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(NAV_ROW_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        column.addSubview(&stack);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor_constant(&search.bottomAnchor(), NAV_SEARCH_BOTTOM),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&column.leadingAnchor(), NAV_INSET),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&column.trailingAnchor(), -NAV_INSET),
        ] {
            constraint.setActive(true);
        }
        let mut rows = Vec::new();
        for pane in Pane::ALL {
            if pane == Pane::SitePermissions {
                let separator = NSBox::new(mtm);
                separator.setBoxType(NSBoxType::Separator);
                stack.addArrangedSubview(&separator);
                separator
                    .widthAnchor()
                    .constraintEqualToAnchor(&stack.widthAnchor())
                    .setActive(true);
            }
            let (row, button) = self.make_nav_row(&pane.title(), pane.symbol());
            button.setTag(pane.tag());
            stack.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor(&stack.widthAnchor())
                .setActive(true);
            rows.push((row, button));
        }
        rows
    }

    fn make_nav_row(&self, title: &str, symbol: &str) -> (Retained<NSBox>, Retained<NSButton>) {
        let mtm = self.mtm();
        let row = NSBox::new(mtm);
        row.setBoxType(NSBoxType::Custom);
        row.setTitlePosition(NSTitlePosition::NoTitle);
        row.setBorderWidth(0.0);
        row.setCornerRadius(radius::ROW);
        row.setFillColor(&NSColor::clearColor());
        row.setContentViewMargins(NSSize::new(0.0, 0.0));
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        let button = button(mtm, title, self, sel!(settingsPaneSelected:));
        button.setBordered(false);
        button.setImage(crate::ui::symbol_in_column(symbol, title, NAV_ICON_WIDTH).as_deref());
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        button.setAlignment(objc2_app_kit::NSTextAlignment::Left);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&color::secondary_text()));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = row.contentView().expect("NSBox has a content view");
        inner.addSubview(&button);
        for constraint in [
            row.heightAnchor().constraintEqualToConstant(NAV_ROW_HEIGHT),
            button
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&inner.leadingAnchor(), spacing::STANDARD),
            button
                .trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            button
                .topAnchor()
                .constraintEqualToAnchor(&inner.topAnchor()),
            button
                .bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        (row, button)
    }

    /// Opens settings on `pane` and scrolls to its section `section`.
    pub(crate) fn open_settings_at(&self, pane: Pane, section: Option<&str>) {
        self.open_settings(Some(pane));
        if let Some(section) = section {
            self.reveal_settings_item(section, None);
        }
    }

    pub(crate) fn open_settings_location(&self, location: &Location) {
        self.open_settings_at(location.pane, location.section.as_deref());
    }

    pub(crate) fn settings_pane(&self) -> Pane {
        self.ivars()
            .settings_ui
            .get()
            .map_or(Pane::General, |ui| ui.pane.get())
    }

    pub(crate) fn settings_visible(&self) -> bool {
        self.ivars().settings_visible.get()
    }

    /// Opens settings below the toolbar on `pane`, or the previously selected pane if `None`.
    pub(crate) fn open_settings(&self, pane: Option<Pane>) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let ui = ivars.settings_ui.get_or_init(|| self.make_settings_ui());
        ui.opening.set(ui.opening.get() + 1);
        if !ivars.settings_visible.get() {
            ivars.settings_visible.set(true);
            ivars.settings_focus.replace(self.remember_focus());
            // Same width as the sidebar, but wide enough for names even when compact or hidden.
            ui.nav_width
                .setConstant(ivars.sidebar_width.get().max(SIDEBAR_WIDTH));
            root.addSubview(&ui.overlay);
            self.layout_content();
            self.refresh_chrome_backdrop_for_settings();
            window.makeFirstResponder(Some(&*ui.overlay));
        }
        self.add_swift_settings(ui);
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        self.show_settings_pane(pane.unwrap_or_else(|| ui.pane.get()));
    }

    /// What ⌘W closes: settings, else the previewed page, else the active tab.
    pub(crate) fn close_front_item(&self) {
        if self.settings_visible() {
            self.close_settings();
        } else if self.ivars().peek.borrow().is_some() {
            self.close_peek();
        } else if let Some(tab) = self.active_tab() {
            self.close_tab_by_id(tab);
        }
    }

    pub(crate) fn close_settings(&self) {
        let ivars = self.ivars();
        if !ivars.settings_visible.get() {
            return;
        }
        ivars.settings_visible.set(false);
        let mut focus_was_in = true;
        if let Some(ui) = ivars.settings_ui.get() {
            focus_was_in = self.focus_is_in(&ui.overlay);
            ui.overlay.removeFromSuperview();
            Self::clear_settings_search(ui);
            ui.swift_slow.take();
        }
        self.layout_content();
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        self.return_focus(ivars.settings_focus.take(), focus_was_in);
    }

    /// Lays out the overlay below the toolbar (`height` is the height below the toolbar).
    pub(super) fn layout_settings_overlay(&self, width: f64, height: f64) {
        if !self.settings_visible() {
            return;
        }
        if let Some(ui) = self.ivars().settings_ui.get() {
            ui.overlay.setFrame(objc2_foundation::NSRect::new(
                objc2_foundation::NSPoint::new(0.0, 0.0),
                NSSize::new(width, height),
            ));
            Self::fit_settings_content(ui);
        }
    }

    /// Matches the descriptions' wrap width to the right side's width.
    fn fit_settings_content(ui: &SettingsUi) {
        ui.overlay.layoutSubtreeIfNeeded();
        let card_width = (ui.plate.bounds().size.width - PANE_INSET * 2.0)
            .clamp(CONTENT_MIN_WIDTH, CONTENT_MAX_WIDTH);
        if (card_width - ui.card_width.get()).abs() >= 1.0 {
            ui.card_width.set(card_width);
            for (description, margin) in ui.descriptions.borrow().iter() {
                description.setPreferredMaxLayoutWidth(card_width - margin);
            }
        }
    }

    pub(super) fn show_settings_address(&self) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        let pane = ui.pane.get();
        if let Some(address_bar) = self.ivars().address_bar.get() {
            address_bar.setStringValue(&NSString::from_str(&pane.url()));
        }
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(&tr!(
                "settings-window-title",
                pane = pane.title()
            )));
        }
    }

    pub(crate) fn refresh_chrome_backdrop_for_settings(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if let Some(ui) = self.ivars().settings_ui.get() {
            let active = window.isKeyWindow() || window.isMainWindow();
            crate::ui::set_chrome_backdrop_active(&ui.backdrop, active);
        }
    }

    pub(crate) fn show_extension_settings(&self) {
        self.open_settings(Some(Pane::Extensions));
    }

    pub(crate) fn refresh_extension_settings(&self) {
        self.refresh_settings_pane(Pane::Extensions);
    }

    /// The SwiftUI screen, made once and kept for the window, over the overlay's backdrop.
    fn add_swift_settings(&self, ui: &SettingsUi) {
        if !crate::swift_ui::enabled() || ui.swift_screen.borrow().is_some() {
            return;
        }
        let Some(swift) = crate::swift_ui::settings::make(self, &mut ui.swift_slow.borrow_mut())
        else {
            return;
        };
        ui.overlay.addSubview_positioned_relativeTo(
            &swift.view,
            NSWindowOrderingMode::Above,
            Some(&ui.backdrop),
        );
        pin(&swift.view, &ui.overlay, (0.0, 0.0, 0.0, 0.0));
        ui.nav_column.setHidden(true);
        ui.swift_screen.replace(Some(swift));
    }

    /// How many times settings have been asked for in this window.
    pub(crate) fn settings_opening(&self) -> u64 {
        self.ivars()
            .settings_ui
            .get()
            .map_or(0, |ui| ui.opening.get())
    }

    /// The category column's width.
    pub(crate) fn settings_nav_width(&self) -> f64 {
        self.ivars()
            .settings_ui
            .get()
            .map_or(SIDEBAR_WIDTH, |ui| ui.nav_width.constant())
    }

    /// Sends the SwiftUI settings screen, if shown, the current values.
    pub(crate) fn refresh_swift_settings(&self) {
        self.update_swift_settings(None, Reread::Nothing);
    }

    /// Nothing is built while settings are closed; opening them sends the current values.
    fn update_swift_settings(&self, reveal: Option<&str>, reread: Reread) -> bool {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return false;
        };
        let screen = ui.swift_screen.borrow();
        let Some(swift) = screen.as_ref() else {
            return false;
        };
        if !self.settings_visible() {
            return true;
        }
        let snapshot = crate::swift_ui::settings::snapshot(
            self,
            reveal,
            &mut ui.swift_slow.borrow_mut(),
            reread,
        );
        swift.update(&snapshot);
        true
    }

    /// The space the site permissions pane shows; the first space once a chosen one is removed.
    pub(crate) fn permissions_space(&self) -> crate::space::SpaceId {
        let chosen = self
            .ivars()
            .settings_ui
            .get()
            .and_then(|ui| ui.permissions_space.borrow().clone());
        match chosen {
            Some(id) if crate::space::get(&id).is_some() => id,
            Some(_) => crate::space::first_id(),
            None => self.library_space(),
        }
    }

    pub(crate) fn show_permissions_of_space(&self, space: crate::space::SpaceId) {
        if let Some(ui) = self.ivars().settings_ui.get() {
            ui.permissions_space.replace(Some(space));
        }
        self.refresh_swift_settings();
    }

    /// Rebuilds `pane` if it is shown, keeping the scroll position.
    pub(crate) fn refresh_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        if pane.in_swift() && self.update_swift_settings(None, Reread::Pane(pane)) {
            return;
        }
        if !self.settings_visible() || ui.pane.get() != pane || ui.search_state.is_active() {
            return;
        }
        let origin = ui.scroll.contentView().bounds().origin;
        self.show_settings_pane(pane);
        ui.document.layoutSubtreeIfNeeded();
        ui.scroll.contentView().scrollToPoint(origin);
        ui.scroll.reflectScrolledClipView(&ui.scroll.contentView());
    }

    pub(crate) fn settings_window(&self) -> Option<Retained<NSWindow>> {
        if self.settings_visible() {
            self.ivars().window.get().cloned()
        } else {
            None
        }
    }

    pub(crate) fn select_settings_pane(&self, tag: isize) {
        if let Some(pane) = Pane::from_tag(tag) {
            self.show_settings_pane(pane);
        }
    }

    pub(crate) fn show_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        Self::clear_settings_search(ui);
        ui.pane.set(pane);
        self.show_settings_address();
        self.highlight_settings_nav(Some(pane));
        Self::forget_settings_views(ui);
        if pane == Pane::SitePermissions {
            ui.permissions_space.replace(None);
        }
        if self.update_swift_settings(None, Reread::Pane(pane)) {
            ui.plate_box.setHidden(pane.in_swift());
            if pane.in_swift() {
                return;
            }
        }
        let permissions = pane == Pane::SitePermissions;
        ui.scroll.setHidden(permissions);
        if permissions {
            self.show_site_permissions_pane(ui);
            return;
        }
        if let Some(page) = ui.permissions.borrow().as_ref() {
            page.holder.setHidden(true);
        }
        let stack = self.settings_pane_stack(&pane.title());
        for section in self.settings_sections(pane) {
            let view = self.settings_section_view(&section);
            Self::add_settings_card(&stack, &view);
            ui.sections.borrow_mut().push((section.id, view));
        }
        Self::show_settings_document(ui, &stack);
    }

    /// Marks `pane` as selected in the pane list (none while showing search results).
    pub(super) fn highlight_settings_nav(&self, pane: Option<Pane>) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        for ((row, button), candidate) in ui.nav.iter().zip(Pane::ALL) {
            let selected = Some(candidate) == pane;
            let (fill, tint) = if selected {
                (fill::color(fill::SELECTED), color::text())
            } else {
                (NSColor::clearColor(), color::secondary_text())
            };
            row.setFillColor(&fill);
            button.setContentTintColor(Some(&tint));
        }
    }

    /// Replaces the scrolled content with `stack`, scrolled to the top.
    pub(super) fn show_settings_document(ui: &SettingsUi, stack: &NSStackView) {
        for view in &ui.document.subviews() {
            view.removeFromSuperview();
        }
        ui.scroll.setHidden(false);
        if let Some(page) = ui.permissions.borrow().as_ref() {
            page.holder.setHidden(true);
        }
        ui.document.addSubview(stack);
        let fill = stack
            .widthAnchor()
            .constraintEqualToAnchor(&ui.document.widthAnchor());
        fill.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor(&ui.document.topAnchor()),
            stack
                .centerXAnchor()
                .constraintEqualToAnchor(&ui.document.centerXAnchor()),
            stack
                .widthAnchor()
                .constraintLessThanOrEqualToConstant(CONTENT_MAX_WIDTH + PANE_INSET * 2.0),
            stack
                .widthAnchor()
                .constraintGreaterThanOrEqualToConstant(CONTENT_MIN_WIDTH + PANE_INSET * 2.0),
            stack
                .leadingAnchor()
                .constraintGreaterThanOrEqualToAnchor(&ui.document.leadingAnchor()),
            fill,
            stack
                .bottomAnchor()
                .constraintEqualToAnchor(&ui.document.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        ui.scroll
            .contentView()
            .scrollToPoint(NSPoint::new(0.0, 0.0));
        ui.scroll.reflectScrolledClipView(&ui.scroll.contentView());
    }

    fn show_site_permissions_pane(&self, ui: &SettingsUi) {
        let space = self.library_space();
        let mut permissions = ui.permissions.borrow_mut();
        let page = match permissions.as_mut() {
            Some(page) => {
                page.holder.setHidden(false);
                page.page.show_space(&space);
                page
            }
            None => permissions.insert(self.make_site_permissions_page(ui, &space)),
        };
        if let Some((view, constraints)) = page.defaults.take() {
            NSLayoutConstraint::deactivateConstraints(
                &objc2_foundation::NSArray::from_retained_slice(&constraints),
            );
            view.removeFromSuperview();
        }
        let Some(section) = self.settings_sections(Pane::SitePermissions).pop() else {
            return;
        };
        let view = self.settings_section_view(&section);
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        page.holder.addSubview(&view);
        // As wide as the table below, which needs the room for its columns.
        let constraints = vec![
            view.topAnchor()
                .constraintEqualToAnchor_constant(&page.title.bottomAnchor(), SECTION_SPACING),
            view.leadingAnchor()
                .constraintEqualToAnchor(&page.list.leadingAnchor()),
            view.trailingAnchor()
                .constraintEqualToAnchor(&page.list.trailingAnchor()),
            page.list
                .topAnchor()
                .constraintEqualToAnchor_constant(&view.bottomAnchor(), SECTION_SPACING),
            // The table below takes the remaining height; the rows have no wrapping text.
            view.heightAnchor()
                .constraintEqualToConstant(view.fittingSize().height),
        ];
        for constraint in &constraints {
            constraint.setActive(true);
        }
        ui.sections.borrow_mut().push((section.id, view.clone()));
        page.defaults = Some((view, constraints));
        if !page.table_added {
            page.table_added = true;
            ui.overlay.layoutSubtreeIfNeeded();
            let table = &page.page.view;
            table.setFrame(page.list.bounds());
            table.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            page.list.addSubview(table);
        }
    }

    fn make_site_permissions_page(
        &self,
        ui: &SettingsUi,
        space: &crate::space::SpaceId,
    ) -> PermissionsPage {
        let mtm = self.mtm();
        let holder = NSView::new(mtm);
        ui.plate.addSubview(&holder);
        pin(&holder, &ui.plate, (0.0, 0.0, 0.0, 0.0));
        let title =
            NSTextField::labelWithString(&NSString::from_str(&Pane::SitePermissions.title()), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(PANE_TITLE_FONT_SIZE)));
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        holder.addSubview(&title);
        let list = NSView::new(mtm);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        holder.addSubview(&list);
        for constraint in [
            title
                .topAnchor()
                .constraintEqualToAnchor_constant(&holder.topAnchor(), PANE_TOP),
            title.leadingAnchor().constraintEqualToAnchor_constant(
                &holder.leadingAnchor(),
                PANE_INSET + form::TEXT_INSET,
            ),
            list.leadingAnchor()
                .constraintEqualToAnchor_constant(&holder.leadingAnchor(), PANE_INSET),
            list.trailingAnchor()
                .constraintEqualToAnchor_constant(&holder.trailingAnchor(), -PANE_INSET),
            list.bottomAnchor()
                .constraintEqualToAnchor_constant(&holder.bottomAnchor(), -PANE_INSET),
        ] {
            constraint.setActive(true);
        }
        PermissionsPage {
            holder,
            title,
            list,
            page: crate::site_permissions_window::make_page(mtm, space),
            table_added: false,
            defaults: None,
        }
    }

    /// Forgets the sections, rows and descriptions of the shown document before another is built.
    fn forget_settings_views(ui: &SettingsUi) {
        ui.sections.borrow_mut().clear();
        ui.lines.borrow_mut().clear();
        ui.descriptions.borrow_mut().clear();
    }

    /// A vertical stack with `title` at the top, for cards added with `add_settings_card`. Starts
    /// a new document, so the previous document's views are forgotten.
    pub(super) fn settings_pane_stack(&self, title: &str) -> Retained<NSStackView> {
        if let Some(ui) = self.ivars().settings_ui.get() {
            Self::forget_settings_views(ui);
        }
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        stack.setSpacing(SECTION_SPACING);
        stack.setEdgeInsets(NSEdgeInsets {
            top: PANE_TOP,
            left: PANE_INSET,
            bottom: PANE_INSET,
            right: PANE_INSET,
        });
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::from_str(title), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(PANE_TITLE_FONT_SIZE)));
        stack.addArrangedSubview(&form::text_inset(mtm, &title));
        stack
    }

    /// Adds `card` to `stack`, as wide as the stack's content.
    pub(super) fn add_settings_card(stack: &NSStackView, card: &NSView) {
        stack.addArrangedSubview(card);
        card.widthAnchor()
            .constraintEqualToAnchor_constant(&stack.widthAnchor(), -PANE_INSET * 2.0)
            .setActive(true);
    }

    pub(super) fn settings_section_view(&self, section: &Section) -> Retained<NSView> {
        let lines: Vec<_> = section
            .lines()
            .map(|(row, nested)| self.settings_row(&section.id, row, nested))
            .collect();
        let description = section.description.as_deref().map(|text| {
            let label = form::description_label(self.mtm(), text);
            self.track_description(&label, form::TEXT_INSET * 2.0);
            label
        });
        form::group(
            self.mtm(),
            section.heading.as_deref(),
            section.icon.as_deref(),
            description.as_deref().map(|label| &***label),
            &lines,
        )
    }

    /// Sets the wrap width of `label`, `margin` narrower than the card, and keeps it on resize.
    fn track_description(&self, label: &NSTextField, margin: f64) {
        let ui = self.ivars().settings_ui.get();
        let card_width = ui.map_or(CONTENT_MAX_WIDTH, |ui| ui.card_width.get());
        label.setPreferredMaxLayoutWidth(card_width - margin);
        if let Some(ui) = ui {
            ui.descriptions.borrow_mut().push((label.retain(), margin));
        }
    }

    pub(super) fn settings_row(&self, section: &str, row: &Row, nested: bool) -> Retained<NSView> {
        let mtm = self.mtm();
        let ui = self.ivars().settings_ui.get();
        let card_width = ui.map_or(CONTENT_MAX_WIDTH, |ui| ui.card_width.get());
        let indent = if nested { form::NESTED_ROW_INDENT } else { 0.0 };
        let description = row.description.as_deref().map(|text| {
            let label = form::description_label(mtm, text);
            self.track_description(
                &label,
                form::description_margin(row.control.fittingSize().width) + indent,
            );
            label
        });
        let help = row.help.as_deref().map(|text| {
            let label = tr!("settings-help-label", setting = row.title.as_str());
            let button: Retained<NSView> = Retained::into_super(Retained::into_super(
                crate::ui::help_button::help_button(mtm, &label, text),
            ));
            button
        });
        let line = form::row_with_help(
            mtm,
            &row.title,
            help.as_deref(),
            description.as_deref(),
            &row.control,
            card_width,
            nested,
        );
        let line = if row.reveal {
            crate::ui::reveal::reveal_row(mtm, &line, &row.control)
        } else {
            line
        };
        if let Some(ui) = ui {
            ui.lines
                .borrow_mut()
                .push((section.to_owned(), row.title.clone(), line.clone()));
        }
        line
    }

    /// Scrolls to the section `section` of the shown pane, or to its row titled `row`, which is
    /// highlighted briefly.
    pub(super) fn reveal_settings_item(&self, section: &str, row: Option<&str>) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        if ui.pane.get().in_swift() && self.update_swift_settings(Some(section), Reread::Nothing) {
            return;
        }
        let line = row.and_then(|title| {
            ui.lines
                .borrow()
                .iter()
                .find(|(s, t, _)| s == section && t == title)
                .map(|(_, _, view)| view.clone())
        });
        let target = line.clone().or_else(|| {
            ui.sections
                .borrow()
                .iter()
                .find(|(id, _)| id == section)
                .map(|(_, view)| view.clone())
        });
        let Some(target) = target else {
            return;
        };
        if !ui.scroll.isHidden() {
            ui.document.layoutSubtreeIfNeeded();
            let frame = target.convertRect_toView(target.bounds(), Some(&ui.document));
            let visible = ui.scroll.contentView().bounds().size.height;
            let top = if line.is_some() {
                frame.origin.y - (visible - frame.size.height) / 2.0
            } else {
                frame.origin.y - PANE_TOP
            };
            let bottom = (ui.document.frame().size.height - visible).max(0.0);
            ui.scroll
                .contentView()
                .scrollToPoint(NSPoint::new(0.0, top.clamp(0.0, bottom)));
            ui.scroll.reflectScrolledClipView(&ui.scroll.contentView());
        }
        if let Some(line) = line {
            flash(&line);
        }
    }

    pub(crate) fn filter_list_details_shown(&self) -> bool {
        self.ivars()
            .settings_ui
            .get()
            .is_some_and(|ui| ui.filter_list_details.get())
    }

    pub(crate) fn toggle_filter_list_details(&self) {
        if let Some(ui) = self.ivars().settings_ui.get() {
            ui.filter_list_details.set(!ui.filter_list_details.get());
            self.refresh_settings_pane(Pane::Privacy);
        }
    }

    pub(super) fn settings_switch(&self, on: bool, action: Sel) -> Retained<NSView> {
        let switch = form::switch(self.mtm(), on, self, action);
        Retained::into_super(Retained::into_super(switch))
    }

    pub(super) fn settings_button(&self, title: &str, action: Sel) -> Retained<NSView> {
        self.settings_button_of(ButtonKind::Normal, title, action)
    }

    pub(super) fn settings_button_of(
        &self,
        kind: ButtonKind,
        title: &str,
        action: Sel,
    ) -> Retained<NSView> {
        let button = ui_button(self.mtm(), kind, title, self, action);
        Retained::into_super(Retained::into_super(button))
    }

    pub(super) fn settings_popup(
        &self,
        items: &[(&str, isize)],
        selected: usize,
        action: Sel,
    ) -> Retained<NSView> {
        let popup = form::popup(self.mtm(), items, selected, self, action, POPUP_WIDTH);
        form::fit_popup_width(&popup, POPUP_WIDTH, super::settings_panes::POPUP_MAX_WIDTH);
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }
}

/// Highlights `view` briefly.
fn flash(view: &NSView) {
    let mtm = view.mtm();
    let highlight = NSBox::new(mtm);
    highlight.setBoxType(NSBoxType::Custom);
    highlight.setTitlePosition(NSTitlePosition::NoTitle);
    highlight.setBorderWidth(0.0);
    highlight.setCornerRadius(HIGHLIGHT_CORNER_RADIUS);
    highlight.setFillColor(&fill::color(fill::SELECTED));
    highlight.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), view.bounds().size));
    highlight.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    view.addSubview_positioned_relativeTo(&highlight, NSWindowOrderingMode::Below, None);
    let fade = RcBlock::new(move |_timer: std::ptr::NonNull<NSTimer>| {
        let target = highlight.clone();
        let changes = RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes the current animation context.
            unsafe { context.as_ref() }
                .setDuration(crate::ui::animation_duration(HIGHLIGHT_FADE_SECONDS));
            target.animator().setAlphaValue(0.0);
        });
        let removed = highlight.clone();
        let done = RcBlock::new(move || removed.removeFromSuperview());
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&done));
    });
    // SAFETY: Adds a one-shot timer to the main run loop; the block keeps the highlight alive.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(HIGHLIGHT_SECONDS, false, &fade)
    };
}

#[cfg(test)]
mod tests {
    use super::{Location, Pane, parse_settings_url};

    #[test]
    fn parses_settings_urls() {
        let at = |pane, section: Option<&str>| {
            Some(Location {
                pane,
                section: section.map(str::to_owned),
            })
        };
        assert_eq!(
            parse_settings_url("noctis://settings"),
            at(Pane::General, None)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/"),
            at(Pane::General, None)
        );
        assert_eq!(
            parse_settings_url(" NOCTIS://settings/Privacy/ "),
            at(Pane::Privacy, None)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/site-permissions"),
            at(Pane::SitePermissions, None)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/agent#Prompts"),
            at(Pane::Agent, Some("prompts"))
        );
        assert_eq!(
            parse_settings_url("noctis://settings/terminal#"),
            at(Pane::Terminal, None)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/unknown"),
            at(Pane::General, None)
        );
        assert_eq!(parse_settings_url("noctis://settingsx"), None);
        assert_eq!(parse_settings_url("https://example.com"), None);
        assert_eq!(parse_settings_url("設定"), None);
    }
}
