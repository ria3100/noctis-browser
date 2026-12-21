// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Fills passwords from the macOS Passwords app.
//!
//! WKWebView-based browsers cannot read iCloud Keychain passwords (the extension helper is
//! killed unless launched by an Apple-approved browser). Instead, pages with a password field
//! show a key button in the address bar that opens a sheet with native login fields, where
//! macOS offers AutoFill › Passwords…; the chosen values are then filled into the page.
//! `scripts::PASSWORD_WATCH` runs in the default client world and reports when password fields
//! appear or disappear. Back/forward cache restores do not rerun it, so pages are also checked
//! when loading finishes.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString, NSURL,
    ns_string as ns_str,
};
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
        let mtm = MainThreadMarker::new().expect("web view configurations are created on the main thread");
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
            &NSString::from_str(crate::scripts::PASSWORD_WATCH),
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

fn host_of(web_view: &WKWebView) -> Option<String> {
    web_view.url().and_then(|u| u.host()).map(|h| h.to_string())
}

pub(crate) fn open_passwords_app() {
    let url = NSURL::fileURLWithPath(&NSString::from_str(PASSWORDS_APP_PATH));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

impl WindowController {
    /// Asks for a user name and password (offering macOS AutoFill) and fills them into the
    /// active page's login form.
    pub(crate) fn present_password_fill(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let Some(host) = host_of(&web_view) else {
            return;
        };
        let secure = web_view
            .url()
            .and_then(|u| u.scheme())
            .is_some_and(|s| s.to_string() == "https");
        let mut message = tr!("window-fill-password-message");
        if !secure {
            message.push('\n');
            message.push_str(&tr!("privacy-login-not-encrypted"));
        }
        let (fields, user, password) = crate::prompts::login_fields(self.mtm(), "");
        let this = self.retain();
        let filled_host = host.clone();
        self.alert_sheet_titled(
            &tr!("window-fill-password-title", host = host),
            &message,
            &[tr!("window-fill-password"), tr!("privacy-cancel")],
            Some(&fields),
            move |ok| {
                let user_name = user.stringValue().to_string();
                let secret = password.stringValue().to_string();
                user.setStringValue(&NSString::new());
                password.setStringValue(&NSString::new());
                if !ok || secret.is_empty() {
                    return;
                }
                // The page may have navigated while the sheet was open.
                if host_of(&web_view).as_deref() != Some(filled_host.as_str()) {
                    return;
                }
                let this = this.clone();
                fill_login(&web_view, &user_name, &secret, move |filled| {
                    if !filled {
                        this.alert_sheet_titled(
                            &tr!("window-fill-password-no-field"),
                            "",
                            &[tr!("privacy-ok")],
                            None,
                            |_| {},
                        );
                    }
                });
            },
        );
    }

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

/// Fills the top frame's login form in the default client world, so page scripts cannot
/// intercept the call; `done` gets whether a password field was found.
fn fill_login(
    web_view: &WKWebView,
    user_name: &str,
    password: &str,
    done: impl Fn(bool) + 'static,
) {
    let body = format!(
        "return ({})(userName, password);",
        crate::scripts::PASSWORD_FILL
    );
    let arguments = NSDictionary::from_retained_objects(
        &[ns_str!("userName"), ns_str!("password")],
        &[
            Retained::into_super(Retained::into_super(NSString::from_str(user_name))),
            Retained::into_super(Retained::into_super(NSString::from_str(password))),
        ],
    );
    let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with an NSNumber (boolean) or nil.
        let filled = unsafe { result.as_ref() }
            .and_then(|r| r.downcast_ref::<NSNumber>())
            .is_some_and(NSNumber::boolValue);
        done(filled);
    });
    // SAFETY: On the main thread (WKWebView is MainThreadOnly); passes a function body, string
    // arguments, nil for the main frame, a world and a correctly typed handler.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&body),
            Some(&arguments),
            None,
            &WKContentWorld::defaultClientWorld(MainThreadMarker::from(web_view)),
            Some(&completion),
        );
    }
}
