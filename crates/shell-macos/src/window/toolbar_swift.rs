// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The toolbar's buttons and the address bar's content drawn in Swift.
//! Rust decides what they show and runs their actions; menus and popovers open from an anchor
//! view placed over the clicked button.

use std::cell::{Cell, OnceCell, RefCell};

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSLayoutConstraint, NSMenu, NSResponder, NSTextField, NSToolbarItem, NSView};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use super::address_bar::TranslateButton;
use super::toolbar::{
    ITEM_BACK, ITEM_CHAT, ITEM_FORWARD, ITEM_MORE, ITEM_NAVIGATION, ITEM_RELOAD, ITEM_SIDEBAR,
    MORE_MENU_GAP,
};
use super::toolbar_fit::{Dropped, Items, ToolbarFit};
use super::toolbar_state::ToolbarSnapshot;
use super::translation::Translation;
use super::{WindowController, controller_for_window};
use crate::swift_ui::contract::{
    Action, AddressBar, AddressIcon, AddressTint, ToolbarAction, ToolbarButton, ToolbarButtons,
};
use crate::swift_ui::{CommandOwner, SwiftView};
use crate::ui::tokens::spacing;

/// Matches `toolbar_button`, which the downloads button uses.
const BUTTON_SIDE: f64 = 29.0;

const NAVIGATION_SPACING: f64 = spacing::TIGHT;

const SIDEBAR_BUTTON_SPACING: f64 = spacing::SMALL;

/// An address bar icon with the space around it.
const ADDRESS_ICON_WIDTH: f64 = 23.0;

const ADDRESS_TEXT_MIN_WIDTH: f64 = 70.0;

const OVERFLOW_SYMBOL: &str = "chevron.right.2";

const EXTENSION_SPACING: f64 = spacing::TIGHT;

/// Pixels of an extension's icon sent to Swift (16 points at 2x).
const EXTENSION_ICON_PIXELS: f64 = 32.0;

const EXTENSIONS_ID: &str = "extensions";

/// Prefix of an extension button's ID; the rest is the extension's ID.
const EXTENSION_PREFIX: &str = "extension:";

const SECURITY_ID: &str = "security";

/// Prefix of a Split View pane button's ID; the rest is its tag (`split_pane_navigation`).
const PANE_PREFIX: &str = "split:";

/// One toolbar item's row of buttons, and what it shows.
struct ToolbarRow {
    view: SwiftView,
    shown: RefCell<ToolbarButtons>,
    /// The row's width; the toolbar does not follow the view's own size when buttons hide.
    width: Retained<NSLayoutConstraint>,
}

impl ToolbarRow {
    fn update(&self, row: ToolbarButtons) {
        if *self.shown.borrow() != row {
            self.view.update(&row);
            self.width.setConstant(row_width(&row));
            *self.shown.borrow_mut() = row;
        }
    }
}

/// The width of all of `row`'s buttons and the spaces between them, as Swift lays them out.
/// Hidden buttons keep their room, so hiding back, forward and reload in Split View does not let
/// the toolbar move the sidebar button.
fn row_width(row: &ToolbarButtons) -> f64 {
    let count = row.buttons.len();
    let spaces: f64 = row
        .buttons
        .iter()
        .take(count.saturating_sub(1))
        .map(|b| b.space_after.unwrap_or(row.spacing))
        .sum();
    #[expect(clippy::cast_precision_loss, reason = "a handful of buttons")]
    let buttons = count as f64 * BUTTON_SIDE;
    buttons + spaces
}

/// A Split View pane's back, forward and reload buttons.
pub(crate) struct PaneRow(ToolbarRow);

impl PaneRow {
    /// Syncs pane `side`'s buttons with its page.
    pub(super) fn refresh(&self, side: usize, web_view: &objc2_web_kit::WKWebView) {
        self.0.update(pane_row(side, Some(web_view)));
    }
}

#[derive(Default)]
pub(crate) struct ToolbarSwift {
    navigation: OnceCell<ToolbarRow>,
    extensions: OnceCell<ToolbarRow>,
    chat: OnceCell<ToolbarRow>,
    chat_item: OnceCell<Retained<NSToolbarItem>>,
    more: OnceCell<(ToolbarRow, Retained<NSMenu>)>,
    address: OnceCell<SwiftView>,
    address_shown: RefCell<Option<AddressBar>>,
    /// Placed over the clicked button for menus and popovers.
    anchor: OnceCell<Retained<ToolbarAnchor>>,
    /// Whether Split View hides back, forward and reload.
    split: Cell<bool>,
    fit: Cell<ToolbarFit>,
    has_downloads: Cell<bool>,
    has_extensions: Cell<bool>,
}

define_class!(
    /// Marks where a menu or popover opens over a Swift button. It takes no clicks and is not an
    /// accessibility element, so it can stay in place after the menu closes.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisToolbarAnchor"]
    struct ToolbarAnchor;

    impl ToolbarAnchor {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }
    }
);

define_class!(
    /// Toolbar item hosting a Swift row; validating it refreshes back, forward and reload.
    #[unsafe(super(NSToolbarItem, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSwiftToolbarItem"]
    struct SwiftToolbarItem;

    impl SwiftToolbarItem {
        #[unsafe(method(validate))]
        fn validate(&self) {
            if let Some(controller) = self
                .view()
                .and_then(|view| view.window())
                .and_then(|window| controller_for_window(&window))
            {
                controller.refresh_swift_navigation();
            }
        }
    }
);

impl WindowController {
    fn toolbar_swift(&self) -> &ToolbarSwift {
        &self.ivars().toolbar_swift
    }

    /// The toolbar item for `identifier` drawn in Swift; None for items Swift does not draw, or
    /// if it could not be made.
    pub(super) fn make_swift_toolbar_item(
        &self,
        identifier: &NSString,
    ) -> Option<Retained<NSToolbarItem>> {
        let swift = self.toolbar_swift();
        let id = identifier.to_string();
        let (row, label, cell) = match id.as_str() {
            ITEM_NAVIGATION => (
                self.navigation_row(),
                tr!("window-toolbar-navigation"),
                &swift.navigation,
            ),
            super::extension_toolbar::ITEM_EXTENSIONS => (
                self.extensions_row(),
                tr!("extensions-toolbar"),
                &swift.extensions,
            ),
            ITEM_CHAT => (self.chat_row(), tr!("window-agent"), &swift.chat),
            ITEM_MORE => {
                let row = self.make_toolbar_row(more_row(self.toolbar_overflows()))?;
                let view = row.view.view.clone();
                let _ = swift.more.set((row, self.make_more_menu()));
                return Some(self.wrap_toolbar_row(identifier, &view, &tr!("window-more")));
            }
            _ => return None,
        };
        let row = self.make_toolbar_row(row)?;
        let view = row.view.view.clone();
        let _ = cell.set(row);
        let item = self.wrap_toolbar_row(identifier, &view, &label);
        if id == ITEM_CHAT {
            item.setHidden(self.toolbar_drops(Dropped::Chat));
            let _ = swift.chat_item.set(item.clone());
        }
        if id == super::extension_toolbar::ITEM_EXTENSIONS {
            let _ = self.ivars().extensions_item.set(item.clone());
            self.refresh_extension_buttons();
        }
        Some(item)
    }

    fn make_toolbar_row(&self, row: ToolbarButtons) -> Option<ToolbarRow> {
        let window = Weak::from(self);
        let view = crate::swift_ui::make_toolbar_view(CommandOwner::window(self), &row, {
            let window = window.clone();
            move |action| {
                if let (Some(window), Action::Toolbar { action }) = (window.load(), action) {
                    window.perform_toolbar(action);
                }
            }
        })?;
        let width = view
            .view
            .widthAnchor()
            .constraintEqualToConstant(row_width(&row));
        width.setActive(true);
        Some(ToolbarRow {
            view,
            shown: RefCell::new(row),
            width,
        })
    }

    fn wrap_toolbar_row(
        &self,
        identifier: &NSString,
        view: &NSView,
        label: &str,
    ) -> Retained<NSToolbarItem> {
        // SAFETY: Calls NSToolbarItem's designated initializer.
        let item: Retained<SwiftToolbarItem> = unsafe {
            msg_send![SwiftToolbarItem::alloc(self.mtm()), initWithItemIdentifier: identifier]
        };
        item.setView(Some(view));
        item.setLabel(&NSString::from_str(label));
        // No border; otherwise the item gets a Liquid Glass platter.
        item.setBordered(false);
        Retained::into_super(item)
    }

    fn navigation_row(&self) -> ToolbarButtons {
        let split = self.toolbar_swift().split.get();
        let state = |id: &str| self.toolbar_button_state(id);
        let page_button = |id: &str, symbol: &str, label: String| {
            let (enabled, icon) = state(id);
            let (symbol, label) = icon.map_or((symbol.to_owned(), label), |(symbol, label)| {
                (symbol.to_owned(), label)
            });
            ToolbarButton {
                id: id.to_owned(),
                symbol: Some(symbol),
                icon: None,
                tooltip: label.clone(),
                label,
                enabled,
                on: false,
                hidden: split,
                space_after: None,
            }
        };
        let sidebar = if self.sidebar_shown() {
            tr!("menu-hide-sidebar")
        } else {
            tr!("menu-show-sidebar")
        };
        let mut row = ToolbarButtons {
            buttons: vec![
                ToolbarButton {
                    id: ITEM_SIDEBAR.to_owned(),
                    symbol: Some("sidebar.left".to_owned()),
                    icon: None,
                    tooltip: sidebar.clone(),
                    label: sidebar,
                    enabled: true,
                    on: false,
                    hidden: false,
                    space_after: Some(SIDEBAR_BUTTON_SPACING),
                },
                page_button(ITEM_BACK, "chevron.left", tr!("window-back")),
            ],
            spacing: NAVIGATION_SPACING,
        };
        if !self.toolbar_drops(Dropped::Forward) {
            let label = tr!("window-forward");
            row.buttons
                .push(page_button(ITEM_FORWARD, "chevron.right", label));
        }
        if !self.toolbar_drops(Dropped::Reload) {
            let label = tr!("window-reload");
            row.buttons
                .push(page_button(ITEM_RELOAD, "arrow.clockwise", label));
        }
        row
    }

    pub(super) fn toolbar_fit(&self) -> &Cell<ToolbarFit> {
        &self.toolbar_swift().fit
    }

    /// Whether Split View's panes have their own back, forward and reload.
    pub(super) fn split_buttons_shown(&self) -> bool {
        self.toolbar_swift().split.get()
    }

    /// The widths of what the toolbar would show with enough room.
    pub(super) fn toolbar_items(&self) -> Option<Items> {
        let swift = self.toolbar_swift();
        let extensions = swift.extensions.get()?.shown.borrow();
        Some(Items {
            navigation: BUTTON_SIDE * 2.0 + SIDEBAR_BUTTON_SPACING,
            page_button: NAVIGATION_SPACING + BUTTON_SIDE,
            extensions: swift.has_extensions.get().then(|| row_width(&extensions)),
            downloads: swift.has_downloads.get(),
            chat: !self.is_private(),
        })
    }

    /// Notes whether the downloads button applies; `true` if that changed.
    pub(super) fn note_downloads(&self, has: bool) -> bool {
        self.toolbar_swift().has_downloads.replace(has) != has
    }

    /// Shows "»" on the last button while its menu has other buttons, and hides the agent button
    /// without room.
    pub(super) fn refresh_toolbar_overflow(&self) {
        let swift = self.toolbar_swift();
        if let Some((row, _)) = swift.more.get() {
            row.update(more_row(self.toolbar_overflows()));
        }
        if let Some(item) = swift.chat_item.get() {
            item.setHidden(self.toolbar_drops(Dropped::Chat));
        }
    }

    /// Syncs back, forward and reload with the active page.
    pub(super) fn refresh_swift_navigation(&self) {
        if let Some(row) = self.toolbar_swift().navigation.get() {
            row.update(self.navigation_row());
        }
    }

    /// Hides back, forward and reload during Split View, whose panes have their own.
    pub(super) fn set_swift_navigation_split(&self, split: bool) {
        self.toolbar_swift().split.set(split);
        self.refresh_swift_navigation();
        self.refresh_toolbar_overflow();
    }

    /// The leading row (sidebar, back, forward, reload).
    pub(super) fn swift_navigation_view(&self) -> Option<Retained<NSView>> {
        Some(self.toolbar_swift().navigation.get()?.view.view.clone())
    }

    fn chat_row(&self) -> ToolbarButtons {
        let visible = self.chat_visible();
        let tooltip = if visible {
            tr!("window-agent-close")
        } else {
            tr!("window-agent-open")
        };
        ToolbarButtons {
            buttons: vec![ToolbarButton {
                id: ITEM_CHAT.to_owned(),
                symbol: Some(super::toolbar::CHAT_SYMBOL.to_owned()),
                icon: None,
                label: tr!("window-agent"),
                tooltip,
                enabled: true,
                on: visible,
                hidden: false,
                space_after: None,
            }],
            spacing: 0.0,
        }
    }

    /// Shows whether the agent column is open.
    pub(crate) fn refresh_chat_button(&self) {
        if let Some(row) = self.toolbar_swift().chat.get() {
            row.update(self.chat_row());
        }
    }

    fn extensions_row(&self) -> ToolbarButtons {
        let mut buttons = Vec::new();
        for (entry, context) in &self.current_extensions() {
            if !entry.pinned {
                continue;
            }
            let tip = self.extension_tooltip(context);
            let icon = self
                .extension_icon(context)
                .and_then(|image| crate::cocoa::png_data(&image, EXTENSION_ICON_PIXELS))
                .map(|png| crate::swift_ui::base64(&png));
            buttons.push(ToolbarButton {
                id: format!("{EXTENSION_PREFIX}{}", entry.id),
                symbol: Some(super::extension_toolbar::EXTENSIONS_SYMBOL.to_owned()),
                icon,
                label: tip.clone(),
                tooltip: tip,
                enabled: true,
                on: false,
                hidden: false,
                space_after: None,
            });
        }
        let (symbol, label) = self.extensions_menu_symbol();
        buttons.push(ToolbarButton {
            id: EXTENSIONS_ID.to_owned(),
            symbol: Some(symbol.to_owned()),
            icon: None,
            tooltip: label.clone(),
            label,
            enabled: true,
            on: false,
            hidden: false,
            space_after: None,
        });
        ToolbarButtons {
            buttons,
            spacing: EXTENSION_SPACING,
        }
    }

    /// Rebuilds the extension buttons for the current space and page.
    pub(crate) fn refresh_extension_buttons(&self) {
        if let Some(row) = self.toolbar_swift().extensions.get() {
            let has = !self.current_extensions().is_empty();
            self.toolbar_swift().has_extensions.set(has);
            if let Some(item) = self.ivars().extensions_item.get() {
                // Hide the whole item when empty; an empty item leaves a gap.
                item.setHidden(!has || self.toolbar_drops(Dropped::Extensions));
            }
            row.update(self.extensions_row());
            self.fit_toolbar();
            self.refresh_toolbar_overflow();
        }
    }

    /// Where the popup of extension `id` opens: under its button, or under the puzzle button or
    /// the one whose menu has it.
    pub(super) fn swift_extension_anchor(&self, id: &str) -> Option<Retained<NSView>> {
        let swift = self.toolbar_swift();
        if self.toolbar_drops(Dropped::Extensions) {
            let (more, _) = swift.more.get()?;
            return Some(self.toolbar_anchor(&more.view.view, 0.0, BUTTON_SIDE));
        }
        let row = swift.extensions.get()?;
        let shown = row.shown.borrow();
        let wanted = format!("{EXTENSION_PREFIX}{id}");
        let buttons: Vec<&ToolbarButton> = shown.buttons.iter().filter(|b| !b.hidden).collect();
        let index = buttons
            .iter()
            .position(|b| b.id == wanted)
            .or_else(|| buttons.iter().position(|b| b.id == EXTENSIONS_ID))?;
        #[expect(clippy::cast_precision_loss, reason = "a handful of buttons")]
        let x = index as f64 * (BUTTON_SIDE + shown.spacing);
        Some(self.toolbar_anchor(&row.view.view, x, BUTTON_SIDE))
    }

    /// Puts the Swift content in the address bar's plate around `field`; nothing if it could not
    /// be made.
    pub(super) fn add_swift_address_content(
        &self,
        plate: &objc2_app_kit::NSBox,
        field: &NSTextField,
    ) {
        let swift = self.toolbar_swift();
        let bar = AddressBar {
            security: None,
            buttons: Vec::new(),
        };
        field.setTranslatesAutoresizingMaskIntoConstraints(true);
        let window = Weak::from(self);
        let Some(view) = crate::swift_ui::make_address_bar_view(
            CommandOwner::window(self),
            &bar,
            field,
            move |action| {
                if let (Some(window), Action::Toolbar { action }) = (window.load(), action) {
                    window.perform_toolbar(action);
                }
            },
        ) else {
            return;
        };
        plate.setContentView(Some(&view.view));
        let _ = swift.address.set(view);
        *swift.address_shown.borrow_mut() = Some(bar);
    }

    /// Shows `snapshot`'s address bar buttons in the Swift address bar, if there is one.
    pub(super) fn draw_swift_address_bar(&self, snapshot: &ToolbarSnapshot) {
        let swift = self.toolbar_swift();
        let Some(view) = swift.address.get() else {
            return;
        };
        let mut bar = address_bar(snapshot);
        let room = icons_with_room(self.address_width(), bar.security.is_some());
        bar.buttons.truncate(room);
        if swift.address_shown.borrow().as_ref() != Some(&bar) {
            view.update(&bar);
            *swift.address_shown.borrow_mut() = Some(bar);
        }
    }

    /// The rows of the address bar's suggestions drawn in Swift; None if they
    /// could not be made.
    pub(super) fn swift_suggestions(&self) -> Option<SwiftView> {
        let window = Weak::from(self);
        let empty = crate::swift_ui::contract::Suggestions {
            rows: Vec::new(),
            selected: None,
        };
        crate::swift_ui::make_suggestions_view(CommandOwner::window(self), &empty, move |action| {
            if let (Some(window), Action::OpenSuggestion { index }) = (window.load(), action) {
                window.suggestion_clicked(index as usize);
            }
        })
    }

    /// The back, forward and reload buttons of Split View pane `side` (0 left, 1 right); None
    /// if they could not be made.
    pub(super) fn make_swift_pane_row(&self, side: usize) -> Option<(Retained<NSView>, PaneRow)> {
        let row = self.make_toolbar_row(pane_row(side, None))?;
        Some((row.view.view.clone(), PaneRow(row)))
    }

    /// An anchor view over `width` points from `x` in `host` (top-left origin).
    fn toolbar_anchor(&self, host: &NSView, x: f64, width: f64) -> Retained<NSView> {
        let anchor = self.toolbar_swift().anchor.get_or_init(|| {
            // SAFETY: Calls NSView's init.
            unsafe { msg_send![ToolbarAnchor::alloc(self.mtm()), init] }
        });
        anchor.removeFromSuperview();
        let height = host.bounds().size.height;
        anchor.setFrame(NSRect::new(
            NSPoint::new(x, 0.0),
            NSSize::new(width, height),
        ));
        host.addSubview(anchor);
        Retained::into_super(anchor.clone())
    }

    /// Sends this controller's action method `action` with no sender, as a menu item would.
    fn send_own_action(&self, action: objc2::runtime::Sel) {
        let app = objc2_app_kit::NSApplication::sharedApplication(self.mtm());
        // SAFETY: `self` implements `action`, an action method that ignores a nil sender.
        unsafe { app.sendAction_to_from(action, Some(self), None) };
    }

    fn perform_toolbar(&self, action: ToolbarAction) {
        let ToolbarAction::Press { id, x, width } = action;
        match id.as_str() {
            ITEM_SIDEBAR => self.send_own_action(sel!(toggleTabSidebar:)),
            ITEM_BACK => self.send_own_action(sel!(goBack:)),
            ITEM_FORWARD => self.send_own_action(sel!(goForward:)),
            ITEM_RELOAD => self.send_own_action(sel!(reloadOrStop:)),
            ITEM_CHAT => self.send_own_action(sel!(toggleChat:)),
            ITEM_MORE => {
                let Some((row, menu)) = self.toolbar_swift().more.get() else {
                    return;
                };
                self.fill_toolbar_overflow(menu);
                let anchor = self.toolbar_anchor(&row.view.view, x, width);
                // The anchor is not flipped: below its bottom edge, by the gap.
                let below = NSPoint::new(0.0, -MORE_MENU_GAP);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(&anchor));
            }
            EXTENSIONS_ID => {
                if let Some(row) = self.toolbar_swift().extensions.get() {
                    let anchor = self.toolbar_anchor(&row.view.view, x, width);
                    self.show_extensions_menu(&anchor);
                }
            }
            SECURITY_ID => self.send_own_action(sel!(showSecurityInfo:)),
            "store" => self.send_own_action(sel!(addExtensionFromPage:)),
            "password" => self.send_own_action(sel!(openPasswordsApp:)),
            "translate" => self.send_own_action(sel!(translatePage:)),
            "blocker" => self.send_own_action(sel!(toggleSiteContentBlocking:)),
            "bookmark" => self.send_own_action(sel!(toggleBookmark:)),
            "popups" => {
                if let Some(view) = self.toolbar_swift().address.get() {
                    let anchor = self.toolbar_anchor(&view.view, x, width);
                    self.show_blocked_popups(&anchor);
                }
            }
            other => {
                if let Some(extension) = other.strip_prefix(EXTENSION_PREFIX) {
                    self.perform_extension_action(extension);
                } else if let Some(tag) = other
                    .strip_prefix(PANE_PREFIX)
                    .and_then(|tag| tag.parse().ok())
                {
                    self.split_pane_navigation(tag);
                }
            }
        }
    }
}

/// Pane `side`'s buttons; their tags are `side × 3 + (back 0, forward 1, reload 2)`.
fn pane_row(side: usize, web_view: Option<&objc2_web_kit::WKWebView>) -> ToolbarButtons {
    use crate::cocoa::WebViewExt;
    let back = web_view.is_some_and(WebViewExt::can_go_back);
    let forward = web_view.is_some_and(WebViewExt::can_go_forward);
    let (reload_symbol, reload_label) = if web_view.is_some_and(WebViewExt::is_loading) {
        ("xmark", tr!("window-stop-loading"))
    } else {
        ("arrow.clockwise", tr!("window-reload"))
    };
    let buttons = [
        ("chevron.left", tr!("window-back"), back),
        ("chevron.right", tr!("window-forward"), forward),
        (reload_symbol, reload_label, true),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (symbol, label, enabled))| ToolbarButton {
        id: format!("{PANE_PREFIX}{}", side * 3 + index),
        symbol: Some(symbol.to_owned()),
        icon: None,
        tooltip: label.clone(),
        label,
        enabled,
        on: false,
        hidden: false,
        space_after: None,
    })
    .collect();
    ToolbarButtons {
        buttons,
        spacing: NAVIGATION_SPACING,
    }
}

/// The last button; `overflows` when its menu has the buttons without room.
fn more_row(overflows: bool) -> ToolbarButtons {
    let more = tr!("window-more");
    let symbol = if overflows {
        OVERFLOW_SYMBOL
    } else {
        "ellipsis"
    };
    ToolbarButtons {
        buttons: vec![ToolbarButton {
            id: ITEM_MORE.to_owned(),
            symbol: Some(symbol.to_owned()),
            icon: None,
            tooltip: more.clone(),
            label: more,
            enabled: true,
            on: false,
            hidden: false,
            space_after: None,
        }],
        spacing: 0.0,
    }
}

/// How many buttons an address bar `width` wide has room for beside its lock and enough of the
/// host to tell the site.
fn icons_with_room(width: f64, lock: bool) -> usize {
    let lock = if lock { ADDRESS_ICON_WIDTH } else { 0.0 };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a handful of buttons"
    )]
    let count = ((width - lock - ADDRESS_TEXT_MIN_WIDTH) / ADDRESS_ICON_WIDTH).max(0.0) as usize;
    count
}

/// The address bar's lock and buttons for `snapshot`. The first ones stay the longest in a narrow
/// bar: what the menu bar has too comes last.
fn address_bar(snapshot: &ToolbarSnapshot) -> AddressBar {
    let icon = |id: &str, symbol: &str, label: String, tooltip: String, tint| AddressIcon {
        id: id.to_owned(),
        symbol: symbol.to_owned(),
        label,
        tooltip,
        tint,
    };
    let mut buttons = Vec::new();
    if snapshot.store {
        let label = tr!("extensions-add-to-noctis");
        buttons.push(icon(
            "store",
            super::extension_store::STORE_SYMBOL,
            label.clone(),
            label,
            AddressTint::Text,
        ));
    }
    if snapshot.popup {
        let label = tr!("window-popups-blocked");
        buttons.push(icon(
            "popups",
            super::popups::POPUP_BLOCKED_SYMBOL,
            label.clone(),
            label,
            AddressTint::Secondary,
        ));
    }
    if snapshot.password {
        let label = tr!("window-open-passwords");
        buttons.push(icon(
            "password",
            super::address_bar::PASSWORD_SYMBOL,
            label.clone(),
            label,
            AddressTint::Secondary,
        ));
    }
    let TranslateButton { shown, translation } = snapshot.translate;
    if shown {
        let (tint, tooltip) = match translation {
            Translation::Original => (AddressTint::Secondary, tr!("window-translate-page")),
            Translation::Translating(_) => (AddressTint::Text, tr!("window-translating")),
            Translation::Translated => (AddressTint::Accent, tr!("window-show-original")),
        };
        buttons.push(icon(
            "translate",
            super::address_bar::TRANSLATE_SYMBOL,
            tr!("window-translate"),
            tooltip,
            tint,
        ));
    }
    if let Some(blocker) = &snapshot.blocker {
        let domain = blocker.domain.as_str();
        let (symbol, tooltip) = if blocker.excepted {
            (
                super::address_bar::BLOCKER_OFF_SYMBOL,
                tr!("window-blocker-off", domain = domain),
            )
        } else {
            (
                super::address_bar::BLOCKER_ON_SYMBOL,
                tr!("window-blocker-on", domain = domain),
            )
        };
        buttons.push(icon(
            "blocker",
            symbol,
            tr!("window-ad-blocking"),
            tooltip,
            AddressTint::Secondary,
        ));
    }
    if let Some(bookmarked) = snapshot.bookmark {
        let (symbol, label, tint) = if bookmarked {
            (
                "star.fill",
                tr!("sidebar-bookmark-remove"),
                AddressTint::Yellow,
            )
        } else {
            ("star", tr!("sidebar-bookmark-add"), AddressTint::Secondary)
        };
        buttons.push(icon("bookmark", symbol, label.clone(), label, tint));
    }
    let security = snapshot.security.as_ref().map(|indicator| {
        icon(
            SECURITY_ID,
            indicator.symbol,
            indicator.label.clone(),
            indicator.label.clone(),
            if indicator.warns {
                AddressTint::Warning
            } else {
                AddressTint::Secondary
            },
        )
    });
    AddressBar { security, buttons }
}

#[cfg(test)]
mod tests {
    use super::icons_with_room;
    use crate::window::address_bar::ADDRESS_BAR_MIN_WIDTH;

    #[test]
    fn a_narrow_address_bar_keeps_room_for_the_host_before_its_buttons() {
        assert_eq!(icons_with_room(60.0, true), 0);
        assert_eq!(icons_with_room(120.0, true), 1);
        assert_eq!(icons_with_room(ADDRESS_BAR_MIN_WIDTH, true), 6);
    }
}
