// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS のパスワードアプリを開く。
//!
//! WKWebView を使うブラウザからは、iCloud キーチェーンのパスワードを読めない
//! （Chrome 拡張が使う補助アプリは、Apple が認めたブラウザから起動しないと強制終了される）。
//! そこで、パスワードの欄があるページではアドレスバーに鍵のボタンを出し、押すとパスワードアプリを開く。
//! パスワードアプリにはサイトを指定して開く手段がないので、アプリを開くだけにする。
//! パスワードの欄があるかは、読み込みが終わったときに調べる（後から出てくる欄は見ない）。

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, Message};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSError, NSNumber, NSString, NSURL};
use objc2_web_kit::WKWebView;

use super::{TabId, WindowController};
use crate::cocoa::WebViewExt;

/// パスワードアプリの場所
const PASSWORDS_APP_PATH: &str = "/System/Applications/Passwords.app";

/// ページにパスワードの欄があるか（iframe の中は見ない）
const PASSWORD_FIELD_SCRIPT: &str = "!!document.querySelector('input[type=password]')";

/// パスワードアプリを開く
pub(crate) fn open_passwords_app() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(PASSWORDS_APP_PATH));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

impl WindowController {
    /// 読み込みが終わったページに、パスワードの欄があるか調べる
    pub(crate) fn check_password_field(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        let this = self.retain();
        let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit はメインスレッドで、NSNumber（真偽値）または nil を渡して呼ぶ
            let found = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSNumber>())
                .is_some_and(NSNumber::boolValue);
            this.set_has_password_field(id, found);
        });
        web_view.evaluate_script(PASSWORD_FIELD_SCRIPT, Some(&handler));
    }

    /// タブのページにパスワードの欄があるかを覚え、アドレスバーの鍵のボタンを合わせる
    pub(crate) fn set_has_password_field(&self, id: TabId, found: bool) {
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
        {
            tab.has_password_field = found;
        }
        self.refresh_password_button();
    }

    /// アドレスバーの鍵のボタンを、表示中のページにパスワードの欄があるときだけ出す
    pub(crate) fn refresh_password_button(&self) {
        let Some(button) = self.ivars().password_button.get() else {
            return;
        };
        let active = self.ivars().active_tab.get();
        let found = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .any(|t| Some(t.id) == active && t.has_password_field);
        button.setHidden(!found);
    }
}
