// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブの Web ビュー。右クリックのメニューに、AI に頼む項目（要約・質問・選択した部分の説明）を足す。

use std::cell::Cell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSEvent, NSMenu, NSMenuItem, NSResponder, NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSError, NSObject, NSRect, NSString};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::window::{WindowController, controller_for_window};

/// WebKit の右クリックのメニューで、文章を選んでいるときに出る「コピー」の項目の名前
const COPY_ITEM_IDENTIFIER: &str = "WKMenuItemIdentifierCopy";

/// 選択した部分を説明してもらうときに送る文字数の上限
const SELECTION_MAX_CHARS: usize = 4000;

define_class!(
    /// タブの Web ビュー（右クリックのメニューに AI の項目を足す）
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPageWebView"]
    pub(crate) struct PageWebView;

    impl PageWebView {
        /// クリックなどで入力の対象になったとき、並べて表示しているならこちらを表示中のタブにする
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: WKWebView の同名のメソッドを呼ぶ（引数なし、BOOL を返す）
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted
                && let Some(controller) = self.window().and_then(|w| controller_for_window(&w))
            {
                controller.focus_split_web_view(self);
            }
            accepted
        }

        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, event: &NSEvent) {
            // SAFETY: WKWebView の同名のメソッドを、受け取った引数のまま呼ぶ
            let _: () = unsafe { msg_send![super(self), willOpenMenu: menu, withEvent: event] };
            if let Some(controller) = self.window().and_then(|w| controller_for_window(&w)) {
                controller.add_peek_menu_item(menu);
                controller.add_ai_menu_items(menu);
            }
        }
    }
);

impl PageWebView {
    /// タブの Web ビューを作る
    pub(crate) fn make(
        mtm: MainThreadMarker,
        frame: NSRect,
        configuration: &WKWebViewConfiguration,
    ) -> Retained<WKWebView> {
        // SAFETY: WKWebView の指定イニシャライザを、型どおりの引数で呼ぶ
        let this: Retained<Self> = unsafe {
            msg_send![Self::alloc(mtm), initWithFrame: frame, configuration: configuration]
        };
        Retained::into_super(this)
    }
}

impl WindowController {
    /// 右クリックのメニューに、AI に頼む項目を足す（プライベートウィンドウでは足さない）
    fn add_ai_menu_items(&self, menu: &NSMenu) {
        if self.is_private() {
            return;
        }
        let mtm = self.mtm();
        let selected = menu.itemArray().iter().any(|item| {
            item.identifier()
                .is_some_and(|id| id.to_string() == COPY_ITEM_IDENTIFIER)
        });
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let mut entries = vec![
            ("このページを AI で要約", sel!(summarizePage:)),
            ("このページについて AI に質問", sel!(askAboutPage:)),
        ];
        if selected {
            entries.insert(
                0,
                ("選択した部分をその場で解説", sel!(explainSelectionInline:)),
            );
            entries.insert(
                1,
                (
                    "選択した部分を AI に説明してもらう",
                    sel!(explainSelection:),
                ),
            );
        }
        for (title, action) in entries {
            let item = menu_item(mtm, title, Some(action), "");
            item.set_target_action(self, action);
            menu.addItem(&item);
        }
    }

    /// 表示中のタブについて AI に頼む（チャットを開き、タブを添付する。`prompt` があればすぐ送る）
    pub(crate) fn ask_ai_about_page(&self, prompt: Option<&str>) {
        if self.is_private() {
            return;
        }
        let Some(tab) = self.agent_tabs().into_iter().find(|tab| tab.active) else {
            return;
        };
        let Some(space) = tab.space else {
            return;
        };
        if !self.chat_visible() {
            self.show_chat();
        }
        if let Some(panel) = self.chat_panel() {
            panel.ask_about_tab(tab.id.raw(), &space, prompt);
        }
    }

    /// 選んだ文章を読み、説明を頼む（選んでいなければ何もしない）
    pub(crate) fn explain_selection(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let this = Cell::new(Some(self.retain()));
        let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            let Some(this) = this.take() else { return };
            // SAFETY: WebKit がメインスレッドで、結果（または nil）を渡して呼ぶ
            let text = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSString>().map(ToString::to_string))
                .unwrap_or_default();
            let text = text.trim();
            if text.is_empty() {
                return;
            }
            let quoted: String = text.chars().take(SELECTION_MAX_CHARS).collect();
            let quoted = quoted
                .lines()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n");
            this.ask_ai_about_page(Some(&format!(
                "このページの次の部分を説明してください。\n\n{quoted}"
            )));
        });
        web_view.evaluate_script("String(window.getSelection() || '')", Some(&completion));
    }
}
