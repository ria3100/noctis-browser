// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Adjustments to the page context menu.

use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::{NSCopying, NSProcessInfo, NSString, NSURL};
use objc2_web_kit::{WKNavigationAction, WKWebView};

use crate::ui::symbol_image;
use crate::webkit::responds_to;
use crate::window::WindowController;

pub(crate) const NEW_TAB_SYMBOL: &str = "plus.square.on.square";

/// Seconds within which WebKit asks for the window after an item is forwarded to it.
const FORWARD_TIMEOUT: f64 = 2.0;

/// Where a link chosen in the context menu opens.
#[derive(Clone, Copy)]
pub(crate) enum LinkTarget {
    Tab,
    Preview,
}

/// The link a context menu was opened on, with a copy of WebKit's own "open link in new window"
/// item for it. Sending that item makes WebKit ask for a window (`createWebView`) and load the
/// link into it as the page's navigation, so another site sees it as cross-site; a request made
/// from the URL would be the user's own.
pub(crate) struct ContextLink {
    web_view: Weak<WKWebView>,
    link: Retained<NSURL>,
    item: Retained<NSMenuItem>,
    /// Where the forwarded item's window goes, and when it was forwarded (system uptime).
    forwarded: Option<(LinkTarget, f64)>,
}

/// A context menu item carrying `url` as its representedObject.
pub(crate) fn context_menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Sel,
    target: &AnyObject,
    url: &NSURL,
) -> Retained<NSMenuItem> {
    let item = menu_item(mtm, title, None, "");
    item.set_target_action(target, action);
    set_represented_object(&item, url);
    item
}

impl WindowController {
    /// Replaces the "open in new window" items. WebKit routes them all through
    /// createWebView (a tab here), so their titles would not match the behaviour.
    pub(crate) fn adjust_context_menu(
        &self,
        web_view: &WKWebView,
        menu: &NSMenu,
        element: &AnyObject,
    ) {
        self.ivars().context_link.replace(None);
        let hit_test: Option<Retained<AnyObject>> = if responds_to(element, sel!(hitTestResult)) {
            // SAFETY: Private API checked with respondsToSelector:; returns
            // `_WKHitTestResult *` or nil, received as Option.
            unsafe { msg_send![element, hitTestResult] }
        } else {
            None
        };
        // Private getters (absoluteLinkURL / absoluteImageURL). valueForKey: throws on
        // unknown keys, so only call them when the method exists.
        let url_of = |selector: Sel| -> Option<Retained<NSURL>> {
            let hit_test = hit_test.as_ref()?;
            if !responds_to(&**hit_test, selector) {
                return None;
            }
            // SAFETY: Getter checked with respondsToSelector:; returns an object or nil, type-checked via downcast.
            let value: Option<Retained<AnyObject>> =
                unsafe { msg_send![&**hit_test, performSelector: selector] };
            value?.downcast::<NSURL>().ok()
        };
        let link = url_of(sel!(absoluteLinkURL));
        let image = url_of(sel!(absoluteImageURL));
        let mtm = self.mtm();
        let items = menu.itemArray();
        for item in &items {
            let identifier = objc2_app_kit::NSUserInterfaceItemIdentification::identifier(&*item)
                .map_or_default(|i| i.to_string());
            if identifier == "WKMenuItemIdentifierOpenLinkInNewWindow"
                && let Some(link) = &link
            {
                self.ivars().context_link.replace(Some(ContextLink {
                    web_view: Weak::from(web_view),
                    link: link.clone(),
                    item: item.copy(),
                    forwarded: None,
                }));
                let tab_item = menu_item(mtm, &tr!("window-open-link-in-new-tab"), None, "");
                tab_item.set_target_action(self, sel!(openContextLinkInNewTab:));
                tab_item.setImage(
                    symbol_image(NEW_TAB_SYMBOL, &tr!("window-new-tab-label")).as_deref(),
                );
                let index = menu.indexOfItem(&item);
                menu.insertItem_atIndex(&tab_item, index);
                item.set_target_action(self, sel!(openURLInNewWindow:));
                set_represented_object(&item, link);
                // New windows from a private window are already private.
                if !self.is_private() {
                    let private_item = context_menu_item(
                        mtm,
                        &tr!("window-open-link-in-private-window"),
                        sel!(openURLInPrivateWindow:),
                        self,
                        link,
                    );
                    menu.insertItem_atIndex(&private_item, index + 2);
                }
            } else if identifier == "WKMenuItemIdentifierOpenImageInNewWindow"
                && let Some(image) = &image
            {
                item.setTitle(&NSString::from_str(&tr!("window-open-image-in-new-tab")));
                item.setImage(
                    symbol_image(NEW_TAB_SYMBOL, &tr!("window-new-tab-label")).as_deref(),
                );
                item.set_target_action(self, sel!(openURLInNewTab:));
                set_represented_object(&item, image);
            }
        }
    }
}

impl WindowController {
    /// Whether the context menu was opened on a link (for "Preview Link").
    pub(crate) fn has_context_link(&self) -> bool {
        self.ivars().context_link.borrow().is_some()
    }

    /// Sends WebKit's own item for the context menu's link; `window_for_context_link` then places
    /// the window WebKit asks for.
    pub(crate) fn forward_context_link(&self, target: LinkTarget) {
        let item = {
            let mut context = self.ivars().context_link.borrow_mut();
            let Some(context) = context.as_mut() else {
                return;
            };
            context.forwarded = Some((target, NSProcessInfo::processInfo().systemUptime()));
            context.item.clone()
        };
        let Some(action) = item.action() else {
            return;
        };
        let target = item.target();
        // SAFETY: Sends WebKit's item's own action to its own target, with a copy of the item
        // (same tag) as the sender, as AppKit does when the item is chosen.
        unsafe {
            NSApplication::sharedApplication(self.mtm()).sendAction_to_from(
                action,
                target.as_deref(),
                Some(&item),
            );
        }
    }

    /// Where the window `opener` asks for goes, when it is the context menu's link forwarded just
    /// before; the link must be the one the menu was opened on.
    pub(crate) fn window_for_context_link(
        &self,
        opener: &WKWebView,
        action: &WKNavigationAction,
    ) -> Option<(LinkTarget, Retained<NSURL>)> {
        let mut context = self.ivars().context_link.borrow_mut();
        let current = context.as_mut()?;
        let (target, at) = current.forwarded.take()?;
        let now = NSProcessInfo::processInfo().systemUptime();
        let same_view = current
            .web_view
            .load()
            .is_some_and(|view| crate::ui::is_same_object(&*view, opener));
        // SAFETY: request and URL are getters without arguments.
        let requested = unsafe { action.request().URL() }.and_then(|url| url.absoluteString());
        let same_link = requested.is_some_and(|url| Some(url) == current.link.absoluteString());
        (now - at <= FORWARD_TIMEOUT && same_view && same_link)
            .then(|| (target, current.link.clone()))
    }
}
