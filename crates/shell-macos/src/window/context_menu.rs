// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Adjustments to the page context menu.

use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{NSString, NSURL};

use crate::ui::symbol_image;
use crate::webkit::responds_to;
use crate::window::WindowController;

pub(crate) const NEW_TAB_SYMBOL: &str = "plus.square.on.square";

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
    pub(crate) fn adjust_context_menu(&self, menu: &NSMenu, element: &AnyObject) {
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
                let tab_item = context_menu_item(
                    mtm,
                    &tr!("window-open-link-in-new-tab"),
                    sel!(openURLInNewTab:),
                    self,
                    link,
                );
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
