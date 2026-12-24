// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shows page dialogs (alert / confirm / prompt / file chooser) as sheets.
//!
//! WebKit's completion handlers must be called exactly once: never calling hangs the page,
//! calling twice makes WebKit throw.

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::Bool;
use objc2::{DefinedClass, MainThreadOnly};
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
use objc2_web_kit::{WKFrameInfo, WKOpenPanelParameters, WKSecurityOrigin, WKWebView};

use crate::ui::tokens::spacing;
use crate::window::WindowController;

/// Whether a sheet's first button grants something (see `alert_sheet_titled`).
#[derive(Clone, Copy)]
enum Grant {
    Yes,
    No,
}

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

/// A page's alert, confirm or prompt, with WebKit's completion handler.
pub(crate) enum PageDialog {
    Alert(RcBlock<dyn Fn()>),
    Confirm(RcBlock<dyn Fn(Bool)>),
    Prompt {
        default_text: Option<Retained<NSString>>,
        done: RcBlock<dyn Fn(*mut NSString)>,
    },
}

impl PageDialog {
    /// Answers as if the user cancelled.
    fn cancel(self) {
        match self {
            Self::Alert(done) => done.call(()),
            Self::Confirm(done) => done.call((Bool::NO,)),
            Self::Prompt { done, .. } => done.call((std::ptr::null_mut(),)),
        }
    }
}

/// A dialog of a tab that is not shown, held until the tab is shown.
pub(crate) struct HeldDialog {
    web_view: Weak<WKWebView>,
    host: String,
    message: Retained<NSString>,
    dialog: PageDialog,
}

/// The tab a page dialog comes from.
#[derive(Clone, Copy)]
enum DialogTab {
    Shown,
    AgentOperated,
    Hidden,
}

/// Whether a page dialog waits: shown at once for shown tabs and agent-operated tabs, otherwise
/// once its tab is shown, so that it never appears over another site's page.
fn holds_dialog(tab: DialogTab) -> bool {
    matches!(tab, DialogTab::Hidden)
}

/// The title of a page dialog: the calling frame's host, if it has one.
fn page_dialog_title(host: &str) -> String {
    if host.is_empty() {
        tr!("privacy-page-alert-title")
    } else {
        tr!("privacy-page-alert-title-host", host = host)
    }
}

/// The host of `frame`'s security origin ("" for none).
fn frame_host(frame: &WKFrameInfo) -> String {
    let frame = forwarding_target(frame, objc2::sel!(securityOrigin));
    // SAFETY: `forwarding_target` returned the real WKFrameInfo that responds to securityOrigin.
    let origin = unsafe { frame.securityOrigin() };
    let origin = forwarding_target(&*origin, objc2::sel!(host));
    // SAFETY: `forwarding_target` returned the real WKSecurityOrigin that responds to `host`.
    unsafe { origin.host() }.to_string()
}

impl WindowController {
    /// Shows a page dialog from `frame` of `web_view`, or holds it until the tab is shown.
    pub(crate) fn page_dialog(
        &self,
        web_view: &WKWebView,
        frame: &WKFrameInfo,
        message: &NSString,
        dialog: PageDialog,
    ) {
        let host = frame_host(frame);
        let tab = if self.shows_web_view(web_view) {
            DialogTab::Shown
        } else if self.is_agent_operated(web_view) {
            DialogTab::AgentOperated
        } else {
            DialogTab::Hidden
        };
        if holds_dialog(tab) {
            self.ivars().held_dialogs.borrow_mut().push(HeldDialog {
                web_view: Weak::new(web_view),
                host,
                message: ns(&message.to_string()),
                dialog,
            });
        } else {
            self.present_page_dialog(&host, message, dialog);
        }
    }

    /// Whether `web_view` is on screen: the active tab, or the other side of Split View.
    fn shows_web_view(&self, web_view: &WKWebView) -> bool {
        let Some(tab) = self.tab_of(web_view) else {
            return false;
        };
        self.active_tab() == Some(tab) || self.split_partner() == Some(tab)
    }

    /// Shows the held dialogs whose tabs are now shown, and cancels those whose tabs left this
    /// window.
    pub(crate) fn present_held_dialogs(&self) {
        let mut ready = Vec::new();
        let mut gone = Vec::new();
        {
            let mut held = self.ivars().held_dialogs.borrow_mut();
            for dialog in std::mem::take(&mut *held) {
                match dialog.web_view.load() {
                    Some(w) if self.shows_web_view(&w) => ready.push(dialog),
                    Some(w) if self.tab_of(&w).is_some() => held.push(dialog),
                    _ => gone.push(dialog),
                }
            }
        }
        for held in gone {
            held.dialog.cancel();
        }
        for held in ready {
            self.present_page_dialog(&held.host, &held.message, held.dialog);
        }
    }

    /// Cancels the held dialogs of `web_view` (closed or moving to another page), and of web
    /// views that are gone.
    pub(crate) fn cancel_held_dialogs(&self, web_view: &WKWebView) {
        let cancelled: Vec<HeldDialog> = {
            let mut held = self.ivars().held_dialogs.borrow_mut();
            let (cancelled, kept) = std::mem::take(&mut *held).into_iter().partition(|d| {
                d.web_view
                    .load()
                    .is_none_or(|w| crate::ui::is_same_object(&*w, web_view))
            });
            *held = kept;
            cancelled
        };
        for held in cancelled {
            held.dialog.cancel();
        }
    }

    fn present_page_dialog(&self, host: &str, message: &NSString, dialog: PageDialog) {
        match dialog {
            PageDialog::Alert(done) => self.present_alert(host, message, done),
            PageDialog::Confirm(done) => self.present_confirm(host, message, done),
            PageDialog::Prompt { default_text, done } => {
                self.present_text_input(host, message, default_text.as_deref(), done);
            }
        }
    }

    fn present_alert(&self, host: &str, message: &NSString, done: RcBlock<dyn Fn()>) {
        self.alert_sheet(
            host,
            &message.to_string(),
            &[tr!("privacy-ok")],
            None,
            move |_| done.call(()),
        );
    }

    fn present_confirm(&self, host: &str, message: &NSString, done: RcBlock<dyn Fn(Bool)>) {
        let buttons = [tr!("privacy-ok"), tr!("privacy-cancel")];
        self.alert_sheet(host, &message.to_string(), &buttons, None, move |ok| {
            done.call((Bool::new(ok),));
        });
    }

    fn present_text_input(
        &self,
        host: &str,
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
            host,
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

        let mtm = self.mtm();
        let user = NSTextField::textFieldWithString(
            &challenge
                .proposedCredential()
                .and_then(|c| c.user())
                .unwrap_or_else(|| ns("")),
            mtm,
        );
        user.setPlaceholderString(Some(&ns(&tr!("privacy-login-user-name"))));
        let password: Retained<NSSecureTextField> = NSSecureTextField::new(mtm);
        password.setPlaceholderString(Some(&ns(&tr!("privacy-login-password"))));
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
        fields.setSpacing(spacing::STANDARD);
        fields.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(260.0, 56.0),
        ));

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
        // The password field when a user name is filled in.
        let focus: &NSView = if user.stringValue().length() == 0 {
            &user
        } else {
            &password
        };
        let user_for_handler = user.clone();
        let password_for_handler = password.clone();
        self.alert_sheet_titled(
            &tr!("privacy-login-title", host = host),
            &message,
            &[tr!("privacy-login"), tr!("privacy-cancel")],
            Some((&fields, focus)),
            Grant::No,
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
            Grant::Yes,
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
            Grant::Yes,
            done,
        );
    }

    /// Shows a page dialog's NSAlert sheet, titled with the calling frame's `host`, and calls
    /// `on_close(first button pressed)` when it closes.
    fn alert_sheet(
        &self,
        host: &str,
        message: &str,
        buttons: &[impl AsRef<str>],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        self.alert_sheet_titled(
            &page_dialog_title(host),
            message,
            buttons,
            accessory.map(|view| (view, view)),
            Grant::No,
            on_close,
        );
    }

    /// Like `alert_sheet`, with a title; `accessory` is the accessory view and the view to focus.
    /// With `Grant::Yes`, the first button grants something and Return does not press it.
    fn alert_sheet_titled(
        &self,
        title: &str,
        message: &str,
        buttons: &[impl AsRef<str>],
        accessory: Option<(&NSView, &NSView)>,
        grant: Grant,
        on_close: impl Fn(bool) + 'static,
    ) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&ns(title));
        alert.setInformativeText(&ns(message));
        let mut added = Vec::new();
        for (index, title) in buttons.iter().enumerate() {
            let button = alert.addButtonWithTitle(&ns(title.as_ref()));
            // Esc for the second button (Cancel / Deny); AppKit only assigns it for English "Cancel".
            if index == 1 {
                button.setKeyEquivalent(&ns("\u{1b}"));
            }
            added.push(button);
        }
        if let Some((accessory, focus)) = accessory {
            alert.setAccessoryView(Some(accessory));
            alert.layout();
            alert.window().setInitialFirstResponder(Some(focus));
        }
        let keys = match (grant, added.as_slice()) {
            (Grant::Yes, [allow, deny, ..]) => {
                Some(crate::ui::no_default_button(&alert, allow, deny, deny))
            }
            _ => None,
        };

        self.present_alert_sheet(&alert, move |response| {
            let _ = &keys;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogs_of_hidden_tabs_wait() {
        assert!(!holds_dialog(DialogTab::Shown));
        assert!(holds_dialog(DialogTab::Hidden));
        assert!(!holds_dialog(DialogTab::AgentOperated), "as before");
    }

    #[test]
    fn dialog_titles_name_the_host() {
        assert!(page_dialog_title("example.com").contains("example.com"));
        assert_eq!(page_dialog_title(""), tr!("privacy-page-alert-title"));
    }
}
