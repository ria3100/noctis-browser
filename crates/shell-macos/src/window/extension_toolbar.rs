// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web extension buttons in the toolbar: a puzzle button listing the extensions enabled in the
//! current space, preceded by buttons for pinned extensions. The menu bar shows the same list.

use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuItem, NSView,
};
use objc2_foundation::{NSRectEdge, NSSize, NSString, NSURL};
use objc2_web_kit::{WKWebExtensionAction, WKWebExtensionContext};

use super::WindowController;
use super::command::{Command, command_item};
use super::extension_bridge::tab_object;
use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::extensions::{self, Installed};

pub(crate) const ITEM_EXTENSIONS: &str = "noctis.extensions";

pub(super) const EXTENSIONS_SYMBOL: &str = "puzzlepiece.extension";
/// While an extension limited to allowed sites asks for the current site.
const EXTENSIONS_WANT_SITE_SYMBOL: &str = "puzzlepiece.extension.fill";

const EXTENSION_ICON_SIZE: f64 = 16.0;

/// Most characters of an extension's name in menus that change its access or settings.
const NAME_MAX_CHARS: usize = 60;

impl WindowController {
    /// Extensions enabled for the current tab, in install order.
    pub(super) fn current_extensions(&self) -> Vec<(Installed, Retained<WKWebExtensionContext>)> {
        crate::space::data_scope(&self.current_scope())
            .map_or_default(|scope| extensions::contexts(&scope))
    }

    /// The extension's action icon for the current tab.
    pub(super) fn extension_icon(
        &self,
        context: &WKWebExtensionContext,
    ) -> Option<Retained<NSImage>> {
        let size = NSSize::new(EXTENSION_ICON_SIZE, EXTENSION_ICON_SIZE);
        let tab = self.active_tab().map(tab_object);
        // SAFETY: Only reads values from a loaded context.
        unsafe {
            context
                .actionForTab(tab.as_deref())
                .and_then(|action| action.iconForSize(size))
                .or_else(|| context.webExtension().iconForSize(size))
        }
    }

    /// Extension name and badge text.
    fn extension_label(&self, context: &WKWebExtensionContext) -> (String, String) {
        let tab = self.active_tab().map(tab_object);
        // SAFETY: Only reads values from a loaded context.
        unsafe {
            let action = context.actionForTab(tab.as_deref());
            let name = action
                .as_ref()
                .map(|a| a.label().to_string())
                .filter(|l| !l.is_empty())
                .or_else(|| context.webExtension().displayName().map(|n| n.to_string()))
                .unwrap_or_default();
            let badge = action.map_or_default(|a| a.badgeText().to_string());
            (name, badge)
        }
    }

    /// An extension button's tooltip: its name, with its badge.
    pub(super) fn extension_tooltip(&self, context: &WKWebExtensionContext) -> String {
        let (name, badge) = self.extension_label(context);
        if badge.is_empty() {
            name
        } else {
            tr!(
                "extensions-label-badge",
                name = name.as_str(),
                badge = badge.as_str()
            )
        }
    }

    /// The puzzle button's symbol and label: filled while an extension asks for the site.
    pub(super) fn extensions_menu_symbol(&self) -> (&'static str, String) {
        if self.any_extension_wants_site() {
            (
                EXTENSIONS_WANT_SITE_SYMBOL,
                tr!("extensions-toolbar-wants-site"),
            )
        } else {
            (EXTENSIONS_SYMBOL, tr!("extensions-toolbar"))
        }
    }

    /// The active page's URL and host, when it is a web page: the page on screen (its committed
    /// URL), not one still loading.
    fn active_site(&self) -> Option<(Retained<NSURL>, String)> {
        let web_view = self.active_web_view()?;
        let url = crate::page_url::committed_url(&web_view)?;
        let scheme = url.scheme()?.to_string();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        let host = url.host()?.to_string();
        Some((url, host))
    }

    /// Whether an extension asks for the active site.
    fn any_extension_wants_site(&self) -> bool {
        self.active_site().is_some_and(|(url, _)| {
            self.current_extensions()
                .iter()
                .any(|(entry, _)| extensions::wants_site(entry, &url))
        })
    }

    /// Grants exactly the extension and host the clicked item named.
    pub(crate) fn allow_extension_on_site(&self, id: &str, host: &str) {
        if !self.current_extensions().iter().any(|(e, _)| e.id == id) {
            return;
        }
        extensions::allow_site(id, host);
        if let Some(web_view) = self.active_web_view() {
            web_view.reload_page();
        }
    }

    /// Fills the extension list menu, shared by the puzzle button and the menu bar.
    pub(crate) fn fill_extensions_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        let current = self.current_extensions();
        if current.is_empty() {
            let empty = NSMenuItem::new(mtm);
            empty.setTitle(&NSString::from_str(&tr!("extensions-menu-none")));
            empty.setEnabled(false);
            menu.addItem(&empty);
        }
        for (entry, context) in &current {
            let (name, badge) = self.extension_label(context);
            let title = if badge.is_empty() {
                name
            } else {
                tr!(
                    "extensions-label-badge",
                    name = name.as_str(),
                    badge = badge.as_str()
                )
            };
            let command = Command::PerformExtensionAction {
                id: entry.id.clone(),
            };
            let item = command_item(mtm, &title, self, &command);
            item.setImage(self.extension_icon(context).as_deref());
            menu.addItem(&item);
        }
        if let Some((url, host)) = self.active_site() {
            let wanting: Vec<_> = current
                .iter()
                .filter(|(entry, _)| extensions::wants_site(entry, &url))
                .collect();
            if !wanting.is_empty() {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            for (entry, context) in wanting {
                let title = tr!(
                    "extensions-allow-on-site",
                    name = extension_name(context),
                    host = host.as_str()
                );
                let command = Command::AllowExtensionOnSite {
                    id: entry.id.clone(),
                    host: host.clone(),
                };
                let item = command_item(mtm, &title, self, &command);
                item.setImage(self.extension_icon(context).as_deref());
                menu.addItem(&item);
            }
        }
        if !current.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            let pinned = NSMenu::new(mtm);
            for (entry, context) in &current {
                let command = Command::ToggleExtensionPinned {
                    id: entry.id.clone(),
                };
                let item = command_item(mtm, &extension_name(context), self, &command);
                item.setImage(self.extension_icon(context).as_deref());
                item.setState(if entry.pinned {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                pinned.addItem(&item);
            }
            let parent = menu_item(mtm, &tr!("extensions-pin"), None, "");
            parent.setSubmenu(Some(&pinned));
            menu.addItem(&parent);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let settings = menu_item(mtm, &tr!("extensions-menu-settings"), None, "");
        settings.set_target_action(self, sel!(showExtensionSettings:));
        menu.addItem(&settings);
    }

    pub(crate) fn show_extensions_menu(&self, sender: &NSView) {
        let menu = NSMenu::new(self.mtm());
        self.fill_extensions_menu(&menu);
        let bounds = sender.bounds();
        let point = objc2_foundation::NSPoint::new(
            bounds.origin.x,
            if sender.isFlipped() {
                bounds.size.height
            } else {
                0.0
            },
        );
        menu.popUpMenuPositioningItem_atLocation_inView(None, point, Some(sender));
    }

    /// Runs the extension's action on the current tab.
    pub(crate) fn perform_extension_action(&self, id: &str) {
        let Some((_, context)) = self
            .current_extensions()
            .into_iter()
            .find(|(e, _)| e.id == id)
        else {
            return;
        };
        let tab = self.active_tab().map(tab_object);
        // SAFETY: Main thread; only notifies the extension. The delegate presents any popup.
        unsafe { context.performActionForTab(tab.as_deref()) };
    }

    pub(crate) fn toggle_extension_pinned(id: &str) {
        let Some(pinned) = extensions::installed()
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.pinned)
        else {
            return;
        };
        extensions::set_pinned(id, !pinned);
    }

    /// Shows the extension popup under its toolbar button, or under the puzzle button.
    pub(crate) fn present_extension_popup(&self, action: &WKWebExtensionAction, id: &str) {
        let anchor = self.swift_extension_anchor(id);
        // SAFETY: Only fetches the popover WebKit prepared.
        let popover = unsafe { action.popupPopover() };
        let (Some(anchor), Some(popover)) = (anchor, popover) else {
            return;
        };
        // If the button is hidden (narrow toolbar), the popover appears at the window's top center.
        let edge = if anchor.isFlipped() {
            NSRectEdge::MaxY
        } else {
            NSRectEdge::MinY
        };
        popover.showRelativeToRect_ofView_preferredEdge(anchor.bounds(), &anchor, edge);
    }
}

/// The name an extension was installed under, for items that change its access or settings (its
/// action label, which it can change at any time, is not used there).
fn extension_name(context: &WKWebExtensionContext) -> String {
    // SAFETY: Reads a value of a loaded context.
    let name = unsafe { context.webExtension().displayName() }.map(|n| n.to_string());
    crate::ui::untrusted_line(
        &name.unwrap_or_else(|| tr!("extensions-unnamed")),
        NAME_MAX_CHARS,
    )
}
