// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shows page dialogs (alert / confirm / prompt / file chooser) as sheets.
//!
//! WebKit's completion handlers must be called exactly once: never calling hangs the page,
//! calling twice makes WebKit throw.

use block2::RcBlock;
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSSecureTextField, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation,
    NSView,
};
use objc2_foundation::{
    NSArray, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLAuthenticationMethodDefault, NSURLAuthenticationMethodHTTPBasic,
    NSURLAuthenticationMethodHTTPDigest, NSURLAuthenticationMethodNTLM, NSURLCredential,
    NSURLCredentialPersistence, NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{WKOpenPanelParameters, WKSecurityOrigin};

use crate::window::WindowController;

const ALERT_TITLE: &str = "このページからのメッセージ";
const OK: &str = "OK";
const CANCEL: &str = "キャンセル";

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

impl WindowController {
    pub(crate) fn present_alert(&self, message: &NSString, done: RcBlock<dyn Fn()>) {
        self.alert_sheet(&message.to_string(), &[OK], None, move |_| done.call(()));
    }

    pub(crate) fn present_confirm(&self, message: &NSString, done: RcBlock<dyn Fn(Bool)>) {
        self.alert_sheet(&message.to_string(), &[OK, CANCEL], None, move |ok| {
            done.call((Bool::new(ok),));
        });
    }

    pub(crate) fn present_text_input(
        &self,
        prompt: &NSString,
        default_text: Option<&NSString>,
        done: RcBlock<dyn Fn(*mut NSString)>,
    ) {
        let field = NSTextField::textFieldWithString(
            default_text
                .map(std::string::ToString::to_string)
                .as_deref()
                .map(ns)
                .as_deref()
                .unwrap_or(&ns("")),
            self.mtm(),
        );
        field.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(260.0, 24.0),
        ));
        let field_for_handler = field.clone();
        self.alert_sheet(
            &prompt.to_string(),
            &[OK, CANCEL],
            Some(&field),
            move |ok| {
                if ok {
                    let value = field_for_handler.stringValue();
                    done.call((Retained::as_ptr(&value).cast_mut(),));
                } else {
                    done.call((std::ptr::null_mut(),));
                }
            },
        );
    }

    pub(crate) fn present_open_panel(
        &self,
        parameters: &WKOpenPanelParameters,
        done: RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
        let Some(window) = self.window() else {
            done.call((std::ptr::null_mut(),));
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        // SAFETY: Reads getters of the valid WKOpenPanelParameters from WebKit and applies them to the panel.
        unsafe {
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(parameters.allowsDirectories());
            panel.setAllowsMultipleSelection(parameters.allowsMultipleSelection());
        }
        let panel_for_handler = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response == NSModalResponseOK {
                let urls = panel_for_handler.URLs();
                done.call((Retained::as_ptr(&urls).cast_mut(),));
            } else {
                done.call((std::ptr::null_mut(),));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(window, &handler);
    }

    /// HTTP authentication (Basic etc.): asks for credentials; cancelling falls back to default
    /// handling, which shows the server's 401 page. Other challenges (e.g. server trust) use WebKit's default.
    pub(crate) fn present_authentication(
        &self,
        challenge: &NSURLAuthenticationChallenge,
        done: RcBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>,
    ) {
        // WebKit passes a forwarding proxy (WKObject) that fails objc2's debug method checks,
        // so use the real target.
        let challenge = forwarding_target(challenge, objc2::sel!(protectionSpace));
        let space = challenge.protectionSpace();
        let space = forwarding_target(&*space, objc2::sel!(host));
        let method = space.authenticationMethod();
        // SAFETY: Only reads constants defined by Foundation.
        let asks_password = unsafe {
            [
                NSURLAuthenticationMethodHTTPBasic,
                NSURLAuthenticationMethodHTTPDigest,
                NSURLAuthenticationMethodNTLM,
                NSURLAuthenticationMethodDefault,
            ]
        }
        .iter()
        .any(|m| method.isEqualToString(m));
        if !asks_password {
            done.call((
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                std::ptr::null_mut(),
            ));
            return;
        }

        let mtm = self.mtm();
        let user = NSTextField::textFieldWithString(
            &challenge
                .proposedCredential()
                .and_then(|c| c.user())
                .unwrap_or_else(|| ns("")),
            mtm,
        );
        user.setPlaceholderString(Some(&ns("ユーザー名")));
        let password: Retained<NSSecureTextField> = NSSecureTextField::new(mtm);
        password.setPlaceholderString(Some(&ns("パスワード")));
        for field in [&*user, &**password] {
            field
                .widthAnchor()
                .constraintEqualToConstant(260.0)
                .setActive(true);
        }
        let fields = NSStackView::stackViewWithViews(
            &NSArray::from_retained_slice(&[
                Retained::into_super(Retained::into_super(user.clone())),
                Retained::into_super(Retained::into_super(Retained::into_super(password.clone()))),
            ]),
            mtm,
        );
        fields.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        fields.setSpacing(8.0);
        fields.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(260.0, 56.0),
        ));

        let host = space.host().to_string();
        let mut message = match space.realm().map(|r| r.to_string()) {
            Some(realm) if !realm.is_empty() => format!("「{realm}」へのログインが必要です。"),
            _ => "ログインが必要です。".to_owned(),
        };
        if challenge.previousFailureCount() > 0 {
            message.push_str("\nユーザー名またはパスワードが正しくありません。");
        }
        if !space.receivesCredentialSecurely() {
            message.push_str(
                "\nこの接続は暗号化されていないため、パスワードが盗み見られるおそれがあります。",
            );
        }
        let user_for_handler = user.clone();
        let password_for_handler = password.clone();
        self.alert_sheet_titled(
            &format!("{host} にログイン"),
            &message,
            &["ログイン", CANCEL],
            Some(&fields),
            move |ok| {
                if ok {
                    let credential = NSURLCredential::credentialWithUser_password_persistence(
                        &user_for_handler.stringValue(),
                        &password_for_handler.stringValue(),
                        NSURLCredentialPersistence::ForSession,
                    );
                    done.call((
                        NSURLSessionAuthChallengeDisposition::UseCredential,
                        Retained::as_ptr(&credential).cast_mut(),
                    ));
                } else {
                    done.call((
                        NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                        std::ptr::null_mut(),
                    ));
                }
            },
        );
    }

    /// Asks permission for camera, microphone, location, etc. Always calls `done(granted)` once.
    pub(crate) fn present_permission(
        &self,
        origin: &WKSecurityOrigin,
        what: &str,
        remembered: bool,
        done: impl Fn(bool) + 'static,
    ) {
        let origin = forwarding_target(origin, objc2::sel!(host));
        // SAFETY: `forwarding_target` returned the real WKSecurityOrigin that responds to `host`.
        let host = unsafe { origin.host() }.to_string();
        let host = if host.is_empty() {
            "このページ".to_owned()
        } else {
            format!("「{host}」")
        };
        self.alert_sheet_titled(
            &format!("{host}が{what}の使用を求めています"),
            &if remembered {
                format!("許可すると、このページで{what}が使われます。選んだ内容はこのスペースに記録され、次からは尋ねません。")
            } else {
                format!("許可すると、このページで{what}が使われます。")
            },
            &["許可", "許可しない"],
            None,
            done,
        );
    }

    /// Sheet for a page's notification permission request; calls `done(granted)`.
    pub(crate) fn present_notification_permission(
        &self,
        origin: &WKSecurityOrigin,
        done: impl Fn(bool) + 'static,
    ) {
        let origin = forwarding_target(origin, objc2::sel!(host));
        // SAFETY: `forwarding_target` returned the real WKSecurityOrigin that responds to `host`.
        let host = unsafe { origin.host() }.to_string();
        self.alert_sheet_titled(
            &format!("「{host}」が通知の送信を求めています"),
            "許可すると、このサイトからの通知が macOS の通知として表示されます。選んだ内容はこのスペースに記録されます。",
            &["許可", "許可しない"],
            None,
            done,
        );
    }

    /// Shows an NSAlert sheet and calls `on_close(first button pressed)` when it closes.
    fn alert_sheet(
        &self,
        message: &str,
        buttons: &[&str],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        self.alert_sheet_titled(ALERT_TITLE, message, buttons, accessory, on_close);
    }

    /// Like `alert_sheet`, with a title.
    fn alert_sheet_titled(
        &self,
        title: &str,
        message: &str,
        buttons: &[&str],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&ns(title));
        alert.setInformativeText(&ns(message));
        for (index, title) in buttons.iter().enumerate() {
            let button = alert.addButtonWithTitle(&ns(title));
            // Esc for the second button (Cancel / Deny); AppKit only assigns it for English "Cancel".
            if index == 1 {
                button.setKeyEquivalent(&ns("\u{1b}"));
            }
        }
        if let Some(accessory) = accessory {
            alert.setAccessoryView(Some(accessory));
            alert.layout();
            alert.window().setInitialFirstResponder(Some(accessory));
        }

        self.present_alert_sheet(&alert, move |response| {
            on_close(response == NSAlertFirstButtonReturn);
        });
    }
}

/// If `object` forwards `probe` to another object (e.g. a WebKit WKObject proxy), returns that
/// target; otherwise returns `object` itself.
pub(crate) fn forwarding_target<T: objc2::Message>(
    object: &T,
    probe: objc2::runtime::Sel,
) -> Retained<T> {
    // SAFETY: T is an Objective-C object (Message), so the same pointer can be viewed as AnyObject.
    let any: &objc2::runtime::AnyObject = unsafe { &*std::ptr::from_ref::<T>(object).cast() };
    if any.class().responds_to(probe) {
        return object.retain();
    }
    // forwardingTargetForSelector: may not be listed on the proxy class either, so call it
    // through objc_msgSend without method checks.
    let send: unsafe extern "C-unwind" fn(
        *const objc2::runtime::AnyObject,
        objc2::runtime::Sel,
        objc2::runtime::Sel,
    ) -> *mut objc2::runtime::AnyObject =
        // SAFETY: objc_msgSend must be called with the actual argument and return types.
        unsafe { std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn()) };
    // SAFETY: forwardingTargetForSelector: takes a SEL and returns an object or nil.
    let target = unsafe { send(any, objc2::sel!(forwardingTargetForSelector:), probe) };
    // Ignore a target that doesn't respond to `probe`; its type wouldn't match.
    // SAFETY: A non-nil pointer is a valid object.
    let responds = unsafe { target.as_ref() }.is_some_and(|t| t.class().responds_to(probe));
    if !responds {
        return object.retain();
    }
    // SAFETY: The target is the real object behind the proxy and responds to `probe`, so it is the same kind.
    match unsafe { Retained::retain(target.cast::<T>()) } {
        Some(target) => target,
        None => object.retain(),
    }
}
