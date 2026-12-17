// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings, shown as an overlay below the toolbar: the pane list where the sidebar is and the selected
//! pane where the page is. While open the address bar shows `noctis://settings/<pane>`, which also opens it.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSLayoutConstraintOrientation, NSPopUpButton, NSResponder,
    NSScrollView, NSStackView, NSSwitch, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectView, NSWindow,
};
use objc2_foundation::{NSEdgeInsets, NSObject, NSSize, NSString};

use super::WindowController;
use super::address_bar::ADDRESS_BAR_FILL_ALPHA;
use super::layout::{PAGE_CORNER_RADIUS, PAGE_MARGIN};
use super::settings::{Theme, TranslationEngine, search_engine, translation_engine};
use super::sidebar::{ACTIVE_ROW_DARK_FILL_ALPHA, SIDEBAR_WIDTH, TAB_ROW_CORNER_RADIUS};
use crate::cocoa::{TargetAction, button};
use crate::ui::{FlippedView, secondary_symbol_button, symbol_image};
use objc2_app_kit::NSLayoutConstraint;

/// Horizontal inset of the pane list (its width follows the sidebar width when opened).
const NAV_INSET: f64 = 10.0;

/// Trailing inset of the close button.
const NAV_CLOSE_TRAILING: f64 = 14.0;

/// Top/leading inset and font size of the Settings title.
const NAV_TITLE_TOP: f64 = 14.0;
const NAV_TITLE_LEADING: f64 = 18.0;
const NAV_TITLE_FONT_SIZE: f64 = 17.0;

/// Top of the pane list.
const NAV_TOP: f64 = 50.0;

/// Followed by the pane slug.
const SETTINGS_URL_PREFIX: &str = "noctis://settings";

/// Pane list row height and spacing.
const NAV_ROW_HEIGHT: f64 = 30.0;
const NAV_ROW_SPACING: f64 = 2.0;

/// Insets of the right side.
const PANE_INSET: f64 = 28.0;
const PANE_TOP: f64 = 24.0;

/// Pane title font size, section heading font size, heading-to-card gap, and card spacing.
const PANE_TITLE_FONT_SIZE: f64 = 20.0;
const SECTION_TITLE_FONT_SIZE: f64 = 13.0;
const SECTION_TITLE_GAP: f64 = 6.0;
const SECTION_SPACING: f64 = 22.0;

/// Top of the site permissions list (below the title).
const PERMISSIONS_TOP: f64 = 64.0;

/// Card fill (opacity relative to the label color) and corner radius.
const CARD_FILL_ALPHA: f64 = 0.05;
const CARD_CORNER_RADIUS: f64 = 10.0;

/// Card row minimum height, vertical/horizontal insets, and description font size.
const ROW_MIN_HEIGHT: f64 = 44.0;
const ROW_VERTICAL_INSET: f64 = 10.0;
const ROW_HORIZONTAL_INSET: f64 = 14.0;
const ROW_DESCRIPTION_FONT_SIZE: f64 = 11.0;

/// Popup button width.
const POPUP_WIDTH: f64 = 200.0;

/// Gap between a row's label and its control.
const ROW_SPACING: f64 = 16.0;

/// Cards fill the right side's width but never shrink below this.
const CARD_MIN_WIDTH: f64 = 480.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pane {
    General,
    Appearance,
    Tabs,
    Agent,
    Privacy,
    Extensions,
    SitePermissions,
}

impl Pane {
    const ALL: [Self; 7] = [
        Self::General,
        Self::Appearance,
        Self::Tabs,
        Self::Agent,
        Self::Privacy,
        Self::Extensions,
        Self::SitePermissions,
    ];

    fn title(self) -> String {
        match self {
            Self::General => tr!("settings-pane-general"),
            Self::Appearance => tr!("settings-pane-appearance"),
            Self::Tabs => tr!("settings-pane-tabs"),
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
            Self::Agent => "sparkles",
            Self::Privacy => "hand.raised",
            Self::Extensions => "puzzlepiece.extension",
            Self::SitePermissions => "checkmark.shield",
        }
    }

    /// Pane name in the URL (`noctis://settings/<slug>`).
    fn slug(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Tabs => "tabs",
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

/// The pane to open if the address bar input is a settings URL (bare or unknown panes open General);
/// `None` if it is not a settings URL.
pub(crate) fn parse_settings_url(input: &str) -> Option<Pane> {
    let input = input.trim();
    let rest = input
        .get(..SETTINGS_URL_PREFIX.len())
        .filter(|head| head.eq_ignore_ascii_case(SETTINGS_URL_PREFIX))
        .map(|_| &input[SETTINGS_URL_PREFIX.len()..])?;
    let slug = match rest.strip_prefix('/') {
        Some(slug) => slug.trim_end_matches('/'),
        None if rest.is_empty() => "",
        None => return None,
    };
    Some(
        Pane::ALL
            .into_iter()
            .find(|pane| pane.slug().eq_ignore_ascii_case(slug))
            .unwrap_or(Pane::General),
    )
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
    nav: Vec<(Retained<NSBox>, Retained<NSButton>)>,
    plate: Retained<NSView>,
    scroll: Retained<NSScrollView>,
    document: Retained<FlippedView>,
    /// Site permissions title and list, created on first selection.
    permissions: RefCell<
        Option<(
            Retained<NSView>,
            crate::site_permissions_window::SitePermissionsPage,
        )>,
    >,
    pane: Cell<Pane>,
    card_width: Cell<f64>,
    /// Row descriptions and their control widths, for updating the wrap width when the card resizes.
    descriptions: RefCell<Vec<(Retained<NSTextField>, f64)>>,
}

pub(super) struct Row {
    pub(super) title: String,
    pub(super) description: Option<String>,
    pub(super) control: Retained<NSView>,
}

/// Wrap width of a description: card width minus row insets, label-control gap and control width.
fn description_width(card_width: f64, control_width: f64) -> f64 {
    card_width - ROW_HORIZONTAL_INSET * 2.0 - ROW_SPACING - control_width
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
        self.make_settings_nav_header(&nav_column);
        let nav = self.make_settings_nav(&nav_column);

        let plate_box = NSBox::new(mtm);
        plate_box.setBoxType(NSBoxType::Custom);
        plate_box.setTitlePosition(NSTitlePosition::NoTitle);
        plate_box.setBorderWidth(0.0);
        plate_box.setCornerRadius(PAGE_CORNER_RADIUS);
        plate_box.setFillColor(&NSColor::windowBackgroundColor());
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
            plate,
            scroll,
            document,
            permissions: RefCell::new(None),
            pane: Cell::new(Pane::General),
            card_width: Cell::new(CARD_MIN_WIDTH),
            descriptions: RefCell::new(Vec::new()),
        }
    }

    fn make_settings_nav_header(&self, column: &NSView) {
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
        for constraint in [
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
    }

    fn make_settings_nav(&self, column: &NSView) -> Vec<(Retained<NSBox>, Retained<NSButton>)> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(NAV_ROW_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        column.addSubview(&stack);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor_constant(&column.topAnchor(), NAV_TOP),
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
        row.setCornerRadius(TAB_ROW_CORNER_RADIUS);
        row.setFillColor(&NSColor::clearColor());
        row.setContentViewMargins(NSSize::new(0.0, 0.0));
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        let button = button(mtm, title, self, sel!(settingsPaneSelected:));
        button.setBordered(false);
        button.setImage(symbol_image(symbol, title).as_deref());
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        button.setAlignment(objc2_app_kit::NSTextAlignment::Left);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = row.contentView().expect("NSBox has a content view");
        inner.addSubview(&button);
        for constraint in [
            row.heightAnchor().constraintEqualToConstant(NAV_ROW_HEIGHT),
            button
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&inner.leadingAnchor(), 8.0),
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

    pub(crate) fn open_agent_settings(&self) {
        self.open_settings(Some(Pane::Agent));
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
        if !ivars.settings_visible.get() {
            ivars.settings_visible.set(true);
            // Same width as the sidebar, but wide enough for names even when compact or hidden.
            ui.nav_width
                .setConstant(ivars.sidebar_width.get().max(SIDEBAR_WIDTH));
            root.addSubview(&ui.overlay);
            self.layout_content();
            self.refresh_chrome_backdrop_for_settings();
            window.makeFirstResponder(Some(&*ui.overlay));
        }
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        self.show_settings_pane(pane.unwrap_or_else(|| ui.pane.get()));
    }

    pub(crate) fn close_settings(&self) {
        let ivars = self.ivars();
        if !ivars.settings_visible.get() {
            return;
        }
        ivars.settings_visible.set(false);
        if let Some(ui) = ivars.settings_ui.get() {
            ui.overlay.removeFromSuperview();
        }
        self.layout_content();
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        if let Some(window) = ivars.window.get() {
            match self.active_web_view() {
                Some(web_view) => window.makeFirstResponder(Some(&web_view)),
                None => window.makeFirstResponder(None),
            };
        }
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
            let card_width = Self::settings_card_width(ui);
            if (card_width - ui.card_width.get()).abs() >= 1.0 {
                ui.card_width.set(card_width);
                for (description, control_width) in ui.descriptions.borrow().iter() {
                    description
                        .setPreferredMaxLayoutWidth(description_width(card_width, *control_width));
                }
            }
        }
    }

    fn settings_card_width(ui: &SettingsUi) -> f64 {
        ui.overlay.layoutSubtreeIfNeeded();
        (ui.plate.bounds().size.width - PANE_INSET * 2.0).max(CARD_MIN_WIDTH)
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

    /// Rebuilds `pane` if it is shown, keeping the scroll position.
    pub(crate) fn refresh_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        if !self.settings_visible() || ui.pane.get() != pane {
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

    fn show_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        ui.pane.set(pane);
        self.show_settings_address();
        for ((row, button), candidate) in ui.nav.iter().zip(Pane::ALL) {
            let selected = candidate == pane;
            let (fill, tint) = if selected {
                (
                    crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ACTIVE_ROW_DARK_FILL_ALPHA),
                    NSColor::labelColor(),
                )
            } else {
                (NSColor::clearColor(), NSColor::secondaryLabelColor())
            };
            row.setFillColor(&fill);
            button.setContentTintColor(Some(&tint));
        }
        let permissions = pane == Pane::SitePermissions;
        ui.scroll.setHidden(permissions);
        if permissions {
            self.show_site_permissions_pane(ui);
            return;
        }
        if let Some((holder, _)) = ui.permissions.borrow().as_ref() {
            holder.setHidden(true);
        }
        for view in &ui.document.subviews() {
            view.removeFromSuperview();
        }
        ui.descriptions.borrow_mut().clear();
        ui.card_width.set(Self::settings_card_width(ui));
        let stack = self.settings_pane_view(pane);
        ui.document.addSubview(&stack);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor(&ui.document.topAnchor()),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor(&ui.document.leadingAnchor()),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor(&ui.document.trailingAnchor()),
            stack
                .bottomAnchor()
                .constraintEqualToAnchor(&ui.document.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
    }

    fn show_site_permissions_pane(&self, ui: &SettingsUi) {
        let space = self.library_space();
        let mut permissions = ui.permissions.borrow_mut();
        if let Some((holder, page)) = permissions.as_ref() {
            holder.setHidden(false);
            page.show_space(&space);
            return;
        }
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
        holder.addSubview(&list);
        pin(
            &list,
            &holder,
            (PERMISSIONS_TOP, PANE_INSET, PANE_INSET, PANE_INSET),
        );
        for constraint in [
            title
                .topAnchor()
                .constraintEqualToAnchor_constant(&holder.topAnchor(), PANE_TOP),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&holder.leadingAnchor(), PANE_INSET),
        ] {
            constraint.setActive(true);
        }
        // The list uses Auto Layout, so add it after its container's size is known.
        ui.overlay.layoutSubtreeIfNeeded();
        let page = crate::site_permissions_window::make_page(mtm, &space);
        page.view.setFrame(list.bounds());
        page.view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        list.addSubview(&page.view);
        *permissions = Some((holder, page));
    }

    fn settings_pane_view(&self, pane: Pane) -> Retained<NSStackView> {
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
        let title = NSTextField::labelWithString(&NSString::from_str(&pane.title()), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(PANE_TITLE_FONT_SIZE)));
        stack.addArrangedSubview(&title);
        for (heading, rows) in self.settings_sections(pane) {
            let section = self.settings_section(heading.as_deref(), rows);
            stack.addArrangedSubview(&section);
            section
                .widthAnchor()
                .constraintEqualToAnchor_constant(&stack.widthAnchor(), -PANE_INSET * 2.0)
                .setActive(true);
        }
        stack
    }

    fn appearance_sections(&self) -> Vec<(Option<String>, Vec<Row>)> {
        vec![
            (
                None,
                vec![Row {
                    title: tr!("settings-theme"),
                    description: Some(tr!("settings-theme-description")),
                    control: self.theme_popup(),
                }],
            ),
            (
                Some(tr!("settings-sidebar-widgets")),
                self.widget_settings_rows(),
            ),
            (Some(tr!("settings-clock")), self.clock_settings_rows()),
        ]
    }

    fn settings_sections(&self, pane: Pane) -> Vec<(Option<String>, Vec<Row>)> {
        match pane {
            Pane::General => vec![
                (None, self.language_rows()),
                (
                    Some(tr!("settings-search")),
                    vec![Row {
                        title: tr!("settings-search-engine"),
                        description: Some(tr!("settings-search-engine-description")),
                        control: self.search_engine_popup(),
                    }],
                ),
                (
                    Some(tr!("settings-translation")),
                    vec![Row {
                        title: tr!("settings-page-translation"),
                        description: Some(tr!("settings-page-translation-description")),
                        control: self.translation_popup(),
                    }],
                ),
                (
                    Some(tr!("settings-development")),
                    vec![Row {
                        title: tr!("settings-use-terminal"),
                        description: Some(tr!("settings-use-terminal-description")),
                        control: self.settings_switch(
                            super::settings::terminal_enabled(),
                            sel!(useTerminalChanged:),
                        ),
                    }],
                ),
                (
                    None,
                    vec![Row {
                        title: tr!("settings-tour"),
                        description: Some(tr!("settings-tour-description")),
                        control: self.settings_button(&tr!("settings-tour-show"), sel!(showTour:)),
                    }],
                ),
            ],
            Pane::Appearance => self.appearance_sections(),
            Pane::Tabs => vec![
                (
                    None,
                    vec![Row {
                        title: tr!("settings-tab-sleep"),
                        description: Some(tr!("settings-tab-sleep-description")),
                        control: self
                            .settings_switch(super::tab_sleep::enabled(), sel!(tabSleepChanged:)),
                    }],
                ),
                (None, self.site_stack_rows()),
                (Some(tr!("settings-new-tab")), self.new_tab_rows()),
            ],
            Pane::Extensions => self.extension_sections(),
            Pane::Agent => self.agent_settings_sections(),
            // The table is shown by show_site_permissions_pane.
            Pane::SitePermissions => Vec::new(),
            Pane::Privacy => vec![
                (
                    None,
                    vec![
                        Row {
                            title: tr!("settings-content-blocking"),
                            description: Some(tr!("settings-content-blocking-description")),
                            control: self.settings_switch(
                                crate::content_blocker::enabled(),
                                sel!(contentBlockingChanged:),
                            ),
                        },
                        self.cookie_consent_row(),
                    ],
                ),
                (
                    Some(tr!("settings-browsing-data")),
                    vec![
                        Row {
                            title: tr!("settings-cache"),
                            description: None,
                            control: self
                                .settings_button(&tr!("settings-clear"), sel!(clearCache:)),
                        },
                        Row {
                            title: tr!("settings-site-data"),
                            description: Some(tr!("settings-site-data-description")),
                            control: self
                                .settings_button(&tr!("settings-clear"), sel!(clearSiteData:)),
                        },
                    ],
                ),
            ],
        }
    }

    fn settings_section(&self, heading: Option<&str>, rows: Vec<Row>) -> Retained<NSView> {
        let mtm = self.mtm();
        let section = NSStackView::new(mtm);
        section.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        section.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        section.setSpacing(SECTION_TITLE_GAP);
        if let Some(heading) = heading {
            let label = NSTextField::labelWithString(&NSString::from_str(heading), mtm);
            label.setFont(Some(&NSFont::boldSystemFontOfSize(SECTION_TITLE_FONT_SIZE)));
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
            section.addArrangedSubview(&label);
        }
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
        let count = rows.len();
        for (index, row) in rows.into_iter().enumerate() {
            let view = self.settings_row(&row);
            list.addArrangedSubview(&view);
            view.widthAnchor()
                .constraintEqualToAnchor(&list.widthAnchor())
                .setActive(true);
            if index + 1 < count {
                let separator = NSBox::new(mtm);
                separator.setBoxType(NSBoxType::Separator);
                list.addArrangedSubview(&separator);
                separator
                    .widthAnchor()
                    .constraintEqualToAnchor_constant(
                        &list.widthAnchor(),
                        -ROW_HORIZONTAL_INSET * 2.0,
                    )
                    .setActive(true);
            }
        }
        let inner = card.contentView().expect("NSBox has a content view");
        inner.addSubview(&list);
        section.addArrangedSubview(&card);
        for constraint in [
            list.leadingAnchor()
                .constraintEqualToAnchor(&inner.leadingAnchor()),
            list.trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
            list.bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
            card.widthAnchor()
                .constraintEqualToAnchor(&section.widthAnchor()),
        ] {
            constraint.setActive(true);
        }
        Retained::into_super(section)
    }

    fn settings_row(&self, row: &Row) -> Retained<NSView> {
        let mtm = self.mtm();
        let title = NSTextField::labelWithString(&NSString::from_str(&row.title), mtm);
        let labels = NSStackView::new(mtm);
        labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        labels.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        labels.setSpacing(2.0);
        labels.addArrangedSubview(&title);
        if let Some(text) = &row.description {
            let description = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
            // Set the wrap width up front, or the wrapped height comes out wrong.
            let control_width = row.control.fittingSize().width;
            let card_width = self
                .ivars()
                .settings_ui
                .get()
                .map_or(CARD_MIN_WIDTH, |ui| ui.card_width.get());
            description.setPreferredMaxLayoutWidth(description_width(card_width, control_width));
            if let Some(ui) = self.ivars().settings_ui.get() {
                ui.descriptions
                    .borrow_mut()
                    .push((description.clone(), control_width));
            }
            description.setFont(Some(&NSFont::systemFontOfSize(ROW_DESCRIPTION_FONT_SIZE)));
            description.setTextColor(Some(&NSColor::secondaryLabelColor()));
            description.setContentCompressionResistancePriority_forOrientation(
                250.0,
                NSLayoutConstraintOrientation::Horizontal,
            );
            labels.addArrangedSubview(&description);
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
                .constraintGreaterThanOrEqualToAnchor_constant(
                    &line.topAnchor(),
                    ROW_VERTICAL_INSET,
                ),
            labels
                .bottomAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &line.bottomAnchor(),
                    -ROW_VERTICAL_INSET,
                ),
            labels
                .centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
            labels
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &row.control.leadingAnchor(),
                    -ROW_SPACING,
                ),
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

    pub(super) fn settings_switch(&self, on: bool, action: Sel) -> Retained<NSView> {
        let switch = NSSwitch::new(self.mtm());
        switch.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        switch.set_target_action(self, action);
        Retained::into_super(Retained::into_super(switch))
    }

    pub(super) fn settings_button(&self, title: &str, action: Sel) -> Retained<NSView> {
        let button = button(self.mtm(), title, self, action);
        Retained::into_super(Retained::into_super(button))
    }

    pub(super) fn settings_popup(
        &self,
        items: &[(&str, isize)],
        selected: usize,
        action: Sel,
    ) -> Retained<NSView> {
        let popup = NSPopUpButton::new(self.mtm());
        for (title, tag) in items {
            popup.addItemWithTitle(&NSString::from_str(title));
            if let Some(item) = popup.lastItem() {
                item.setTag(*tag);
            }
        }
        popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        popup.set_target_action(self, action);
        popup
            .widthAnchor()
            .constraintEqualToConstant(POPUP_WIDTH)
            .setActive(true);
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }

    fn language_rows(&self) -> Vec<Row> {
        let chosen = crate::i18n::chosen_language();
        let system = tr!("settings-language-system");
        let mut items: Vec<(&str, isize)> = vec![(&system, -1)];
        items.extend(
            crate::i18n::LANGUAGES
                .iter()
                .zip(0..)
                .map(|((_, name), tag)| (*name, tag)),
        );
        let selected = chosen
            .and_then(|code| crate::i18n::LANGUAGES.iter().position(|(c, _)| *c == code))
            .map_or(0, |index| index + 1);
        let popup = self.settings_popup(&items, selected, sel!(languageChanged:));
        // The setting is per user, so a temporary profile leaves it alone.
        if crate::profile::is_temporary()
            && let Some(popup) = popup.downcast_ref::<NSPopUpButton>()
        {
            popup.setEnabled(false);
        }
        let mut rows = vec![Row {
            title: tr!("settings-language"),
            description: Some(tr!("settings-language-description")),
            control: popup,
        }];
        if crate::i18n::restart_needed() {
            rows.push(Row {
                title: tr!("settings-language-restart-title"),
                description: None,
                control: self.settings_button(&tr!("settings-language-restart"), sel!(restartApp:)),
            });
        }
        rows
    }

    /// The terminal row only while the bottom terminal is in use.
    fn new_tab_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if super::settings::terminal_enabled() {
            rows.push(Row {
                title: tr!("settings-new-tab-terminal"),
                description: Some(tr!("settings-new-tab-terminal-description")),
                control: self.settings_switch(
                    super::settings::new_tab_opens_terminal(),
                    sel!(newTabTerminalChanged:),
                ),
            });
        }
        rows.push(Row {
            title: tr!("settings-new-tab-agent"),
            description: Some(tr!("settings-new-tab-agent-description")),
            control: self.settings_switch(
                super::settings::new_tab_opens_agent(),
                sel!(newTabAgentChanged:),
            ),
        });
        rows
    }

    fn search_engine_popup(&self) -> Retained<NSView> {
        let current = search_engine();
        let items: Vec<(&str, isize)> = noctis_core::SearchEngine::ALL
            .iter()
            .map(|engine| (engine.name(), 0))
            .collect();
        let selected = noctis_core::SearchEngine::ALL
            .iter()
            .position(|engine| *engine == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(searchEngineChanged:))
    }

    fn translation_popup(&self) -> Retained<NSView> {
        let current = translation_engine();
        let titles: Vec<String> = TranslationEngine::ALL.iter().map(|e| e.title()).collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|title| (title.as_str(), 0)).collect();
        let selected = TranslationEngine::ALL
            .iter()
            .position(|engine| *engine == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(translationEngineChanged:))
    }

    fn theme_popup(&self) -> Retained<NSView> {
        let current = Theme::load();
        let titles: Vec<(String, isize)> = Theme::ALL
            .iter()
            .map(|theme| (theme.title(), theme.tag()))
            .collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|(t, tag)| (t.as_str(), *tag)).collect();
        let selected = Theme::ALL.iter().position(|t| *t == current).unwrap_or(0);
        self.settings_popup(&items, selected, sel!(themeChanged:))
    }
}

#[cfg(test)]
mod tests {
    use super::{Pane, parse_settings_url};

    #[test]
    fn parses_settings_urls() {
        assert_eq!(parse_settings_url("noctis://settings"), Some(Pane::General));
        assert_eq!(
            parse_settings_url("noctis://settings/"),
            Some(Pane::General)
        );
        assert_eq!(
            parse_settings_url(" NOCTIS://settings/Privacy/ "),
            Some(Pane::Privacy)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/site-permissions"),
            Some(Pane::SitePermissions)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/unknown"),
            Some(Pane::General)
        );
        assert_eq!(parse_settings_url("noctis://settingsx"), None);
        assert_eq!(parse_settings_url("https://example.com"), None);
        assert_eq!(parse_settings_url("設定"), None);
    }
}
