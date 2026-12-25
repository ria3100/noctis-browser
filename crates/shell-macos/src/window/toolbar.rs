// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Toolbar items and the "…" menu (including zoom).

use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use noctis_core::zoom;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSEventModifierFlags, NSFontWeightRegular, NSImage,
    NSImageSymbolConfiguration, NSLayoutAttribute, NSMenu, NSMenuItem, NSStackView,
    NSTextAlignment, NSTextField, NSToolbar, NSToolbarDisplayMode,
    NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem, NSToolbarItemVisibilityPriorityHigh,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSCopying, NSPoint, NSRect, NSSet, NSSize, NSString};

use crate::ui::symbol_image;
use crate::ui::tokens::spacing;
use crate::window::WindowController;
use crate::window::toolbar_button::{ButtonToolbarItem, TOOLBAR_BUTTON_HEIGHT, toolbar_button};

/// Spacing between the left buttons, in points (button centers 31 pt apart).
const TOOLBAR_BUTTON_SPACING: f64 = spacing::TIGHT;

/// Slightly wider gap between the sidebar and back buttons, in points.
const SIDEBAR_BUTTON_SPACING: f64 = spacing::SMALL;

/// Gap between the "…" button and its menu, in points.
pub(crate) const MORE_MENU_GAP: f64 = spacing::SMALL;

/// SF Symbols point size.
const TOOLBAR_SYMBOL_POINT_SIZE: f64 = 13.0;
/// Icon of the "…" menu's New Private Window.
const PRIVATE_WINDOW_SYMBOL: &str = "hand.raised";

pub(crate) fn toolbar_symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    let image = symbol_image(name, description)?;
    // SAFETY: Reads an immutable AppKit-defined constant.
    let weight = unsafe { NSFontWeightRegular };
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        TOOLBAR_SYMBOL_POINT_SIZE,
        weight,
    );
    image.imageWithSymbolConfiguration(&configuration)
}

/// Groups the sidebar, back, forward and reload buttons.
pub(crate) const ITEM_NAVIGATION: &str = "noctis.navigation";

/// Button identifiers, also used for enabled-state validation.
pub(crate) const ITEM_SIDEBAR: &str = "noctis.sidebar";

pub(crate) const ITEM_BACK: &str = "noctis.back";

pub(crate) const ITEM_FORWARD: &str = "noctis.forward";

pub(crate) const ITEM_ADDRESS: &str = "noctis.address";

pub(crate) const ITEM_RELOAD: &str = "noctis.reload";

pub(crate) const ITEM_MORE: &str = "noctis.more";

pub(crate) const ITEM_CHAT: &str = "noctis.chat";

/// Tinted with the accent color while the column is open.
pub(super) const CHAT_SYMBOL: &str = "bubble.left.and.text.bubble.right";

/// Width of the zoom row in the "…" menu, and the x of its label (aligned with other item titles).
pub(crate) const ZOOM_MENU_WIDTH: f64 = 320.0;

pub(crate) const ZOOM_MENU_TITLE_X: f64 = 35.0;

/// `chat` is false for private windows, which have no chat button.
pub(crate) fn toolbar_identifiers(chat: bool) -> Retained<NSArray<NSString>> {
    // SAFETY: Reads an AppKit-defined constant.
    let flexible_space = unsafe { NSToolbarFlexibleSpaceItemIdentifier }.copy();
    let mut items = vec![
        NSString::from_str(ITEM_NAVIGATION),
        flexible_space.clone(),
        NSString::from_str(ITEM_ADDRESS),
        flexible_space,
        NSString::from_str(super::extension_toolbar::ITEM_EXTENSIONS),
        NSString::from_str(super::downloads_button::ITEM_DOWNLOADS),
    ];
    if chat {
        items.push(NSString::from_str(ITEM_CHAT));
    }
    items.push(NSString::from_str(ITEM_MORE));
    NSArray::from_retained_slice(&items)
}

impl WindowController {
    pub(super) fn make_toolbar(&self, window: &NSWindow) {
        let mtm = self.mtm();
        let toolbar = NSToolbar::initWithIdentifier(
            NSToolbar::alloc(mtm),
            &NSString::from_str("noctis.main"),
        );
        toolbar.setDelegate(Some(ProtocolObject::from_ref(self)));
        toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
        toolbar.setCenteredItemIdentifiers(&NSSet::from_retained_slice(&[NSString::from_str(
            ITEM_ADDRESS,
        )]));
        window.setToolbar(Some(&toolbar));
        let _ = self.ivars().toolbar.set(toolbar);
    }

    pub(crate) fn make_toolbar_item(
        &self,
        identifier: &NSString,
    ) -> Option<Retained<NSToolbarItem>> {
        if let Some(item) = self.make_swift_toolbar_item(identifier) {
            return Some(item);
        }
        if identifier.to_string() == ITEM_MORE {
            return Some(self.make_more_menu_item(identifier));
        }
        if identifier.to_string() == ITEM_CHAT {
            return Some(self.make_chat_item(identifier));
        }
        if identifier.to_string() == super::downloads_button::ITEM_DOWNLOADS {
            return Some(self.make_downloads_item(identifier));
        }
        if identifier.to_string() == super::extension_toolbar::ITEM_EXTENSIONS {
            return Some(self.make_extensions_item(identifier));
        }
        if identifier.to_string() == ITEM_ADDRESS {
            let item =
                NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(self.mtm()), identifier);
            // The toolbar caps item height at about 23 pt, so wrap the address bar in a holder that takes
            // the toolbar's height and let the bar overflow vertically, centered.
            let holder = self.ivars().address_holder.get()?;
            item.setView(Some(&holder.view));
            // No border, so the item platter doesn't show between capsules in Split View.
            item.setBordered(false);
            item.setLabel(&NSString::from_str(&tr!("window-toolbar-address")));
            item.setVisibilityPriority(NSToolbarItemVisibilityPriorityHigh);
            return Some(item);
        }
        if identifier.to_string() != ITEM_NAVIGATION {
            return None;
        }
        let mtm = self.mtm();
        // One item for the left buttons keeps them tight; separate items get wide toolbar gaps.
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(TOOLBAR_BUTTON_SPACING);
        stack.setAlignment(NSLayoutAttribute::CenterY);
        // Match the buttons' height; otherwise the toolbar stretches it and the buttons shift up.
        stack
            .heightAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_HEIGHT)
            .setActive(true);
        for (id, symbol, label, action) in [
            (
                ITEM_SIDEBAR,
                "sidebar.left",
                tr!("window-toggle-tabs"),
                sel!(toggleTabSidebar:),
            ),
            (ITEM_BACK, "chevron.left", tr!("window-back"), sel!(goBack:)),
            (
                ITEM_FORWARD,
                "chevron.right",
                tr!("window-forward"),
                sel!(goForward:),
            ),
            (
                ITEM_RELOAD,
                "arrow.clockwise",
                tr!("window-reload"),
                sel!(reloadOrStop:),
            ),
        ] {
            let image = toolbar_symbol(symbol, &label);
            let button = toolbar_button(mtm, id, image.as_deref(), &label, self, action);
            stack.addArrangedSubview(&button);
            if id == ITEM_SIDEBAR {
                stack.setCustomSpacing_afterView(SIDEBAR_BUTTON_SPACING, &button);
            }
        }
        let _ = self.ivars().navigation_stack.set(stack.clone());
        let item = ButtonToolbarItem::new(mtm, identifier, &stack);
        item.setLabel(&NSString::from_str(&tr!("window-toolbar-navigation")));
        // No border; otherwise the whole group gets a Liquid Glass platter.
        item.setBordered(false);
        Some(Retained::into_super(item))
    }

    /// Agent button; toggles the agent column on the right.
    fn make_chat_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let label = tr!("window-agent");
        let image = toolbar_symbol(CHAT_SYMBOL, &label);
        let button = toolbar_button(
            mtm,
            ITEM_CHAT,
            image.as_deref(),
            &label,
            self,
            sel!(toggleChat:),
        );
        let item = ButtonToolbarItem::new(mtm, identifier, &button);
        item.setLabel(&NSString::from_str(&label));
        let _ = self.ivars().chat_button.set(button);
        self.refresh_chat_button();
        Retained::into_super(item)
    }

    pub(crate) fn refresh_chat_button(&self) {
        if self.refresh_swift_chat_button() {
            return;
        }
        let Some(button) = self.ivars().chat_button.get() else {
            return;
        };
        let visible = self.chat_visible();
        let tip = if visible {
            tr!("window-agent-close")
        } else {
            tr!("window-agent-open")
        };
        button.set_on(visible);
        button.setToolTip(Some(&NSString::from_str(&tip)));
    }

    /// The "…" button at the right end, which shows the menu.
    pub(crate) fn make_more_menu_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let menu = self.make_more_menu();
        // Same look as the left buttons; the menu pops up below it.
        let more = tr!("window-more");
        let image = toolbar_symbol("ellipsis", &more);
        let button = toolbar_button(
            mtm,
            ITEM_MORE,
            image.as_deref(),
            &more,
            self,
            sel!(showMoreMenu:),
        );
        // SAFETY: The button retains the menu, so the menu lives at least as long as the button.
        unsafe { button.setMenu(Some(&menu)) };
        let item = ButtonToolbarItem::new(mtm, identifier, &button);
        item.setImage(image.as_deref());
        item.setLabel(&NSString::from_str(&more));
        item.setToolTip(Some(&NSString::from_str(&more)));
        Retained::into_super(item)
    }

    /// The menu of the "…" button.
    pub(crate) fn make_more_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        // The delegate syncs the zoom level with the active tab each time the menu opens.
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        // Enable items manually so unimplemented ones are reliably disabled.
        menu.setAutoenablesItems(false);
        let command = NSEventModifierFlags::Command;
        let command_option = NSEventModifierFlags::Command | NSEventModifierFlags::Option;
        // (title, icon, action, key, modifiers). Items with a `None` action are unimplemented and disabled.
        let entry = |title: String,
                     symbol: &str,
                     action: Option<Sel>,
                     key: &str,
                     modifiers: NSEventModifierFlags| {
            let menu_item = menu_item(mtm, &title, action, key);
            menu_item.setKeyEquivalentModifierMask(modifiers);
            menu_item.setImage(symbol_image(symbol, &title).as_deref());
            if let Some(action) = action {
                menu_item.set_target_action(self, action);
            }
            menu_item.setEnabled(action.is_some());
            menu.addItem(&menu_item);
        };
        entry(
            tr!("menu-new-tab"),
            "plus",
            Some(sel!(newTab:)),
            "t",
            command,
        );
        entry(
            tr!("menu-new-window"),
            "macwindow",
            Some(sel!(newWindow:)),
            "n",
            command,
        );
        entry(
            tr!("menu-new-private-window"),
            PRIVATE_WINDOW_SYMBOL,
            Some(sel!(newPrivateWindow:)),
            "n",
            command | NSEventModifierFlags::Shift,
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry(
            tr!("menu-show-all-history"),
            "clock.arrow.circlepath",
            Some(sel!(showHistory:)),
            "y",
            command,
        );
        entry(
            tr!("menu-show-all-bookmarks"),
            "bookmark",
            Some(sel!(showBookmarks:)),
            "b",
            command_option,
        );
        entry(
            tr!("menu-show-downloads"),
            "arrow.down.circle",
            Some(sel!(showDownloads:)),
            "l",
            command_option,
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let zoom = NSMenuItem::new(mtm);
        zoom.setView(Some(&self.make_zoom_menu_view()));
        menu.addItem(&zoom);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry(
            tr!("menu-settings"),
            "gearshape",
            Some(sel!(showSettings:)),
            ",",
            command,
        );
        menu.addItem(&crate::menu::terminal_separator(mtm));
        entry(
            tr!("menu-toggle-terminal"),
            "terminal",
            Some(sel!(toggleTerminal:)),
            "`",
            NSEventModifierFlags::Control,
        );
        // Private windows have no terminal.
        if self.is_private()
            && let Some(terminal) = menu.itemArray().lastObject()
        {
            terminal.setEnabled(false);
        }

        menu
    }

    /// The zoom row (zoom − 100% + | full screen); clicking it does not close the menu.
    pub(crate) fn make_zoom_menu_view(&self) -> Retained<NSView> {
        let mtm = self.mtm();
        let view = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(ZOOM_MENU_WIDTH, 36.0)),
        );
        let label = NSTextField::labelWithString(&NSString::from_str(&tr!("window-zoom")), mtm);
        label.setFrame(NSRect::new(
            NSPoint::new(ZOOM_MENU_TITLE_X, 8.0),
            NSSize::new(80.0, 20.0),
        ));
        view.addSubview(&label);

        let symbol_button = |symbol: &str, description: &str, action: Sel, x: f64| {
            let button = crate::ui::symbol_button(mtm, symbol, description, self, action);
            button.setToolTip(Some(&NSString::from_str(description)));
            button.setFrame(NSRect::new(NSPoint::new(x, 6.0), NSSize::new(28.0, 24.0)));
            view.addSubview(&button);
        };
        symbol_button("minus", &tr!("window-zoom-out"), sel!(zoomOut:), 140.0);
        let percent = NSTextField::labelWithString(&NSString::from_str("100%"), mtm);
        percent.setAlignment(NSTextAlignment::Center);
        percent.setFrame(NSRect::new(
            NSPoint::new(170.0, 8.0),
            NSSize::new(56.0, 20.0),
        ));
        view.addSubview(&percent);
        let _ = self.ivars().zoom_label.set(percent);
        symbol_button("plus", &tr!("window-zoom-in"), sel!(zoomIn:), 228.0);

        let divider = NSBox::new(mtm);
        divider.setBoxType(NSBoxType::Separator);
        divider.setFrame(NSRect::new(
            NSPoint::new(268.0, 6.0),
            NSSize::new(1.0, 24.0),
        ));
        view.addSubview(&divider);
        symbol_button(
            "arrow.up.left.and.arrow.down.right",
            &tr!("window-full-screen"),
            sel!(toggleWindowFullScreen:),
            280.0,
        );
        view
    }

    /// Syncs the zoom row's level with the active tab.
    pub(crate) fn refresh_zoom_label(&self) {
        let Some(label) = self.ivars().zoom_label.get() else {
            return;
        };
        let zoom = self.active_web_view().map_or(1.0, |w| w.page_zoom());
        label.setStringValue(&NSString::from_str(&format!("{:.0}%", zoom * 100.0)));
    }

    pub(crate) fn step_zoom(&self, step: zoom::Step) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let current = web_view.page_zoom();
        if let Some(zoom) = zoom::next_level(current, step) {
            web_view.set_page_zoom(zoom);
            self.remember_site_zoom(&web_view);
        }
        self.refresh_zoom_label();
    }
}
