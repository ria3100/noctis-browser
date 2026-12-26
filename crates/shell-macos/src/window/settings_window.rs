// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings, shown as an overlay below the toolbar: the category list where the sidebar is and the
//! selected pane where the page is. While open the address bar shows `noctis://settings/<pane>`, which also opens it.

use crate::swift_ui::settings::Reread;
use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibilityUnignoredChildren, NSResponder, NSView, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::layout::PAGE_MARGIN;
use super::sidebar::SIDEBAR_WIDTH;

/// Followed by the pane slug.
const SETTINGS_URL_PREFIX: &str = "noctis://settings";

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

define_class!(
    /// A browser window's content. While settings are open, accessibility reaches only them and
    /// what is in front of them; the toolbar is outside this view and stays reachable.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindowContent"]
    pub(crate) struct WindowContent;

    unsafe impl NSObjectProtocol for WindowContent {}

    impl WindowContent {
        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Option<Retained<NSArray>> {
            match super::controller_for_view(self).and_then(|c| c.uncovered_by_settings()) {
                Some(views) => {
                    // SAFETY: The array holds views, which are accessibility objects.
                    Some(unsafe { NSAccessibilityUnignoredChildren(&views) })
                }
                // SAFETY: Calls NSView's own accessibilityChildren.
                None => unsafe { msg_send![super(self), accessibilityChildren] },
            }
        }
    }
);

impl WindowContent {
    pub(super) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        // SAFETY: WindowContent is an NSView subclass without ivars; initWithFrame: is NSView's
        // designated initializer.
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame] }
    }
}

pub(crate) struct SettingsUi {
    overlay: Retained<SettingsOverlay>,
    /// Overlay background; its translucency follows window activity.
    backdrop: Retained<NSVisualEffectView>,
    /// Category column width, matched to the sidebar width when opened.
    nav_width: Cell<f64>,
    /// Where the pane is in the window, beside the category column and the agent column.
    page: Cell<NSRect>,
    /// Height at the pane's top that a confirmation covers.
    covered_top: Cell<f64>,
    pane: Cell<Pane>,
    /// The screen over the whole overlay: the category column and the panes.
    screen: RefCell<Option<crate::swift_ui::SwiftView>>,
    /// Slow values the screen was last sent; dropped when settings close.
    slow: RefCell<crate::swift_ui::settings::SlowValues>,
    /// Counts the requests for settings.
    opening: Cell<u64>,
    /// The space the site permissions pane shows; the window's space until one is chosen there,
    /// and again each time the pane is shown.
    permissions_space: RefCell<Option<crate::space::SpaceId>>,
}

/// The settings screen's width in an area of `size` below the toolbar, and the pane's frame there.
/// The agent column takes its width from the pane, which can shrink to nothing as the page can.
fn settings_frames(size: NSSize, nav_width: f64, chat_width: f64) -> (f64, NSRect) {
    let right = if chat_width > 0.0 {
        size.width - PAGE_MARGIN - chat_width
    } else {
        size.width
    };
    let page = NSRect::new(
        NSPoint::new(nav_width, PAGE_MARGIN),
        NSSize::new(
            (right - PAGE_MARGIN - nav_width).max(0.0),
            (size.height - PAGE_MARGIN).max(0.0),
        ),
    );
    (right.max(nav_width), page)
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
        SettingsUi {
            overlay,
            backdrop,
            nav_width: Cell::new(SIDEBAR_WIDTH),
            page: Cell::default(),
            covered_top: Cell::default(),
            pane: Cell::new(Pane::General),
            screen: RefCell::new(None),
            slow: RefCell::default(),
            opening: Cell::default(),
            permissions_space: RefCell::new(None),
        }
    }

    /// Opens settings on `pane` and scrolls to its section `section`.
    pub(crate) fn open_settings_at(&self, pane: Pane, section: Option<&str>) {
        self.open_settings(Some(pane));
        if let Some(section) = section {
            self.reveal_settings_section(section);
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
        if !self.add_settings_screen(ui) {
            eprintln!("noctis: could not make the settings screen");
            return;
        }
        if !ivars.settings_visible.get() {
            ivars.settings_visible.set(true);
            ivars.settings_focus.replace(self.remember_focus());
            // Same width as the sidebar, but wide enough for names even when compact or hidden.
            ui.nav_width
                .set(ivars.sidebar_width.get().max(SIDEBAR_WIDTH));
            root.addSubview(&ui.overlay);
            self.layout_content();
            self.refresh_chrome_backdrop_for_settings();
            window.makeFirstResponder(Some(&*ui.overlay));
        }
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
            ui.slow.take();
        }
        self.layout_content();
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        self.return_focus(ivars.settings_focus.take(), focus_was_in);
    }

    /// The open settings and the views in front of them; `None` while settings are closed.
    fn uncovered_by_settings(&self) -> Option<Retained<NSArray>> {
        if !self.settings_visible() {
            return None;
        }
        let overlay = &self.ivars().settings_ui.get()?.overlay;
        let root = self.ivars().window.get()?.contentView()?;
        let views: Vec<Retained<AnyObject>> = root
            .subviews()
            .into_iter()
            .skip_while(|view| !crate::ui::is_same_object(&**view, &**overlay))
            .map(Into::into)
            .collect();
        Some(NSArray::from_retained_slice(&views))
    }

    /// Lays out the overlay below the toolbar (`height` is the height below the toolbar) and the
    /// screen in it, which leaves room for the agent column as the page does.
    pub(super) fn layout_settings_overlay(&self, width: f64, height: f64) {
        if !self.settings_visible() {
            return;
        }
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        self.keep_in_front_of_settings();
        let origin = NSPoint::new(0.0, 0.0);
        ui.overlay
            .setFrame(NSRect::new(origin, NSSize::new(width, height)));
        let (screen_width, page) = settings_frames(
            NSSize::new(width, height),
            ui.nav_width.get(),
            self.chat_column_width(),
        );
        if let Some(screen) = ui.screen.borrow().as_ref() {
            screen
                .view
                .setFrame(NSRect::new(origin, NSSize::new(screen_width, height)));
        }
        ui.page.set(page);
    }

    /// Where the shown pane is in the window; `None` while settings are closed.
    pub(super) fn settings_page_area(&self) -> Option<NSRect> {
        if !self.settings_visible() {
            return None;
        }
        Some(self.ivars().settings_ui.get()?.page.get())
    }

    /// Keeps the agent column and the confirmation bar in front of the open settings.
    pub(super) fn keep_in_front_of_settings(&self) {
        let ivars = self.ivars();
        if !self.settings_visible() {
            return;
        }
        let Some(root) = ivars.window.get().and_then(|w| w.contentView()) else {
            return;
        };
        let front: Vec<Retained<NSView>> = [
            ivars.chat_panel.get().map(|panel| {
                let view: &NSView = panel.view();
                view.retain()
            }),
            ivars.chat_divider.get().cloned(),
            self.approval_bar_view(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let shown = root.subviews().to_vec();
        let mut order: Vec<Retained<NSView>> = shown
            .iter()
            .filter(|view| !front.contains(view))
            .cloned()
            .collect();
        order.extend(front);
        if order != shown {
            root.setSubviews(&NSArray::from_retained_slice(&order));
        }
    }

    /// Starts the shown pane below the confirmation over it.
    pub(super) fn uncover_settings_page(&self) {
        let Some(page) = self.settings_page_area() else {
            return;
        };
        let covered = self.approval_bar_frame().map_or(0.0, |bar| {
            (page.origin.y + page.size.height - bar.origin.y).max(0.0)
        });
        if let Some(ui) = self.ivars().settings_ui.get()
            && (ui.covered_top.replace(covered) - covered).abs() >= 0.5
        {
            self.refresh_swift_settings();
        }
    }

    pub(crate) fn settings_covered_top(&self) -> f64 {
        self.ivars()
            .settings_ui
            .get()
            .map_or(0.0, |ui| ui.covered_top.get())
    }

    pub(super) fn show_settings_address(&self) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        let pane = ui.pane.get();
        if let Some(address_bar) = self.ivars().address_bar.get() {
            address_bar.setStringValue(&NSString::from_str(&pane.url()));
        }
        self.refresh_window_title();
    }

    /// The window's title while settings are open.
    pub(super) fn settings_window_title(&self) -> Option<String> {
        self.settings_visible()
            .then(|| tr!("settings-window-title", pane = self.settings_pane().title()))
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

    /// Puts the screen over the overlay's backdrop, once per window; false if it could not be
    /// made.
    fn add_settings_screen(&self, ui: &SettingsUi) -> bool {
        if ui.screen.borrow().is_some() {
            return true;
        }
        let Some(swift) = crate::swift_ui::settings::make(self, &mut ui.slow.borrow_mut()) else {
            return false;
        };
        ui.overlay.addSubview_positioned_relativeTo(
            &swift.view,
            NSWindowOrderingMode::Above,
            Some(&ui.backdrop),
        );
        swift.placed_by_frame();
        ui.screen.replace(Some(swift));
        true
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
            .map_or(SIDEBAR_WIDTH, |ui| ui.nav_width.get())
    }

    /// Sends the settings screen, if shown, the current values.
    pub(crate) fn refresh_swift_settings(&self) {
        self.update_swift_settings(None, Reread::Nothing);
    }

    /// Nothing is built while settings are closed; opening them sends the current values.
    fn update_swift_settings(&self, reveal: Option<&str>, reread: Reread) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        let screen = ui.screen.borrow();
        let Some(swift) = screen.as_ref() else {
            return;
        };
        if !self.settings_visible() {
            return;
        }
        let snapshot =
            crate::swift_ui::settings::snapshot(self, reveal, &mut ui.slow.borrow_mut(), reread);
        swift.update(&snapshot);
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

    /// Sends the screen the current values of `pane`.
    pub(crate) fn refresh_settings_pane(&self, pane: Pane) {
        self.update_swift_settings(None, Reread::Pane(pane));
    }

    pub(crate) fn settings_window(&self) -> Option<Retained<NSWindow>> {
        if self.settings_visible() {
            self.ivars().window.get().cloned()
        } else {
            None
        }
    }

    pub(crate) fn show_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        ui.pane.set(pane);
        self.show_settings_address();
        if pane == Pane::SitePermissions {
            ui.permissions_space.replace(None);
        }
        self.update_swift_settings(None, Reread::Pane(pane));
    }

    /// Scrolls to the section `section` of the shown pane.
    fn reveal_settings_section(&self, section: &str) {
        self.update_swift_settings(Some(section), Reread::Nothing);
    }
}

#[cfg(test)]
mod tests {
    use super::{Location, PAGE_MARGIN, Pane, parse_settings_url, settings_frames};
    use objc2_foundation::NSSize;

    #[test]
    fn the_agent_column_takes_its_width_from_the_settings_pane() {
        let size = NSSize::new(1200.0, 760.0);
        let (screen, page) = settings_frames(size, 240.0, 0.0);
        assert_eq!(screen, 1200.0);
        assert_eq!(page.size.width, 1200.0 - 240.0 - PAGE_MARGIN);
        let (screen, page) = settings_frames(size, 240.0, 360.0);
        assert_eq!(screen, 1200.0 - 360.0 - PAGE_MARGIN);
        assert_eq!(page.size.width, screen - 240.0 - PAGE_MARGIN);
        assert_eq!(page.origin.y + page.size.height, 760.0);
    }

    #[test]
    fn a_pane_without_room_shrinks_to_nothing_beside_the_categories() {
        let (screen, page) = settings_frames(NSSize::new(500.0, 400.0), 240.0, 360.0);
        assert_eq!(screen, 240.0);
        assert_eq!(page.size.width, 0.0);
    }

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
