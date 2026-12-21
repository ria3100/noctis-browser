// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shows page dialogs (alert / confirm / prompt / file chooser) as sheets.
//!
//! WebKit's completion handlers must be called exactly once: never calling hangs the page,
//! calling twice makes WebKit throw.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSSecureTextField, NSStackView, NSTextContent, NSTextContentTypePassword,
    NSTextContentTypeUsername, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{
    NSArray, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLAuthenticationMethodDefault, NSURLAuthenticationMethodHTTPBasic,
    NSURLAuthenticationMethodHTTPDigest, NSURLAuthenticationMethodNTLM, NSURLCredential,
    NSURLCredentialPersistence, NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{WKOpenPanelParameters, WKSecurityOrigin};

use crate::window::WindowController;

const LOGIN_FIELD_WIDTH: f64 = 260.0;
const LOGIN_FIELD_SPACING: f64 = 8.0;
const LOGIN_FIELDS_HEIGHT: f64 = 56.0;

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

impl WindowController {
    pub(crate) fn present_alert(&self, message: &NSString, done: RcBlock<dyn Fn()>) {
        self.alert_sheet(
            &message.to_string(),
            &[tr!("privacy-ok")],
            None,
            move |_| done.call(()),
        );
    }

    pub(crate) fn present_confirm(&self, message: &NSString, done: RcBlock<dyn Fn(Bool)>) {
        let buttons = [tr!("privacy-ok"), tr!("privacy-cancel")];
        self.alert_sheet(&message.to_string(), &buttons, None, move |ok| {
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
            &[tr!("privacy-ok"), tr!("privacy-cancel")],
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

        let proposed = challenge
            .proposedCredential()
            .and_then(|c| c.user())
            .map_or_else(String::new, |u| u.to_string());
        let (fields, user, password) = login_fields(self.mtm(), &proposed);

        let host = space.host().to_string();
        let mut message = match space.realm().map(|r| r.to_string()) {
            Some(realm) if !realm.is_empty() => {
                tr!("privacy-login-required-realm", realm = realm)
            }
            _ => tr!("privacy-login-required"),
        };
        if challenge.previousFailureCount() > 0 {
            message.push('\n');
            message.push_str(&tr!("privacy-login-failed"));
        }
        if !space.receivesCredentialSecurely() {
            message.push('\n');
            message.push_str(&tr!("privacy-login-not-encrypted"));
        }
        let user_for_handler = user.clone();
        let password_for_handler = password.clone();
        self.alert_sheet_titled(
            &tr!("privacy-login-title", host = host),
            &message,
            &[tr!("privacy-login"), tr!("privacy-cancel")],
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
        let title = if host.is_empty() {
            tr!("privacy-permission-request-page", what = what)
        } else {
            tr!("privacy-permission-request", host = host, what = what)
        };
        self.alert_sheet_titled(
            &title,
            &if remembered {
                tr!("privacy-permission-request-remembered", what = what)
            } else {
                tr!("privacy-permission-request-message", what = what)
            },
            &[tr!("privacy-allow"), tr!("privacy-deny")],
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
            &tr!("privacy-notification-request", host = host),
            &tr!("privacy-notification-request-message"),
            &[tr!("privacy-allow"), tr!("privacy-deny")],
            None,
            done,
        );
    }

    /// Shows an NSAlert sheet and calls `on_close(first button pressed)` when it closes.
    fn alert_sheet(
        &self,
        message: &str,
        buttons: &[impl AsRef<str>],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        self.alert_sheet_titled(
            &tr!("privacy-page-alert-title"),
            message,
            buttons,
            accessory,
            on_close,
        );
    }

    /// Like `alert_sheet`, with a title.
    pub(crate) fn alert_sheet_titled(
        &self,
        title: &str,
        message: &str,
        buttons: &[impl AsRef<str>],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&ns(title));
        alert.setInformativeText(&ns(message));
        for (index, title) in buttons.iter().enumerate() {
            let button = alert.addButtonWithTitle(&ns(title.as_ref()));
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

/// A user name and a password field, stacked, marked so that macOS offers AutoFill for them
/// (the fields' context menu has AutoFill › Passwords…).
pub(crate) fn login_fields(
    mtm: MainThreadMarker,
    user_name: &str,
) -> (
    Retained<NSStackView>,
    Retained<NSTextField>,
    Retained<NSSecureTextField>,
) {
    let user = NSTextField::textFieldWithString(&ns(user_name), mtm);
    user.setPlaceholderString(Some(&ns(&tr!("privacy-login-user-name"))));
    let password: Retained<NSSecureTextField> = NSSecureTextField::new(mtm);
    password.setPlaceholderString(Some(&ns(&tr!("privacy-login-password"))));
    // SAFETY: Only reads constants defined by AppKit.
    let (user_type, password_type) =
        unsafe { (NSTextContentTypeUsername, NSTextContentTypePassword) };
    user.setContentType(Some(user_type));
    password.setContentType(Some(password_type));
    for field in [&*user, &**password] {
        field
            .widthAnchor()
            .constraintEqualToConstant(LOGIN_FIELD_WIDTH)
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
    fields.setSpacing(LOGIN_FIELD_SPACING);
    fields.setFrame(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(LOGIN_FIELD_WIDTH, LOGIN_FIELDS_HEIGHT),
    ));
    (fields, user, password)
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
