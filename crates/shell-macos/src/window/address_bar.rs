// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! アドレスバー（入力・候補・鍵の表示）。

use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSControl, NSTextView};
use objc2_foundation::NSString;
use url::Url;

use crate::ui::is_same_object;
use crate::ui::symbol_image;
use crate::webkit::load;
use crate::window::WindowController;
use crate::{library, security, suggestions};

pub(crate) const ADDRESS_BAR_MIN_WIDTH: f64 = 240.0;

pub(crate) const ADDRESS_BAR_MAX_WIDTH: f64 = 640.0;

pub(crate) const ADDRESS_BAR_HEIGHT: f64 = 28.0;

pub(crate) const ADDRESS_BAR_CORNER_RADIUS: f64 = 8.0;

/// アドレスバー背景の濃さ（文字色に対する不透明度）
pub(crate) const ADDRESS_BAR_FILL_ALPHA: f64 = 0.1;

/// アドレスバーの左右の内側の余白
pub(crate) const ADDRESS_BAR_PADDING: f64 = 10.0;

/// プライベートウィンドウのアドレスバーの背景（紫）の濃さ
pub(crate) const PRIVATE_ADDRESS_BAR_ALPHA: f64 = 0.35;

/// アドレスバーの右端から星（ブックマーク）までの間隔
pub(crate) const BOOKMARK_BUTTON_INSET: f64 = 6.0;

impl WindowController {
    pub(crate) fn select_address_bar(&self) {
        if let Some(field) = self.ivars().address_bar.get() {
            // SAFETY: メインスレッドから、ウィンドウに追加済みのテキストフィールドに対して呼ぶ。
            unsafe { field.selectText(None) };
        }
    }

    pub(crate) fn is_address_bar(&self, control: &NSControl) -> bool {
        self.ivars()
            .address_bar
            .get()
            .is_some_and(|a| is_same_object(&**a, control))
    }

    /// アドレスバーの入力中のキー操作。↑↓ で候補を選び、esc で候補を閉じる。処理したら true
    pub(crate) fn address_bar_command(&self, text_view: &NSTextView, command: Sel) -> bool {
        let Some(popup) = self.ivars().suggestions.get().filter(|p| p.is_visible()) else {
            return false;
        };
        let delta = if command == sel!(moveDown:) {
            1
        } else if command == sel!(moveUp:) {
            -1
        } else if command == sel!(cancelOperation:) {
            // 選ぶ前の入力に戻して候補を閉じる
            text_view.setString(&NSString::from_str(&popup.typed()));
            self.hide_suggestions();
            return true;
        } else {
            return false;
        };
        if let Some(text) = popup.move_selection(delta) {
            text_view.setString(&NSString::from_str(&text));
        }
        true
    }

    /// アドレスバーの入力に合う候補（ブックマークと履歴）を出す
    pub(crate) fn update_suggestions(&self) {
        let (Some(window), Some(address_bar), Some(anchor)) = (
            self.ivars().window.get(),
            self.ivars().address_bar.get(),
            self.ivars().address_box.get(),
        ) else {
            return;
        };
        let typed = address_bar
            .currentEditor()
            .map(|editor| editor.string().to_string())
            .unwrap_or_else(|| address_bar.stringValue().to_string());
        let items = if typed.trim().is_empty() {
            Vec::new()
        } else {
            library::with_storage(|s| s.suggestions(&typed, suggestions::LIMIT))
                .and_then(Result::ok)
                .unwrap_or_default()
        };
        let popup = self
            .ivars()
            .suggestions
            .get_or_init(|| suggestions::SuggestionsPopup::new(self.mtm()));
        popup.show(window, anchor, &typed, items);
    }

    pub(crate) fn hide_suggestions(&self) {
        if let Some(popup) = self.ivars().suggestions.get() {
            popup.hide();
        }
    }

    /// 候補をクリックした。表示中のタブで開く
    pub(crate) fn suggestion_clicked(&self, index: usize) {
        let url = self
            .ivars()
            .suggestions
            .get()
            .and_then(|p| p.url_at(index))
            .and_then(|u| Url::parse(&u).ok());
        self.hide_suggestions();
        let Some(url) = url else {
            return;
        };
        if self.active_web_view().is_none() {
            self.open_blank_tab();
        }
        if let Some(web_view) = self.active_web_view() {
            if let Some(address_bar) = self.ivars().address_bar.get() {
                address_bar.setStringValue(&NSString::from_str(url.as_str()));
            }
            load(&web_view, &url);
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
        }
    }

    /// アドレスバーの鍵を、表示中のページの接続の安全性に合わせる
    pub(crate) fn refresh_security_button(&self) {
        let Some((button, leading_plain, leading_with_icon)) = self.ivars().security_button.get()
        else {
            return;
        };
        let symbol = self
            .active_web_view()
            .and_then(|web_view| security::symbol(security::state(&web_view)));
        match symbol {
            Some((name, label)) => {
                button.setImage(symbol_image(name, label).as_deref());
                button.setToolTip(Some(&NSString::from_str(label)));
                button.setHidden(false);
                leading_plain.setActive(false);
                leading_with_icon.setActive(true);
            }
            None => {
                button.setHidden(true);
                leading_with_icon.setActive(false);
                leading_plain.setActive(true);
            }
        }
    }
}
