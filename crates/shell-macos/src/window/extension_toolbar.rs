// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web extension buttons in the toolbar: a puzzle button listing the extensions enabled in the
//! current space, preceded by buttons for pinned extensions. The menu bar shows the same list.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuItem,
    NSStackView, NSToolbarItem, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSRectEdge, NSSize, NSString, NSURL};
use objc2_web_kit::{WKWebExtensionAction, WKWebExtensionContext};

use super::WindowController;
use super::extension_bridge::tab_object;
use super::toolbar::toolbar_symbol;
use super::toolbar_button::{ButtonToolbarItem, TOOLBAR_BUTTON_HEIGHT, toolbar_button};
use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::extensions::{self, Installed};
use crate::ui::tokens::spacing;

pub(crate) const ITEM_EXTENSIONS: &str = "noctis.extensions";

const EXTENSIONS_SYMBOL: &str = "puzzlepiece.extension";
/// While an extension limited to allowed sites asks for the current site.
const EXTENSIONS_WANT_SITE_SYMBOL: &str = "puzzlepiece.extension.fill";

const EXTENSION_ICON_SIZE: f64 = 16.0;

/// Most characters of an extension's name in menus that change its access or settings.
const NAME_MAX_CHARS: usize = 60;

const EXTENSION_BUTTON_SPACING: f64 = spacing::TIGHT;

impl WindowController {
    pub(crate) fn make_extensions_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(EXTENSION_BUTTON_SPACING);
        stack
            .heightAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_HEIGHT)
            .setActive(true);
        let label = tr!("extensions-toolbar");
        let image = toolbar_symbol(EXTENSIONS_SYMBOL, &label);
        let button = toolbar_button(
            mtm,
            ITEM_EXTENSIONS,
            image.as_deref(),
            &label,
            self,
            sel!(showExtensionsMenu:),
        );
        stack.addArrangedSubview(&button);
        let _ = self
            .ivars()
            .extensions_button
            .set(Retained::into_super(button));
        let _ = self.ivars().extensions_stack.set(stack.clone());
        let item = ButtonToolbarItem::new(mtm, identifier, &stack);
        item.setLabel(&NSString::from_str(&label));
        item.setBordered(false);
        let _ = self
            .ivars()
            .extensions_item
            .set(Retained::into_super(item.clone()));
        self.refresh_extension_buttons();
        Retained::into_super(item)
    }

    /// Extensions enabled for the current tab, in install order.
    fn current_extensions(&self) -> Vec<(Installed, Retained<WKWebExtensionContext>)> {
        crate::space::data_scope(&self.current_scope())
            .map_or_default(|scope| extensions::contexts(&scope))
    }

    /// The extension's action icon for the current tab.
    fn extension_icon(&self, context: &WKWebExtensionContext) -> Option<Retained<NSImage>> {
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

    /// Rebuilds the extension buttons for the current space.
    pub(crate) fn refresh_extension_buttons(&self) {
        let (Some(stack), Some(menu_button)) = (
            self.ivars().extensions_stack.get(),
            self.ivars().extensions_button.get(),
        ) else {
            return;
        };
        for view in &stack.arrangedSubviews() {
            if !crate::ui::is_same_object(&*view, &**menu_button) {
                stack.removeView(&view);
            }
        }
        let current = self.current_extensions();
        // Hide the whole item when empty; hiding only the buttons leaves a zero-width item behind.
        if let Some(item) = self.ivars().extensions_item.get() {
            item.setHidden(current.is_empty());
        }
        let mut buttons = Vec::new();
        for (index, (entry, context)) in current.iter().enumerate() {
            if !entry.pinned {
                continue;
            }
            let (name, badge) = self.extension_label(context);
            let tip = if badge.is_empty() {
                name.clone()
            } else {
                tr!(
                    "extensions-label-badge",
                    name = name.as_str(),
                    badge = badge.as_str()
                )
            };
            let button = toolbar_button(
                self.mtm(),
                ITEM_EXTENSIONS,
                self.extension_icon(context).as_deref(),
                &tip,
                self,
                sel!(performExtensionAction:),
            );
            button.setTag(isize::try_from(index).unwrap_or(0));
            // Extension icons are colored, so don't tint them.
            button.setContentTintColor(None);
            stack.insertArrangedSubview_atIndex(
                &button,
                isize::try_from(stack.arrangedSubviews().count()).unwrap_or(1) - 1,
            );
            buttons.push((entry.id.clone(), Retained::into_super(button)));
        }
        *self.ivars().extension_buttons.borrow_mut() = buttons;
        *self.ivars().extension_ids.borrow_mut() = current.into_iter().map(|(e, _)| e.id).collect();
        self.refresh_extension_site_mark();
    }

    /// The active page's URL and host, when it is a web page.
    /// The page on screen (its committed URL, not one still loading) and its host, for http(s).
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

    /// Indexes into `current_extensions()` of extensions asking for the active site.
    fn extensions_wanting_site(&self) -> Vec<usize> {
        let Some((url, _)) = self.active_site() else {
            return Vec::new();
        };
        self.current_extensions()
            .iter()
            .enumerate()
            .filter(|(_, (entry, _))| extensions::wants_site(entry, &url))
            .map(|(index, _)| index)
            .collect()
    }

    /// Fills the puzzle button while an extension asks for the active site.
    pub(crate) fn refresh_extension_site_mark(&self) {
        let Some(button) = self.ivars().extensions_button.get() else {
            return;
        };
        let wanting = !self.extensions_wanting_site().is_empty();
        let label = if wanting {
            tr!("extensions-toolbar-wants-site")
        } else {
            tr!("extensions-toolbar")
        };
        let symbol = if wanting {
            EXTENSIONS_WANT_SITE_SYMBOL
        } else {
            EXTENSIONS_SYMBOL
        };
        button.setImage(toolbar_symbol(symbol, &label).as_deref());
        button.setToolTip(Some(&NSString::from_str(&label)));
    }

    /// Grants exactly the extension and host the clicked item named.
    pub(crate) fn allow_extension_on_site(&self, item: &NSMenuItem) {
        let Some(target) = item
            .representedObject()
            .and_then(|o| o.downcast::<NSString>().ok())
            .map(|t| t.to_string())
        else {
            return;
        };
        let Some((id, host)) = target.split_once('\n') else {
            return;
        };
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
        for (index, (_, context)) in current.iter().enumerate() {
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
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, sel!(performExtensionAction:));
            item.setTag(isize::try_from(index).unwrap_or(0));
            item.setImage(self.extension_icon(context).as_deref());
            menu.addItem(&item);
        }
        let wanting = self.extensions_wanting_site();
        if let (false, Some((_, host))) = (wanting.is_empty(), self.active_site()) {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            for index in wanting {
                let Some((entry, context)) = current.get(index) else {
                    continue;
                };
                let item = menu_item(
                    mtm,
                    &tr!(
                        "extensions-allow-on-site",
                        name = extension_name(context),
                        host = host.as_str()
                    ),
                    None,
                    "",
                );
                item.set_target_action(self, sel!(allowExtensionOnSite:));
                // SAFETY: An NSString is a valid object for representedObject.
                unsafe {
                    item.setRepresentedObject(Some(&NSString::from_str(&format!(
                        "{}\n{host}",
                        entry.id
                    ))));
                }
                item.setImage(self.extension_icon(context).as_deref());
                menu.addItem(&item);
            }
        }
        if !current.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            let pinned = NSMenu::new(mtm);
            for (index, (entry, context)) in current.iter().enumerate() {
                let item = menu_item(mtm, &extension_name(context), None, "");
                item.setImage(self.extension_icon(context).as_deref());
                item.set_target_action(self, sel!(toggleExtensionPinned:));
                item.setTag(isize::try_from(index).unwrap_or(0));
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
        *self.ivars().extension_ids.borrow_mut() = current.into_iter().map(|(e, _)| e.id).collect();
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

    fn extension_id_at(&self, tag: isize) -> Option<String> {
        let index = usize::try_from(tag).ok()?;
        self.ivars().extension_ids.borrow().get(index).cloned()
    }

    /// Runs the extension's action on the current tab.
    pub(crate) fn perform_extension_action(&self, tag: isize) {
        let Some(id) = self.extension_id_at(tag) else {
            return;
        };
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

    pub(crate) fn toggle_extension_pinned(&self, tag: isize) {
        let Some(id) = self.extension_id_at(tag) else {
            return;
        };
        let pinned = extensions::installed()
            .iter()
            .any(|e| e.id == id && e.pinned);
        extensions::set_pinned(&id, !pinned);
    }

    /// Shows the extension popup under its toolbar button, or under the puzzle button.
    pub(crate) fn present_extension_popup(&self, action: &WKWebExtensionAction, id: &str) {
        let anchor: Option<Retained<NSView>> = self
            .ivars()
            .extension_buttons
            .borrow()
            .iter()
            .find(|(button_id, _)| button_id == id)
            .map(|(_, button)| Retained::into_super(Retained::into_super(button.clone())))
            .or_else(|| {
                self.ivars()
                    .extensions_button
                    .get()
                    .map(|b| Retained::into_super(Retained::into_super(b.clone())))
            });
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

pub(crate) fn sender_tag(sender: Option<&AnyObject>) -> Option<isize> {
    let sender = sender?;
    if let Some(item) = sender.downcast_ref::<NSMenuItem>() {
        return Some(item.tag());
    }
    sender.downcast_ref::<NSButton>().map(|b| b.tag())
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
