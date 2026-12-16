// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS のパスワードアプリを開く。
//!
//! WKWebView を使うブラウザからは、iCloud キーチェーンのパスワードを読めない
//! （Chrome 拡張が使う補助アプリは、Apple が認めたブラウザから起動しないと強制終了される）。
//! そこで、パスワードの欄があるページではアドレスバーに鍵のボタンを出し、押すとパスワードアプリを開く。
//! パスワードアプリにはサイトを指定して開く手段がないので、アプリを開くだけにする。
//! パスワードの欄があるかは、ページに入れたスクリプト（`PASSWORD_WATCH_SCRIPT`）が見張り、
//! 欄が出たり消えたりしたら知らせる（後から出てくるログインの画面にも合わせる）。
//! スクリプトはページのスクリプトから見えない世界（既定のクライアントの世界）で動かす。
//! 戻る・進むでキャッシュから表示したときはスクリプトが動き直さないので、読み込みが終わったときにも調べる。

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use super::{TabId, WindowController, all_controllers};
use crate::cocoa::WebViewExt;

/// パスワードアプリの場所
const PASSWORDS_APP_PATH: &str = "/System/Applications/Passwords.app";

/// ページにパスワードの欄があるか（iframe の中は見ない）
const PASSWORD_FIELD_SCRIPT: &str = "!!document.querySelector('input[type=password]')";

/// ページのスクリプトから知らせを受け取る名前
const MESSAGE_NAME: &str = "noctisPasswordField";

/// パスワードの欄を見張るスクリプト。ページが変わる（要素が増える・減る、type が変わる）たびに、
/// 少し待ってから欄があるかを調べ、前と変わったときだけ知らせる
const PASSWORD_WATCH_SCRIPT: &str = r"(() => {
  let last = null;
  let waiting = false;
  const check = () => {
    waiting = false;
    const found = !!document.querySelector('input[type=password]');
    if (found !== last) {
      last = found;
      window.webkit.messageHandlers.noctisPasswordField.postMessage(found);
    }
  };
  const later = () => {
    if (!waiting) {
      waiting = true;
      setTimeout(check, 300);
    }
  };
  new MutationObserver(later).observe(document.documentElement, {
    childList: true, subtree: true, attributes: true, attributeFilter: ['type'],
  });
  check();
})();";

define_class!(
    /// パスワードの欄を見張るスクリプトからの知らせを受け取る（全ウィンドウで 1 つ）
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPasswordFieldHandler"]
    struct PasswordFieldHandler;

    unsafe impl NSObjectProtocol for PasswordFieldHandler {}

    unsafe impl WKScriptMessageHandler for PasswordFieldHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_script_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            // SAFETY: メインスレッドで呼ばれ、知らせの中身（スクリプトが送った真偽値）と Web ビューを読むだけ
            let (body, web_view) = unsafe { (message.body(), message.webView()) };
            let found = body
                .downcast_ref::<NSNumber>()
                .is_some_and(NSNumber::boolValue);
            if let Some(web_view) = web_view {
                for controller in all_controllers() {
                    if let Some(id) = controller.tab_of(&web_view) {
                        controller.set_has_password_field(id, found);
                    }
                }
            }
        }
    }
);

thread_local! {
    /// 知らせを受け取るオブジェクト（すべての Web ビューの設定で共有する）
    static HANDLER: Retained<PasswordFieldHandler> = {
        let mtm = MainThreadMarker::new().expect("Web ビューの設定はメインスレッドで作る");
        // SAFETY: NSObject の子クラスで、init で使える状態になる
        unsafe { msg_send![PasswordFieldHandler::alloc(mtm), init] }
    };
}

/// Web ビューの設定に、パスワードの欄を見張るスクリプトと、その知らせの受け口を入れる
pub(crate) fn install_password_watch(
    mtm: MainThreadMarker,
    configuration: &WKWebViewConfiguration,
) {
    // SAFETY: メインスレッドで、作ったばかりの設定の userContentController にスクリプトと受け口を足すだけ。
    // 受け口は thread_local で保持し、アプリが終わるまで生きる
    unsafe {
        let world = WKContentWorld::defaultClientWorld(mtm);
        let controller = configuration.userContentController();
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(PASSWORD_WATCH_SCRIPT),
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
            &world,
        );
        controller.addUserScript(&script);
        HANDLER.with(|handler| {
            controller.addScriptMessageHandler_contentWorld_name(
                ProtocolObject::from_ref(&**handler),
                &world,
                &NSString::from_str(MESSAGE_NAME),
            );
        });
    }
}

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
