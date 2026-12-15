// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページの右クリックメニューの調整。

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{NSString, NSURL};

use crate::ui::symbol_image;
use crate::window::WindowController;

/// 右クリックメニューの「新しいタブで開く」のアイコン
pub(crate) const NEW_TAB_SYMBOL: &str = "plus.square.on.square";

/// 右クリックメニューに足す項目（`url` を representedObject に持つ）
pub(crate) fn context_menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Sel,
    target: &AnyObject,
    url: &NSURL,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::new(),
        )
    };
    unsafe { item.setTarget(Some(target)) };
    unsafe { item.setRepresentedObject(Some(url)) };
    item
}

impl WindowController {
    /// 右クリックメニューの、新規ウインドウで開く項目を作り替える。
    /// WebKit の既定ではどれも createWebView（noctis ではタブ）になり、項目名と動きが合わないため
    pub(crate) fn adjust_context_menu(&self, menu: &NSMenu, element: &AnyObject) {
        let hit_test: Option<Retained<AnyObject>> = unsafe { msg_send![element, hitTestResult] };
        let url_of = |key: &str| -> Option<Retained<NSURL>> {
            let hit_test = hit_test.as_ref()?;
            let value: Option<Retained<AnyObject>> =
                unsafe { msg_send![&**hit_test, valueForKey: &*NSString::from_str(key)] };
            value?.downcast::<NSURL>().ok()
        };
        let link = url_of("absoluteLinkURL");
        let image = url_of("absoluteImageURL");
        let mtm = self.mtm();
        let items = menu.itemArray();
        for item in items.iter() {
            let identifier = objc2_app_kit::NSUserInterfaceItemIdentification::identifier(&*item)
                .map(|i| i.to_string())
                .unwrap_or_default();
            if identifier == "WKMenuItemIdentifierOpenLinkInNewWindow"
                && let Some(link) = &link
            {
                let tab_item = context_menu_item(
                    mtm,
                    "リンクを新しいタブで開く",
                    sel!(openURLInNewTab:),
                    self,
                    link,
                );
                tab_item.setImage(symbol_image(NEW_TAB_SYMBOL, "新しいタブ").as_deref());
                let index = menu.indexOfItem(&item);
                menu.insertItem_atIndex(&tab_item, index);
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(openURLInNewWindow:)));
                }
                unsafe { item.setRepresentedObject(Some(link)) };
            } else if identifier == "WKMenuItemIdentifierOpenImageInNewWindow"
                && let Some(image) = &image
            {
                item.setTitle(&NSString::from_str("画像を新しいタブで開く"));
                item.setImage(symbol_image(NEW_TAB_SYMBOL, "新しいタブ").as_deref());
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(openURLInNewTab:)));
                }
                unsafe { item.setRepresentedObject(Some(image)) };
            }
        }
    }
}
