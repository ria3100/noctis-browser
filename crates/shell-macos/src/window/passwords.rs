// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Opens the macOS Passwords app.
//!
//! WKWebView-based browsers cannot read iCloud Keychain passwords (the extension helper is
//! killed unless launched by an Apple-approved browser), so pages with a password field show a
//! key button in the address bar that opens the Passwords app. The app cannot be opened to a
//! specific site.
//! `PASSWORD_WATCH_SCRIPT` runs in the default client world and reports when password fields
//! appear or disappear. Back/forward cache restores do not rerun it, so pages are also checked
//! when loading finishes.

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

const PASSWORDS_APP_PATH: &str = "/System/Applications/Passwords.app";

/// Top frame only; iframes are not checked.
const PASSWORD_FIELD_SCRIPT: &str = "!!document.querySelector('input[type=password]')";

const MESSAGE_NAME: &str = "noctisPasswordField";

/// Rechecks shortly after each DOM change and reports only when the result changes.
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
    /// Receives password-field messages; one instance shared by all windows.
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
            // SAFETY: Called on the main thread; only reads the message body (a boolean) and the web view.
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
    static HANDLER: Retained<PasswordFieldHandler> = {
        let mtm = MainThreadMarker::new().expect("Web ビューの設定はメインスレッドで作る");
        // SAFETY: An NSObject subclass that is ready to use after init.
        unsafe { msg_send![PasswordFieldHandler::alloc(mtm), init] }
    };
}

pub(crate) fn install_password_watch(
    mtm: MainThreadMarker,
    configuration: &WKWebViewConfiguration,
) {
    // SAFETY: On the main thread, adds a script and handler to a fresh configuration's
    // userContentController. The handler is kept in a thread_local for the app's lifetime.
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

pub(crate) fn open_passwords_app() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(PASSWORDS_APP_PATH));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

impl WindowController {
    pub(crate) fn check_password_field(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        let this = self.retain();
        let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit calls this on the main thread with an NSNumber (boolean) or nil.
            let found = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSNumber>())
                .is_some_and(NSNumber::boolValue);
            this.set_has_password_field(id, found);
        });
        web_view.evaluate_script(PASSWORD_FIELD_SCRIPT, Some(&handler));
    }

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
