// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Confirmation sheets: what a sheet says and which keys answer it, decided here for every kind
//! of sheet, and shown by the Swift UI or as an `NSAlert`.
//!
//! - An action that cannot be undone: Return and Esc cancel, focus starts on Cancel, and the
//!   confirm button has no key and is drawn as destructive.
//! - Granting something (a site permission, an extension, an agent): Return and Enter do nothing,
//!   Esc denies, focus starts on the denying button.
//! - Anything else: Return confirms, Esc cancels.
//! - A notice has one button, which Return and Esc both press.
//!
//! Every sheet is answered exactly once: without a window it is cancelled at once, and a sheet
//! whose view goes away is cancelled. A key pressed before the sheet appeared does not answer it.
//! When it closes, focus goes back to where it was in the window, as with any sheet.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSButton, NSWindow};
use objc2_foundation::NSString;

use crate::swift_ui::contract::{Sheet, SheetButton, SheetKeys};
use crate::window::WindowController;

/// Added to the answer's choice while the sheet's checkbox is on (see `Sheet`).
pub(crate) const CHECKED: u32 = 256;
const CANCEL: u32 = 0;
const CONFIRM: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Confirms an action that cannot be undone.
    Destructive,
    /// Grants a site, an extension or a program something.
    Granting,
    /// Confirms an action that can be undone or changes nothing yet.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used once the page dialogs are moved")
    )]
    Plain,
    /// Tells something; its only button is `confirm`.
    Notice,
}

/// What a confirmation says: the title states what will happen, `lines` list what it applies to
/// (each already passed through `untrusted_line` where it comes from a page or program).
#[derive(Clone, Debug)]
pub(crate) struct Confirmation {
    pub(crate) kind: Kind,
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) lines: Vec<String>,
    /// A verb for what happens ("Delete", "Allow").
    pub(crate) confirm: String,
    /// "Cancel", or the denying button of a granting sheet ("Don't Allow").
    pub(crate) cancel: String,
    pub(crate) checkbox: Option<String>,
}

/// How a confirmation was answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct Reply {
    pub(crate) confirmed: bool,
    pub(crate) checked: bool,
}

impl Reply {
    const CANCELLED: Self = Self {
        confirmed: false,
        checked: false,
    };

    fn from_choice(choice: Option<u32>) -> Self {
        choice.map_or(Self::CANCELLED, |choice| Self {
            confirmed: choice & !CHECKED == CONFIRM,
            checked: choice & CHECKED != 0,
        })
    }
}

impl Confirmation {
    pub(crate) fn new(kind: Kind, title: String, confirm: String, cancel: String) -> Self {
        Self {
            kind,
            title,
            message: String::new(),
            lines: Vec::new(),
            confirm,
            cancel,
            checkbox: None,
        }
    }

    pub(crate) fn notice(title: String, ok: String) -> Self {
        Self::new(Kind::Notice, title, ok, String::new())
    }

    pub(crate) fn message(mut self, message: String) -> Self {
        self.message = message;
        self
    }

    #[expect(dead_code, reason = "used once the extension sheets are moved")]
    pub(crate) fn lines(mut self, lines: Vec<String>) -> Self {
        self.lines = lines;
        self
    }

    #[expect(dead_code, reason = "used once the page dialogs are moved")]
    pub(crate) fn checkbox(mut self, checkbox: String) -> Self {
        self.checkbox = Some(checkbox);
        self
    }

    /// Which button each key presses (buttons: 0 cancels, 1 confirms; a notice's only button
    /// is 0).
    pub(crate) fn keys(&self) -> SheetKeys {
        match self.kind {
            Kind::Notice => SheetKeys {
                on_return: Some(0),
                on_escape: 0,
                focus: 0,
            },
            Kind::Destructive => SheetKeys {
                on_return: Some(CANCEL),
                on_escape: CANCEL,
                focus: CANCEL,
            },
            Kind::Granting => SheetKeys {
                on_return: None,
                on_escape: CANCEL,
                focus: CANCEL,
            },
            Kind::Plain => SheetKeys {
                on_return: Some(CONFIRM),
                on_escape: CANCEL,
                focus: CONFIRM,
            },
        }
    }

    fn sheet(&self, request: u64) -> Sheet {
        Sheet {
            request,
            title: self.title.clone(),
            message: self.message.clone(),
            lines: self.lines.clone(),
            buttons: if self.kind == Kind::Notice {
                vec![SheetButton {
                    title: self.confirm.clone(),
                    destructive: false,
                }]
            } else {
                vec![
                    SheetButton {
                        title: self.cancel.clone(),
                        destructive: false,
                    },
                    SheetButton {
                        title: self.confirm.clone(),
                        destructive: self.kind == Kind::Destructive,
                    },
                ]
            },
            keys: self.keys(),
            checkbox: self.checkbox.clone(),
        }
    }
}

impl WindowController {
    /// Shows `confirmation` as a sheet on this window; `on_reply` runs once with the answer. The
    /// sheet is kept in `sheets` while shown.
    pub(crate) fn confirm(
        &self,
        confirmation: &Confirmation,
        on_reply: impl FnOnce(Reply) + 'static,
    ) {
        let this = objc2::rc::Weak::from(self);
        let shown: Rc<RefCell<Option<Retained<NSWindow>>>> = Rc::default();
        let forget = shown.clone();
        let sheet = present(self.window(), confirmation, move |reply| {
            if let (Some(this), Some(sheet)) = (this.load(), forget.borrow_mut().take()) {
                this.ivars()
                    .sheets
                    .borrow_mut()
                    .retain(|s| !std::ptr::eq(&raw const **s, &raw const *sheet));
            }
            on_reply(reply);
        });
        if let Some(sheet) = sheet {
            self.ivars().sheets.borrow_mut().push(sheet.clone());
            shown.replace(Some(sheet));
        }
    }
}

impl WindowController {
    /// Tells the user something in a sheet with one button.
    pub(crate) fn notify(&self, title: &str, message: &str) {
        let notice =
            Confirmation::notice(title.to_owned(), tr!("window-ok")).message(message.to_owned());
        self.confirm(&notice, |_| {});
    }
}

/// Shows `confirmation` as a sheet on `parent`; `on_reply` runs once with the answer, at once
/// (cancelled) without a parent. Returns the sheet's window.
pub(crate) fn present(
    parent: Option<&NSWindow>,
    confirmation: &Confirmation,
    on_reply: impl FnOnce(Reply) + 'static,
) -> Option<Retained<NSWindow>> {
    let Some(parent) = parent else {
        on_reply(Reply::CANCELLED);
        return None;
    };
    if crate::swift_ui::enabled() {
        present_in_swift(parent, confirmation, on_reply)
    } else {
        Some(present_alert(parent, confirmation, on_reply))
    }
}

fn present_in_swift(
    parent: &NSWindow,
    confirmation: &Confirmation,
    on_reply: impl FnOnce(Reply) + 'static,
) -> Option<Retained<NSWindow>> {
    let shown: Rc<RefCell<Option<Retained<NSWindow>>>> = Rc::default();
    let view = crate::swift_ui::register_view(crate::swift_ui::CommandOwner::nowhere(), |_| {});
    let request = {
        let shown = shown.clone();
        crate::swift_ui::ask(view, move |choice| {
            if let Some(sheet) = shown.borrow_mut().take()
                && let Some(parent) = sheet.sheetParent()
            {
                parent.endSheet(&sheet);
            }
            crate::swift_ui::close_view(view);
            on_reply(Reply::from_choice(choice));
        })
    };
    let Some(sheet) = crate::swift_ui::make_sheet_window(view, &confirmation.sheet(request)) else {
        crate::swift_ui::cancel(request);
        return None;
    };
    shown.replace(Some(sheet.clone()));
    parent.beginSheet_completionHandler(&sheet, None);
    Some(sheet)
}

fn present_alert(
    parent: &NSWindow,
    confirmation: &Confirmation,
    on_reply: impl FnOnce(Reply) + 'static,
) -> Retained<NSWindow> {
    let alert = NSAlert::new(parent.mtm());
    alert.setMessageText(&NSString::from_str(&confirmation.title));
    let mut text = confirmation.message.clone();
    for line in &confirmation.lines {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
    }
    alert.setInformativeText(&NSString::from_str(&text));
    if confirmation.kind == Kind::Destructive {
        alert.setAlertStyle(NSAlertStyle::Warning);
    }
    let confirm = alert.addButtonWithTitle(&NSString::from_str(&confirmation.confirm));
    let cancel = if confirmation.kind == Kind::Notice {
        confirm.clone()
    } else {
        crate::ui::add_cancel_button(&alert, &confirmation.cancel)
    };
    if let Some(checkbox) = &confirmation.checkbox {
        alert.setShowsSuppressionButton(true);
        if let Some(button) = alert.suppressionButton() {
            button.setTitle(&NSString::from_str(checkbox));
        }
    }
    let kind = confirmation.kind;
    let monitor = alert_keys(&alert, kind, &confirm, &cancel);
    let on_reply = Cell::new(Some(on_reply));
    let suppression = alert.suppressionButton();
    let handler = block2::RcBlock::new(move |response: objc2_app_kit::NSModalResponse| {
        let _ = &monitor;
        let reply = Reply {
            confirmed: response == NSAlertFirstButtonReturn && kind != Kind::Notice,
            checked: suppression
                .as_ref()
                .is_some_and(|b| b.state() == objc2_app_kit::NSControlStateValueOn),
        };
        if let Some(on_reply) = on_reply.take() {
            on_reply(reply);
        }
    });
    alert.beginSheetModalForWindow_completionHandler(parent, Some(&handler));
    alert.window()
}

/// Sets the keys of an alert whose first button confirms and second cancels; keep the returned
/// monitor until the alert is answered.
fn alert_keys(
    alert: &NSAlert,
    kind: Kind,
    confirm: &NSButton,
    cancel: &NSButton,
) -> Option<crate::ui::EscapeMonitor> {
    match kind {
        Kind::Destructive => Some(crate::ui::cancel_by_default(alert, confirm, cancel)),
        Kind::Granting => Some(crate::ui::no_default_button(alert, confirm, cancel, cancel)),
        Kind::Plain => None,
        Kind::Notice => Some(crate::ui::close_on_escape(alert, confirm)),
    }
}

#[cfg(test)]
mod tests {
    use super::{CANCEL, CHECKED, CONFIRM, Confirmation, Kind, Reply};

    fn confirmation(kind: Kind) -> Confirmation {
        Confirmation {
            kind,
            title: "t".into(),
            message: String::new(),
            lines: Vec::new(),
            confirm: "c".into(),
            cancel: "x".into(),
            checkbox: None,
        }
    }

    #[test]
    fn irreversible_actions_are_cancelled_by_return_and_escape() {
        let keys = confirmation(Kind::Destructive).keys();
        assert_eq!(keys.on_return, Some(CANCEL));
        assert_eq!(keys.on_escape, CANCEL);
        assert_eq!(keys.focus, CANCEL);
        let sheet = confirmation(Kind::Destructive).sheet(1);
        assert!(sheet.buttons[CONFIRM as usize].destructive);
        assert!(!sheet.buttons[CANCEL as usize].destructive);
    }

    #[test]
    fn granting_sheets_ignore_return_and_start_on_deny() {
        let keys = confirmation(Kind::Granting).keys();
        assert_eq!(keys.on_return, None);
        assert_eq!(keys.on_escape, CANCEL);
        assert_eq!(keys.focus, CANCEL);
        let sheet = confirmation(Kind::Granting).sheet(1);
        assert!(sheet.buttons.iter().all(|b| !b.destructive));
    }

    #[test]
    fn notices_close_with_return_and_escape() {
        let c = Confirmation::notice("t".into(), "OK".into());
        let keys = c.keys();
        assert_eq!(
            (keys.on_return, keys.on_escape, keys.focus),
            (Some(0), 0, 0)
        );
        let sheet = c.sheet(1);
        assert_eq!(sheet.buttons.len(), 1);
        assert_eq!(sheet.buttons[0].title, "OK");
    }

    #[test]
    fn plain_confirmations_confirm_with_return() {
        let keys = confirmation(Kind::Plain).keys();
        assert_eq!(keys.on_return, Some(CONFIRM));
        assert_eq!(keys.on_escape, CANCEL);
    }

    #[test]
    fn answers_carry_the_button_and_the_checkbox() {
        assert_eq!(Reply::from_choice(None), Reply::default());
        assert!(Reply::from_choice(Some(CONFIRM)).confirmed);
        assert!(!Reply::from_choice(Some(CANCEL)).confirmed);
        let checked = Reply::from_choice(Some(CANCEL + CHECKED));
        assert!(!checked.confirmed && checked.checked);
        let both = Reply::from_choice(Some(CONFIRM + CHECKED));
        assert!(both.confirmed && both.checked);
        assert!(
            !Reply::from_choice(Some(7)).confirmed,
            "an unknown button confirmed"
        );
    }

    #[test]
    fn the_sheet_sends_what_the_confirmation_says() {
        let mut c = confirmation(Kind::Granting);
        c.lines = vec!["example.com".into()];
        c.checkbox = Some("k".into());
        let sheet = c.sheet(9);
        assert_eq!(sheet.request, 9);
        assert_eq!(sheet.lines, vec!["example.com".to_owned()]);
        assert_eq!(sheet.buttons[CANCEL as usize].title, "x");
        assert_eq!(sheet.buttons[CONFIRM as usize].title, "c");
        assert_eq!(sheet.checkbox.as_deref(), Some("k"));
    }
}
