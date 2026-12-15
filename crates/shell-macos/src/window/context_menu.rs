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
use crate::webkit::responds_to;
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
    // SAFETY: action は target が持つメソッド（openURLInNewTab: など）。項目は作ったばかり
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::new(),
        )
    };
    // SAFETY: target は弱参照。target（WindowController）はメニューを出しているウィンドウより長く生きる
    unsafe { item.setTarget(Some(target)) };
    // SAFETY: representedObject は NSURL で、action 側が downcast で確かめて読む
    unsafe { item.setRepresentedObject(Some(url)) };
    item
}

impl WindowController {
    /// 右クリックメニューの、新規ウインドウで開く項目を作り替える。
    /// WebKit の既定ではどれも createWebView（noctis ではタブ）になり、項目名と動きが合わないため
    pub(crate) fn adjust_context_menu(&self, menu: &NSMenu, element: &AnyObject) {
        let hit_test: Option<Retained<AnyObject>> = if responds_to(element, sel!(hitTestResult)) {
            // SAFETY: 確かめた非公開 API。_WKContextMenuElementInfo の
            // `- (_WKHitTestResult *)hitTestResult` を想定し、nil も Option で受ける
            unsafe { msg_send![element, hitTestResult] }
        } else {
            None
        };
        // 非公開の getter（absoluteLinkURL / absoluteImageURL）。ないキーの valueForKey: は例外になるので、
        // メソッドがあるときだけ呼ぶ
        let url_of = |selector: Sel| -> Option<Retained<NSURL>> {
            let hit_test = hit_test.as_ref()?;
            if !responds_to(&**hit_test, selector) {
                return None;
            }
            // SAFETY: 確かめた getter。オブジェクト（NSURL）か nil を返す。型は downcast で確かめる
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
                    "リンクを新しいタブで開く",
                    sel!(openURLInNewTab:),
                    self,
                    link,
                );
                tab_item.setImage(symbol_image(NEW_TAB_SYMBOL, "新しいタブ").as_deref());
                let index = menu.indexOfItem(&item);
                menu.insertItem_atIndex(&tab_item, index);
                // SAFETY: target は弱参照。self（WindowController）はウィンドウが閉じるまで一覧（registry）が持っている。openURLInNewWindow: は self が持つメソッド
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(openURLInNewWindow:)));
                }
                // SAFETY: representedObject は NSURL で、openURLInNewWindow: が downcast で確かめて読む
                unsafe { item.setRepresentedObject(Some(link)) };
            } else if identifier == "WKMenuItemIdentifierOpenImageInNewWindow"
                && let Some(image) = &image
            {
                item.setTitle(&NSString::from_str("画像を新しいタブで開く"));
                item.setImage(symbol_image(NEW_TAB_SYMBOL, "新しいタブ").as_deref());
                // SAFETY: target は弱参照。self（WindowController）はウィンドウが閉じるまで一覧（registry）が持っている。openURLInNewTab: は self が持つメソッド
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(openURLInNewTab:)));
                }
                // SAFETY: representedObject は NSURL で、openURLInNewTab: が downcast で確かめて読む
                unsafe { item.setRepresentedObject(Some(image)) };
            }
        }
    }
}
