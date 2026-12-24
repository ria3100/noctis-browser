// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Shows page dialogs (alert / confirm / prompt / file chooser) as sheets.
//!
//! WebKit's completion handlers must be called exactly once: never calling hangs the page,
//! calling twice makes WebKit throw.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::Bool;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSModalResponseAbort,
    NSModalResponseOK, NSOpenPanel, NSSecureTextField, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DialogKind {
    Alert,
    Confirm,
    Prompt,
}

impl DialogKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Alert => "alert",
            Self::Confirm => "confirm",
            Self::Prompt => "prompt",
        }
    }
}

/// What an open page dialog shows, for agents.
#[derive(Clone, Debug)]
pub(crate) struct DialogInfo {
    /// Unique for the app's lifetime.
    pub(crate) id: u64,
    pub(crate) kind: DialogKind,
    pub(crate) message: String,
    pub(crate) default_text: Option<String>,
    /// The calling frame's host ("" for none).
    pub(crate) host: String,
}

/// What answering a dialog does with its sheet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SheetAction {
    /// Answered elsewhere: close the sheet.
    Close,
    /// Answered on the sheet, which is closing.
    Leave,
}

/// A page dialog until it is answered, by the user on its sheet or by an agent.
pub(crate) struct OpenDialog {
    info: DialogInfo,
    web_view: Weak<WKWebView>,
    dialog: RefCell<Option<PageDialog>>,
    /// The sheet showing the dialog, once presented.
    sheet: RefCell<Option<Retained<NSWindow>>>,
}

thread_local! {
    static OPEN_DIALOGS: RefCell<Vec<Rc<OpenDialog>>> = const { RefCell::new(Vec::new()) };
    static LAST_DIALOG_ID: Cell<u64> = const { Cell::new(0) };
}

impl OpenDialog {
    fn new(web_view: &WKWebView, host: String, message: String, dialog: PageDialog) -> Rc<Self> {
        let (kind, default_text) = match &dialog {
            PageDialog::Alert(_) => (DialogKind::Alert, None),
            PageDialog::Confirm(_) => (DialogKind::Confirm, None),
            PageDialog::Prompt { default_text, .. } => (
                DialogKind::Prompt,
                default_text.as_ref().map(ToString::to_string),
            ),
        };
        let id = LAST_DIALOG_ID.with(|last| {
            last.set(last.get() + 1);
            last.get()
        });
        let open = Rc::new(Self {
            info: DialogInfo {
                id,
                kind,
                message,
                default_text,
                host,
            },
            web_view: Weak::new(web_view),
            dialog: RefCell::new(Some(dialog)),
            sheet: RefCell::new(None),
        });
        OPEN_DIALOGS.with(|all| all.borrow_mut().push(open.clone()));
        open
    }

    fn is_answered(&self) -> bool {
        self.dialog.borrow().is_none()
    }

    /// Calls WebKit's completion handler, unless the dialog was answered already. `text` is the
    /// prompt's answer (its default text when `None`).
    fn answer(&self, accept: bool, text: Option<Retained<NSString>>, sheet_action: SheetAction) {
        let sheet = self.sheet.borrow_mut().take();
        let Some(dialog) = self.dialog.borrow_mut().take() else {
            return;
        };
        OPEN_DIALOGS.with(|all| {
            all.borrow_mut()
                .retain(|d| !std::ptr::eq(Rc::as_ptr(d), std::ptr::from_ref(self)));
        });
        match dialog {
            PageDialog::Alert(done) => done.call(()),
            PageDialog::Confirm(done) => done.call((Bool::new(accept),)),
            PageDialog::Prompt { default_text, done } => {
                let answer = accept.then(|| text.or(default_text).unwrap_or_else(|| ns("")));
                done.call((answer
                    .as_ref()
                    .map_or(std::ptr::null_mut(), |a| Retained::as_ptr(a).cast_mut()),));
            }
        }
        if sheet_action == SheetAction::Close
            && let Some(sheet) = sheet
            && let Some(parent) = sheet.sheetParent()
        {
            parent.endSheet_returnCode(&sheet, NSModalResponseAbort);
        }
    }

    /// Answers as if the user cancelled.
    fn cancel(&self) {
        self.answer(false, None, SheetAction::Close);
    }
}

/// The unanswered dialog of the page in `web_view`, if any.
pub(crate) fn open_dialog(web_view: &WKWebView) -> Option<DialogInfo> {
    OPEN_DIALOGS.with(|all| {
        all.borrow()
            .iter()
            .find(|d| {
                d.web_view
                    .load()
                    .is_some_and(|w| crate::ui::is_same_object(&*w, web_view))
            })
            .map(|d| d.info.clone())
    })
}

/// Answers the dialog `id` of `web_view` for an agent and closes its sheet; false if it is no
/// longer open. `text` is the prompt's answer; without it, the prompt's default text.
pub(crate) fn answer_dialog(
    web_view: &WKWebView,
    id: u64,
    accept: bool,
    text: Option<&str>,
) -> bool {
    let open = OPEN_DIALOGS.with(|all| {
        all.borrow()
            .iter()
            .find(|d| {
                d.info.id == id
                    && d.web_view
                        .load()
                        .is_some_and(|w| crate::ui::is_same_object(&*w, web_view))
            })
            .cloned()
    });
    let Some(open) = open else {
        return false;
    };
    open.answer(accept, text.map(ns), SheetAction::Close);
    true
}

/// A dialog of a tab that is not shown, held until the tab is shown.
pub(crate) struct HeldDialog(Rc<OpenDialog>);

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
    /// Agents can answer it either way.
    pub(crate) fn page_dialog(
        &self,
        web_view: &WKWebView,
        frame: &WKFrameInfo,
        message: &NSString,
        dialog: PageDialog,
    ) {
        let open = OpenDialog::new(web_view, frame_host(frame), message.to_string(), dialog);
        crate::agent::page_dialog_opened(web_view);
        if open.is_answered() {
            return;
        }
        let tab = if self.shows_web_view(web_view) {
            DialogTab::Shown
        } else if self.is_agent_operated(web_view) {
            DialogTab::AgentOperated
        } else {
            DialogTab::Hidden
        };
        if holds_dialog(tab) {
            self.ivars()
                .held_dialogs
                .borrow_mut()
                .push(HeldDialog(open));
        } else {
            self.present_page_dialog(&open);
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
    /// window. Dialogs an agent answered are dropped.
    pub(crate) fn present_held_dialogs(&self) {
        let mut ready = Vec::new();
        let mut gone = Vec::new();
        {
            let mut held = self.ivars().held_dialogs.borrow_mut();
            for dialog in std::mem::take(&mut *held) {
                if dialog.0.is_answered() {
                    continue;
                }
                match dialog.0.web_view.load() {
                    Some(w) if self.shows_web_view(&w) => ready.push(dialog),
                    Some(w) if self.tab_of(&w).is_some() => held.push(dialog),
                    _ => gone.push(dialog),
                }
            }
        }
        for held in gone {
            held.0.cancel();
        }
        for held in ready {
            self.present_page_dialog(&held.0);
        }
    }

    /// Cancels the held dialogs of `web_view` (closed or moving to another page), and of web
    /// views that are gone.
    pub(crate) fn cancel_held_dialogs(&self, web_view: &WKWebView) {
        let cancelled: Vec<HeldDialog> = {
            let mut held = self.ivars().held_dialogs.borrow_mut();
            let (cancelled, kept) = std::mem::take(&mut *held).into_iter().partition(|d| {
                d.0.web_view
                    .load()
                    .is_none_or(|w| crate::ui::is_same_object(&*w, web_view))
            });
            *held = kept;
            cancelled
        };
        for held in cancelled {
            held.0.cancel();
        }
    }

    fn present_page_dialog(&self, open: &Rc<OpenDialog>) {
        let info = &open.info;
        let field = (info.kind == DialogKind::Prompt).then(|| {
            let field = NSTextField::textFieldWithString(
                &ns(info.default_text.as_deref().unwrap_or_default()),
                self.mtm(),
            );
            field.setFrame(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(260.0, 24.0),
            ));
            field
        });
        let buttons = if info.kind == DialogKind::Alert {
            vec![tr!("privacy-ok")]
        } else {
            vec![tr!("privacy-ok"), tr!("privacy-cancel")]
        };
        let answered = open.clone();
        let field_for_handler = field.clone();
        let sheet = self.alert_sheet(
            &info.host,
            &info.message,
            &buttons,
            field.as_deref().map(|f| &***f),
            move |ok| {
                let text = field_for_handler.as_ref().map(|f| f.stringValue());
                answered.answer(ok, text, SheetAction::Leave);
            },
        );
        // Closed already when there is no window to show it on.
        if !open.is_answered() {
            *open.sheet.borrow_mut() = Some(sheet);
        }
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
    ) -> Retained<NSWindow> {
        self.alert_sheet_titled(
            &page_dialog_title(host),
            message,
            buttons,
            accessory.map(|view| (view, view)),
            Grant::No,
            on_close,
        )
    }

    /// Like `alert_sheet`, with a title; `accessory` is the accessory view and the view to focus.
    /// With `Grant::Yes`, the first button grants something and Return does not press it.
    /// Returns the sheet.
    fn alert_sheet_titled(
        &self,
        title: &str,
        message: &str,
        buttons: &[impl AsRef<str>],
        accessory: Option<(&NSView, &NSView)>,
        grant: Grant,
        on_close: impl Fn(bool) + 'static,
    ) -> Retained<NSWindow> {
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
        alert.window()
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
