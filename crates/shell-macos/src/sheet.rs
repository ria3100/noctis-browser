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
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication, NSButton, NSWindow,
};
use objc2_foundation::NSString;

use crate::swift_ui::Answered;
use crate::swift_ui::contract::{
    Action, Sheet, SheetButton, SheetCondition, SheetHelp, SheetItem, SheetKeys, SheetRadio,
    SheetRadioGroup, SheetState, SheetValue,
};
use crate::window::WindowController;

/// Added to the answer's choice while the sheet's checkbox is on (see `Sheet`).
pub(crate) const CHECKED: u32 = 256;
const CANCEL: u32 = 0;
/// Room kept between a sheet and the edges of its window or screen.
const SHEET_MARGIN: f64 = 80.0;
/// The room a sheet gets when there is no screen to measure.
const MIN_ROOM: f64 = 400.0;
/// The width of code shown in an alert.
const CODE_WIDTH: f64 = 420.0;
/// The icon beside a sheet's title, in pixels (two per point).
const ICON_PIXELS: f64 = 128.0;
/// A third button, between cancelling and confirming (keeping an extension's current version).
const ALTERNATE: u32 = 2;
/// The size of the alert's text field without the Swift UI.
const FIELD_WIDTH: f64 = 260.0;
const CONFIRM: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Confirms an action that cannot be undone.
    Destructive,
    /// Grants a site, an extension or a program something.
    Granting,
    /// Confirms an action that can be undone or changes nothing yet.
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
    pub(crate) code: bool,
    /// A verb for what happens ("Delete", "Allow").
    pub(crate) confirm: String,
    /// "Cancel", or the denying button of a granting sheet ("Don't Allow").
    pub(crate) cancel: String,
    /// A third button that neither confirms nor cancels.
    pub(crate) alternate: Option<String>,
    pub(crate) checkbox: Option<String>,
    /// The form, in order.
    pub(crate) items: Vec<Item>,
    /// Labels titled items in a column beside their controls.
    pub(crate) columns: bool,
    /// The field (counting fields only) focus starts in.
    pub(crate) focus_field: usize,
    /// "?" buttons beside fields, as (item, label, text). The `NSAlert` form shows none.
    pub(crate) helps: Vec<(usize, String, String)>,
    /// Checks the form as it is filled in; only the Swift sheet calls it.
    pub(crate) live: Option<Live>,
    /// Shown beside the title (an extension's icon).
    pub(crate) icon: Option<Retained<objc2_app_kit::NSImage>>,
}

/// A control of a sheet's form.
#[derive(Clone, Debug)]
pub(crate) enum Item {
    Field(Field),
    /// A pop-up menu; VoiceOver reads `label`, which is shown beside it when `titled`.
    Choice {
        label: String,
        options: Vec<String>,
        selected: usize,
        titled: bool,
        /// On the row of the item before.
        inline: bool,
        /// Disabled unless the choice at this item has one of these options.
        enabled_for: Option<(usize, Vec<usize>)>,
    },
    Toggle {
        title: String,
        on: bool,
    },
    /// A heading for the items after it.
    Heading(String),
    Radios(Radios),
    /// Text in a field's place, labeled like one.
    Text {
        label: String,
        text: String,
    },
}

impl Item {
    /// The value the Swift sheet starts the item with.
    fn value(&self) -> String {
        match self {
            Self::Field(field) => field.text.clone(),
            Self::Choice { selected, .. } => selected.to_string(),
            Self::Toggle { on, .. } => if *on { "1" } else { "0" }.to_owned(),
            Self::Radios(radios) => radios
                .groups
                .first()
                .map_or_default(|group| group.selected.to_string()),
            Self::Heading(_) | Self::Text { .. } => String::new(),
        }
    }
}

/// Radio buttons whose titles may follow a choice.
#[derive(Clone, Debug)]
pub(crate) struct Radios {
    /// What VoiceOver reads for the group.
    pub(crate) label: String,
    /// One group for each option of the choice at item `follows`.
    pub(crate) groups: Vec<RadioGroup>,
    pub(crate) follows: Option<usize>,
    pub(crate) note: String,
}

#[derive(Clone, Debug)]
pub(crate) struct RadioGroup {
    /// Each button's title and whether it can be chosen.
    pub(crate) options: Vec<(String, bool)>,
    pub(crate) selected: usize,
}

/// A text field of a sheet.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent traits of a field"
)]
pub(crate) struct Field {
    /// What VoiceOver reads.
    pub(crate) label: String,
    pub(crate) text: String,
    pub(crate) placeholder: String,
    /// Hides the text (passwords).
    pub(crate) secure: bool,
    /// Shows `label` above the field.
    pub(crate) titled: bool,
    /// Lets the system offer a saved user name and password.
    pub(crate) autofill: Autofill,
    /// Takes new lines.
    pub(crate) multiline: bool,
    /// Confirming needs it not blank.
    pub(crate) required: bool,
}

/// What the system may fill in a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Autofill {
    #[default]
    Nothing,
    UserName,
    Password,
}

/// How a checked form looks after its values changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FormState {
    /// Values to fill in, as (item, value).
    pub(crate) set: Vec<(usize, String)>,
    /// Problems shown under fields, as (item, text).
    pub(crate) errors: Vec<(usize, String)>,
    pub(crate) hidden: Vec<usize>,
    pub(crate) can_confirm: bool,
    pub(crate) focus: Option<usize>,
}

/// What [`Confirmation::live`] calls with the form's values and the item the user changed
/// (`None` before the first change).
type Check = dyn Fn(&[String], Option<usize>) -> FormState;

#[derive(Clone)]
pub(crate) struct Live {
    values: Vec<String>,
    check: Rc<Check>,
}

impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Live")
            .field("values", &self.values)
            .finish_non_exhaustive()
    }
}

fn index(item: usize) -> u32 {
    u32::try_from(item).unwrap_or_default()
}

fn sheet_state(state: FormState) -> SheetState {
    let values = |values: Vec<(usize, String)>| {
        values
            .into_iter()
            .map(|(item, value)| SheetValue {
                item: index(item),
                value,
            })
            .collect()
    };
    SheetState {
        set: values(state.set),
        errors: values(state.errors),
        hidden: state.hidden.into_iter().map(index).collect(),
        can_confirm: state.can_confirm,
        focus: state.focus.map(index),
    }
}

/// Answers a Swift sheet's changes with the form's new state.
fn check_changes(window: &RefCell<Option<Retained<NSWindow>>>, live: &Live, action: Action) {
    let Action::SheetChanged { values, edited, .. } = action else {
        return;
    };
    let state = sheet_state((live.check)(&values, usize::try_from(edited).ok()));
    let host = window
        .borrow()
        .as_ref()
        .and_then(|window| window.contentView())
        .and_then(|content| content.subviews().firstObject());
    if let Some(host) = host {
        crate::swift_ui::update_host(host, &state);
    }
}

/// How a confirmation was answered.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct Reply {
    pub(crate) confirmed: bool,
    /// The third button was pressed.
    pub(crate) alternate: bool,
    pub(crate) checked: bool,
    /// When the sheet was confirmed (empty otherwise): the text of each field, the chosen index
    /// of each choice and the state of each checkbox of the form, in order.
    pub(crate) texts: Vec<String>,
    pub(crate) choices: Vec<usize>,
    pub(crate) toggles: Vec<bool>,
    /// Every item's value in order, from the Swift sheet only.
    pub(crate) values: Vec<String>,
}

impl Reply {
    /// The text of the first field, when confirmed.
    pub(crate) fn text(&self) -> Option<&str> {
        self.texts.first().map(String::as_str)
    }
}

impl Reply {
    const CANCELLED: Self = Self {
        confirmed: false,
        alternate: false,
        checked: false,
        texts: Vec::new(),
        choices: Vec::new(),
        toggles: Vec::new(),
        values: Vec::new(),
    };

    /// Reads `answer` to a sheet whose form is `items`.
    fn from_answer(answer: Option<Answered>, items: &[Item]) -> Self {
        answer.map_or(Self::CANCELLED, |answer| {
            let confirmed = answer.choice & !CHECKED == CONFIRM;
            let mut reply = Self {
                confirmed,
                alternate: answer.choice & !CHECKED == ALTERNATE,
                checked: answer.choice & CHECKED != 0,
                ..Self::CANCELLED
            };
            if confirmed {
                reply.values.clone_from(&answer.values);
                reply.read_values(items, answer.values);
            }
            reply
        })
    }

    /// Sorts each item's value into the texts, choices and checkboxes.
    fn read_values(&mut self, items: &[Item], values: Vec<String>) {
        for (item, value) in items.iter().zip(values) {
            match item {
                Item::Field(_) => self.texts.push(value),
                Item::Choice { options, .. } => self.choices.push(
                    value
                        .parse::<usize>()
                        .ok()
                        .filter(|i| *i < options.len())
                        .unwrap_or_default(),
                ),
                Item::Toggle { .. } => self.toggles.push(value == "1"),
                // An unreadable answer chooses nothing.
                Item::Radios(_) => self.choices.push(value.parse().unwrap_or(usize::MAX)),
                Item::Heading(_) | Item::Text { .. } => {}
            }
        }
    }
}

fn sheet_radios(group: &RadioGroup) -> SheetRadioGroup {
    SheetRadioGroup {
        options: group
            .options
            .iter()
            .map(|(title, enabled)| SheetRadio {
                title: title.clone(),
                enabled: *enabled,
            })
            .collect(),
        selected: u32::try_from(group.selected).unwrap_or_default(),
    }
}

fn sheet_item(item: &Item) -> SheetItem {
    match item {
        Item::Field(f) => SheetItem::Field {
            label: f.label.clone(),
            text: f.text.clone(),
            placeholder: f.placeholder.clone(),
            secure: f.secure,
            titled: f.titled,
            autofill: match f.autofill {
                Autofill::Nothing => String::new(),
                Autofill::UserName => "username".to_owned(),
                Autofill::Password => "password".to_owned(),
            },
            multiline: f.multiline,
            required: f.required,
        },
        Item::Choice {
            label,
            options,
            selected,
            titled,
            inline,
            enabled_for,
        } => SheetItem::Choice {
            label: label.clone(),
            options: options.clone(),
            selected: u32::try_from(*selected).unwrap_or_default(),
            titled: *titled,
            inline: *inline,
            enabled_for: enabled_for.as_ref().map(|(item, selected)| SheetCondition {
                item: u32::try_from(*item).unwrap_or_default(),
                selected: selected
                    .iter()
                    .filter_map(|i| u32::try_from(*i).ok())
                    .collect(),
            }),
        },
        Item::Toggle { title, on } => SheetItem::Toggle {
            title: title.clone(),
            on: *on,
        },
        Item::Heading(text) => SheetItem::Heading { text: text.clone() },
        Item::Text { label, text } => SheetItem::Text {
            label: label.clone(),
            text: text.clone(),
        },
        Item::Radios(radios) => SheetItem::Radios {
            label: radios.label.clone(),
            groups: radios.groups.iter().map(sheet_radios).collect(),
            follows: radios.follows.and_then(|item| u32::try_from(item).ok()),
            note: radios.note.clone(),
        },
    }
}

/// A sheet on screen, which Rust can withdraw when what it asks about goes away or is answered
/// elsewhere; the reply is then a cancel.
pub(crate) struct Shown {
    window: Retained<NSWindow>,
    request: Option<u64>,
}

impl Shown {
    pub(crate) fn withdraw(&self) {
        if let Some(request) = self.request {
            crate::swift_ui::cancel(request);
        } else if let Some(parent) = self.window.sheetParent() {
            parent.endSheet_returnCode(&self.window, objc2_app_kit::NSModalResponseAbort);
        }
    }
}

impl Confirmation {
    pub(crate) fn new(kind: Kind, title: String, confirm: String, cancel: String) -> Self {
        Self {
            kind,
            title,
            message: String::new(),
            lines: Vec::new(),
            code: false,
            confirm,
            cancel,
            alternate: None,
            checkbox: None,
            items: Vec::new(),
            columns: false,
            focus_field: 0,
            helps: Vec::new(),
            live: None,
            icon: None,
        }
    }

    pub(crate) fn icon(mut self, icon: Retained<objc2_app_kit::NSImage>) -> Self {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn alternate(mut self, title: String) -> Self {
        self.alternate = Some(title);
        self
    }

    pub(crate) fn notice(title: String, ok: String) -> Self {
        Self::new(Kind::Notice, title, ok, String::new())
    }

    pub(crate) fn message(mut self, message: String) -> Self {
        self.message = message;
        self
    }

    pub(crate) fn lines(mut self, lines: Vec<String>) -> Self {
        self.lines = lines;
        self
    }

    /// Lines of code or configuration, shown in a fixed-width font.
    pub(crate) fn code(mut self, lines: Vec<String>) -> Self {
        self.lines = lines;
        self.code = true;
        self
    }

    /// A text field with its initial text; VoiceOver reads `label`.
    pub(crate) fn field(mut self, label: String, text: String, placeholder: String) -> Self {
        self.items.push(Item::Field(Field {
            label,
            text,
            placeholder,
            secure: false,
            titled: false,
            autofill: Autofill::Nothing,
            multiline: false,
            required: false,
        }));
        self
    }

    /// The user name field of a sign-in, which the system may fill in.
    pub(crate) fn user_name_field(self, label: String, text: String, placeholder: String) -> Self {
        let mut this = self.field(label, text, placeholder);
        if let Some(Item::Field(field)) = this.items.last_mut() {
            field.autofill = Autofill::UserName;
        }
        this
    }

    /// A text field with `label` shown above it.
    pub(crate) fn titled_field(mut self, label: String, text: String) -> Self {
        self.items.push(Item::Field(Field {
            label,
            text,
            placeholder: String::new(),
            secure: false,
            titled: true,
            autofill: Autofill::Nothing,
            multiline: false,
            required: false,
        }));
        self
    }

    /// A pop-up menu titled `label` with `options`, `selected` chosen.
    pub(crate) fn choice(mut self, label: String, options: Vec<String>, selected: usize) -> Self {
        self.items.push(Item::Choice {
            label,
            options,
            selected,
            titled: true,
            inline: false,
            enabled_for: None,
        });
        self
    }

    /// A pop-up menu without a visible title; VoiceOver reads `label`.
    pub(crate) fn untitled_choice(
        mut self,
        label: String,
        options: Vec<String>,
        selected: usize,
    ) -> Self {
        self.items.push(Item::Choice {
            label,
            options,
            selected,
            titled: false,
            inline: false,
            enabled_for: None,
        });
        self
    }

    /// A titled field taking new lines.
    pub(crate) fn multiline_field(
        mut self,
        label: String,
        text: String,
        placeholder: String,
    ) -> Self {
        self = self.field(label, text, placeholder);
        if let Some(Item::Field(field)) = self.items.last_mut() {
            field.titled = true;
            field.multiline = true;
        }
        self
    }

    /// Describes the content of the last field while it is empty.
    pub(crate) fn placeholder(mut self, placeholder: String) -> Self {
        if let Some(Item::Field(field)) = self.items.last_mut() {
            field.placeholder = placeholder;
        }
        self
    }

    /// The last field must not be blank to confirm.
    pub(crate) fn required(mut self) -> Self {
        if let Some(Item::Field(field)) = self.items.last_mut() {
            field.required = true;
        }
        self
    }

    /// Shows the last field's label.
    pub(crate) fn titled(mut self) -> Self {
        if let Some(Item::Field(field)) = self.items.last_mut() {
            field.titled = true;
        }
        self
    }

    /// Puts the last choice on the row of the item before.
    pub(crate) fn inline(mut self) -> Self {
        if let Some(Item::Choice { inline, .. }) = self.items.last_mut() {
            *inline = true;
        }
        self
    }

    /// Disables the last choice unless the choice at `item` has one of the `selected` options.
    pub(crate) fn enabled_for(mut self, item: usize, selected: &[usize]) -> Self {
        if let Some(Item::Choice { enabled_for, .. }) = self.items.last_mut() {
            *enabled_for = Some((item, selected.to_vec()));
        }
        self
    }

    pub(crate) fn columns(mut self) -> Self {
        self.columns = true;
        self
    }

    pub(crate) fn toggle(mut self, title: String, on: bool) -> Self {
        self.items.push(Item::Toggle { title, on });
        self
    }

    pub(crate) fn radios(mut self, radios: Radios) -> Self {
        self.items.push(Item::Radios(radios));
        self
    }

    pub(crate) fn heading(mut self, text: String) -> Self {
        self.items.push(Item::Heading(text));
        self
    }

    /// The text fields of the form, in order.
    #[cfg(test)]
    pub(crate) fn fields(&self) -> Vec<&Field> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Field(field) => Some(field),
                _ => None,
            })
            .collect()
    }

    /// A field whose text is hidden (a password).
    pub(crate) fn secure_field(mut self, label: String, placeholder: String) -> Self {
        self.items.push(Item::Field(Field {
            label,
            text: String::new(),
            placeholder,
            secure: true,
            titled: false,
            autofill: Autofill::Password,
            multiline: false,
            required: false,
        }));
        self
    }

    pub(crate) fn text_line(mut self, label: String, text: String) -> Self {
        self.items.push(Item::Text { label, text });
        self
    }

    /// Puts a "?" beside the item added last.
    pub(crate) fn help(mut self, label: String, text: String) -> Self {
        self.helps
            .push((self.items.len().saturating_sub(1), label, text));
        self
    }

    /// Has `check` follow the form as it is filled in, starting from the items' own values.
    pub(crate) fn checked(
        mut self,
        check: impl Fn(&[String], Option<usize>) -> FormState + 'static,
    ) -> Self {
        self.live = Some(Live {
            values: self.items.iter().map(Item::value).collect(),
            check: Rc::new(check),
        });
        self
    }

    /// Focus starts in field `index` instead of the first.
    pub(crate) fn focus_field(mut self, index: usize) -> Self {
        self.focus_field = index;
        self
    }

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

    /// In the order shown: cancel, the third button, confirm.
    fn buttons(&self) -> Vec<SheetButton> {
        let button = |choice, title: &String, destructive| SheetButton {
            choice,
            title: title.clone(),
            destructive,
        };
        if self.kind == Kind::Notice {
            let mut buttons: Vec<_> = self
                .alternate
                .iter()
                .map(|alternate| button(ALTERNATE, alternate, false))
                .collect();
            buttons.push(button(0, &self.confirm, false));
            return buttons;
        }
        let mut buttons = vec![button(CANCEL, &self.cancel, false)];
        if let Some(alternate) = &self.alternate {
            buttons.push(button(ALTERNATE, alternate, false));
        }
        buttons.push(button(
            CONFIRM,
            &self.confirm,
            self.kind == Kind::Destructive,
        ));
        buttons
    }

    fn sheet(&self, request: u64, room: f64) -> Sheet {
        Sheet {
            request,
            room,
            title: self.title.clone(),
            message: self.message.clone(),
            lines: self.lines.clone(),
            code: self.code,
            buttons: self.buttons(),
            keys: self.keys(),
            checkbox: self.checkbox.clone(),
            items: self.items.iter().map(sheet_item).collect(),
            columns: self.columns,
            focus_field: u32::try_from(self.focus_field).unwrap_or_default(),
            helps: self
                .helps
                .iter()
                .map(|(item, label, text)| SheetHelp {
                    item: index(*item),
                    label: label.clone(),
                    text: text.clone(),
                })
                .collect(),
            live: self
                .live
                .as_ref()
                .map(|live| sheet_state((live.check)(&live.values, None))),
            icon: self
                .icon
                .as_ref()
                .and_then(|icon| crate::cocoa::png_data(icon, ICON_PIXELS))
                .map(|png| crate::swift_ui::base64(&png)),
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
    ) -> Option<Rc<Shown>> {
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
        let sheet = sheet?;
        self.ivars().sheets.borrow_mut().push(sheet.window.clone());
        shown.replace(Some(sheet.window.clone()));
        Some(sheet)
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
/// (cancelled) without a parent.
pub(crate) fn present(
    parent: Option<&NSWindow>,
    confirmation: &Confirmation,
    on_reply: impl FnOnce(Reply) + 'static,
) -> Option<Rc<Shown>> {
    let Some(parent) = parent else {
        on_reply(Reply::CANCELLED);
        return None;
    };
    if crate::swift_ui::enabled() {
        present_in_swift(parent, confirmation, on_reply)
    } else {
        Some(Rc::new(Shown {
            window: present_alert(parent, confirmation, on_reply),
            request: None,
        }))
    }
}

fn present_in_swift(
    parent: &NSWindow,
    confirmation: &Confirmation,
    on_reply: impl FnOnce(Reply) + 'static,
) -> Option<Rc<Shown>> {
    let shown: Rc<RefCell<Option<Retained<NSWindow>>>> = Rc::default();
    let live = confirmation.live.clone();
    let view = {
        let shown = shown.clone();
        crate::swift_ui::register_view(crate::swift_ui::CommandOwner::nowhere(), move |action| {
            if let Some(live) = &live {
                check_changes(&shown, live, action);
            }
        })
    };
    let request = {
        let shown = shown.clone();
        let items = confirmation.items.clone();
        crate::swift_ui::ask(view, move |answer| {
            if let Some(sheet) = shown.borrow_mut().take()
                && let Some(parent) = sheet.sheetParent()
            {
                parent.endSheet(&sheet);
            }
            crate::swift_ui::close_view(view);
            on_reply(Reply::from_answer(answer, &items));
        })
    };
    let room = parent.frame().size.height - SHEET_MARGIN;
    let Some(sheet) = crate::swift_ui::make_sheet_window(view, &confirmation.sheet(request, room))
    else {
        crate::swift_ui::cancel(request);
        return None;
    };
    // Quitting goes ahead and denies the request (`swift_ui::deny_all`).
    sheet.setPreventsApplicationTerminationWhenModal(false);
    shown.replace(Some(sheet.clone()));
    parent.beginSheet_completionHandler(&sheet, None);
    Some(Rc::new(Shown {
        window: sheet,
        request: Some(request),
    }))
}

fn present_alert(
    parent: &NSWindow,
    confirmation: &Confirmation,
    on_reply: impl FnOnce(Reply) + 'static,
) -> Retained<NSWindow> {
    let (alert, read) = build_alert(parent.mtm(), confirmation);
    let on_reply = Cell::new(Some(on_reply));
    let handler = block2::RcBlock::new(move |response: objc2_app_kit::NSModalResponse| {
        if let Some(on_reply) = on_reply.take() {
            on_reply(read(response));
        }
    });
    alert.beginSheetModalForWindow_completionHandler(parent, Some(&handler));
    alert.window()
}

/// An `NSAlert` for `confirmation`, and what turns its response into the reply (keep it until
/// the alert is answered: it holds the alert's key monitor).
fn build_alert(
    mtm: MainThreadMarker,
    confirmation: &Confirmation,
) -> (
    Retained<NSAlert>,
    impl Fn(objc2_app_kit::NSModalResponse) -> Reply + 'static,
) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&confirmation.title));
    let mut text = confirmation.message.clone();
    if !confirmation.code {
        for line in &confirmation.lines {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
    }
    alert.setInformativeText(&NSString::from_str(&text));
    if confirmation.code {
        alert.setAccessoryView(Some(&code_view(mtm, &confirmation.lines.join("\n"))));
    }
    if confirmation.kind == Kind::Destructive {
        alert.setAlertStyle(NSAlertStyle::Warning);
    }
    if let Some(icon) = &confirmation.icon {
        // SAFETY: The alert only retains the image to draw it.
        unsafe { alert.setIcon(Some(icon)) };
    }
    let confirm = alert.addButtonWithTitle(&NSString::from_str(&confirmation.confirm));
    let alternate = confirmation
        .alternate
        .as_ref()
        .map(|title| alert.addButtonWithTitle(&NSString::from_str(title)));
    let cancel = if confirmation.kind == Kind::Notice {
        confirm.clone()
    } else {
        crate::ui::add_cancel_button(&alert, &confirmation.cancel)
    };
    // Only Return's and Esc's buttons have keys.
    if let Some(alternate) = &alternate {
        alternate.setKeyEquivalent(&NSString::from_str(""));
    }
    let has_alternate = alternate.is_some();
    if let Some(checkbox) = &confirmation.checkbox {
        alert.setShowsSuppressionButton(true);
        if let Some(button) = alert.suppressionButton() {
            button.setTitle(&NSString::from_str(checkbox));
        }
    }
    let controls: Vec<Control> = confirmation
        .items
        .iter()
        .map(|item| alert_control(mtm, item))
        .collect();
    if !controls.is_empty() {
        let stack = objc2_app_kit::NSStackView::new(mtm);
        stack.setOrientation(objc2_app_kit::NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        stack.setSpacing(crate::ui::tokens::spacing::STANDARD);
        for control in &controls {
            stack.addArrangedSubview(control.view());
        }
        let height = stack.fittingSize().height;
        stack.setFrame(objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(0.0, 0.0),
            objc2_foundation::NSSize::new(FIELD_WIDTH, height),
        ));
        alert.setAccessoryView(Some(&stack));
        alert.layout();
        let fields: Vec<&Retained<objc2_app_kit::NSTextField>> = controls
            .iter()
            .filter_map(|c| match c {
                Control::Field(f, _) => Some(f),
                _ => None,
            })
            .collect();
        let focus = fields.get(confirmation.focus_field).or(fields.first());
        alert
            .window()
            .setInitialFirstResponder(focus.map(|f| &***f as &objc2_app_kit::NSView));
    }
    let items = confirmation.items.clone();
    let kind = confirmation.kind;
    let monitor = alert_keys(&alert, kind, &confirm, &cancel);
    let suppression = alert.suppressionButton();
    let read = move |response: objc2_app_kit::NSModalResponse| {
        let _ = &monitor;
        let confirmed = response == NSAlertFirstButtonReturn && kind != Kind::Notice;
        let mut reply = Reply {
            confirmed,
            alternate: has_alternate && response == objc2_app_kit::NSAlertSecondButtonReturn,
            checked: suppression
                .as_ref()
                .is_some_and(|b| b.state() == objc2_app_kit::NSControlStateValueOn),
            ..Reply::CANCELLED
        };
        if confirmed {
            reply.read_values(&items, controls.iter().map(Control::value).collect());
        }
        reply
    };
    (alert, read)
}

/// A control of an alert's form.
enum Control {
    /// The field, and the view holding it with its title, if titled.
    Field(
        Retained<objc2_app_kit::NSTextField>,
        Option<Retained<objc2_app_kit::NSStackView>>,
    ),
    Choice(
        Retained<objc2_app_kit::NSStackView>,
        Retained<objc2_app_kit::NSPopUpButton>,
    ),
    Toggle(Retained<NSButton>),
    Heading(Retained<objc2_app_kit::NSTextField>),
}

impl Control {
    fn view(&self) -> &objc2_app_kit::NSView {
        match self {
            Self::Field(_, Some(titled)) => titled,
            Self::Field(f, None) | Self::Heading(f) => f,
            Self::Choice(row, _) => row,
            Self::Toggle(b) => b,
        }
    }

    /// The value an answer carries for it (see `Action::Answer`).
    fn value(&self) -> String {
        match self {
            Self::Field(f, _) => f.stringValue().to_string(),
            Self::Choice(_, popup) => popup.indexOfSelectedItem().max(0).to_string(),
            Self::Toggle(b) => {
                if b.state() == objc2_app_kit::NSControlStateValueOn {
                    "1".to_owned()
                } else {
                    "0".to_owned()
                }
            }
            Self::Heading(_) => String::new(),
        }
    }
}

fn alert_control(mtm: MainThreadMarker, item: &Item) -> Control {
    use objc2_app_kit::{NSPopUpButton, NSSecureTextField, NSStackView, NSTextField};
    match item {
        Item::Field(f) => {
            let field: Retained<NSTextField> = if f.secure {
                Retained::into_super(NSSecureTextField::new(mtm))
            } else {
                NSTextField::new(mtm)
            };
            field.setStringValue(&NSString::from_str(&f.text));
            field.setPlaceholderString(Some(&NSString::from_str(&f.placeholder)));
            objc2_app_kit::NSAccessibility::setAccessibilityLabel(
                &*field,
                Some(&NSString::from_str(&f.label)),
            );
            field
                .widthAnchor()
                .constraintEqualToConstant(FIELD_WIDTH)
                .setActive(true);
            let titled = f.titled.then(|| {
                let stack = NSStackView::new(mtm);
                stack.setOrientation(objc2_app_kit::NSUserInterfaceLayoutOrientation::Vertical);
                stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
                stack.setSpacing(crate::ui::tokens::spacing::SMALL);
                stack.addArrangedSubview(&NSTextField::labelWithString(
                    &NSString::from_str(&f.label),
                    mtm,
                ));
                stack.addArrangedSubview(&field);
                stack
            });
            Control::Field(field, titled)
        }
        Item::Choice {
            label,
            options,
            selected,
            titled,
            ..
        } => {
            let popup = NSPopUpButton::new(mtm);
            objc2_app_kit::NSAccessibility::setAccessibilityLabel(
                &*popup,
                Some(&NSString::from_str(label)),
            );
            for option in options {
                popup.addItemWithTitle(&NSString::from_str(option));
            }
            popup.selectItemAtIndex(isize::try_from(*selected).unwrap_or_default());
            let row = NSStackView::new(mtm);
            row.setSpacing(crate::ui::tokens::spacing::STANDARD);
            if *titled {
                row.addArrangedSubview(&NSTextField::labelWithString(
                    &NSString::from_str(label),
                    mtm,
                ));
            }
            row.addArrangedSubview(&popup);
            Control::Choice(row, popup)
        }
        Item::Toggle { title, on } => {
            // SAFETY: A checkbox without a target or action.
            let button = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(title),
                    None,
                    None,
                    mtm,
                )
            };
            button.setState(if *on {
                objc2_app_kit::NSControlStateValueOn
            } else {
                objc2_app_kit::NSControlStateValueOff
            });
            Control::Toggle(button)
        }
        // Sheets with radio buttons build their own alert.
        Item::Radios(_) => {
            Control::Heading(NSTextField::labelWithString(&NSString::from_str(""), mtm))
        }
        Item::Text { label, text } => Control::Heading(NSTextField::labelWithString(
            &NSString::from_str(&format!("{label} {text}")),
            mtm,
        )),
        Item::Heading(text) => {
            let heading = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            heading.setFont(Some(&objc2_app_kit::NSFont::boldSystemFontOfSize(
                objc2_app_kit::NSFont::systemFontSize(),
            )));
            Control::Heading(heading)
        }
    }
}

/// Selectable fixed-width text for an alert's accessory.
fn code_view(mtm: MainThreadMarker, text: &str) -> Retained<objc2_app_kit::NSView> {
    use objc2_app_kit::{NSFont, NSTextField};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    field.setSelectable(true);
    field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        NSFont::smallSystemFontSize(),
        0.0,
    )));
    field.setPreferredMaxLayoutWidth(CODE_WIDTH);
    let height = field.sizeThatFits(NSSize::new(CODE_WIDTH, f64::MAX)).height;
    field.setFrame(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(CODE_WIDTH, height),
    ));
    Retained::into_super(Retained::into_super(field))
}

/// Asks with `confirmation` in a window of its own, modal for the whole app, and returns the
/// answer: for questions not tied to one window (quitting, a program connecting).
pub(crate) fn ask_now(mtm: MainThreadMarker, confirmation: &Confirmation) -> Reply {
    if !crate::swift_ui::enabled() {
        let (alert, read) = build_alert(mtm, confirmation);
        return read(alert.runModal());
    }
    let answered: Rc<RefCell<Option<Answered>>> = Rc::default();
    let view = crate::swift_ui::register_view(crate::swift_ui::CommandOwner::nowhere(), |_| {});
    let request = {
        let answered = answered.clone();
        crate::swift_ui::ask(view, move |answer| {
            answered.replace(answer);
            crate::swift_ui::close_view(view);
            NSApplication::sharedApplication(mtm).stopModal();
        })
    };
    let room = objc2_app_kit::NSScreen::mainScreen(mtm).map_or(MIN_ROOM, |screen| {
        screen.visibleFrame().size.height - SHEET_MARGIN
    });
    let Some(window) = crate::swift_ui::make_sheet_window(view, &confirmation.sheet(request, room))
    else {
        crate::swift_ui::cancel(request);
        return Reply::CANCELLED;
    };
    window.center();
    NSApplication::sharedApplication(mtm).runModalForWindow(&window);
    window.orderOut(None);
    Reply::from_answer(answered.take(), &confirmation.items)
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
    use super::{
        ALTERNATE, Autofill, CANCEL, CHECKED, CONFIRM, Confirmation, Field, Item, Kind, MIN_ROOM,
        Reply,
    };

    fn confirmation(kind: Kind) -> Confirmation {
        Confirmation {
            kind,
            title: "t".into(),
            message: String::new(),
            lines: Vec::new(),
            code: false,
            confirm: "c".into(),
            cancel: "x".into(),
            alternate: None,
            checkbox: None,
            items: Vec::new(),
            columns: false,
            focus_field: 0,
            helps: Vec::new(),
            live: None,
            icon: None,
        }
    }

    #[test]
    fn irreversible_actions_are_cancelled_by_return_and_escape() {
        let keys = confirmation(Kind::Destructive).keys();
        assert_eq!(keys.on_return, Some(CANCEL));
        assert_eq!(keys.on_escape, CANCEL);
        assert_eq!(keys.focus, CANCEL);
        let sheet = confirmation(Kind::Destructive).sheet(1, MIN_ROOM);
        assert!(sheet.buttons[1].destructive);
        assert!(!sheet.buttons[0].destructive);
    }

    #[test]
    fn granting_sheets_ignore_return_and_start_on_deny() {
        let keys = confirmation(Kind::Granting).keys();
        assert_eq!(keys.on_return, None);
        assert_eq!(keys.on_escape, CANCEL);
        assert_eq!(keys.focus, CANCEL);
        let sheet = confirmation(Kind::Granting).sheet(1, MIN_ROOM);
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
        let sheet = c.sheet(1, MIN_ROOM);
        assert_eq!(sheet.buttons.len(), 1);
        assert_eq!(sheet.buttons[0].title, "OK");
    }

    #[test]
    fn a_third_button_sits_between_cancel_and_confirm_without_a_key() {
        let c = confirmation(Kind::Granting).alternate("Keep".into());
        let sheet = c.sheet(1, MIN_ROOM);
        let choices: Vec<u32> = sheet.buttons.iter().map(|b| b.choice).collect();
        assert_eq!(choices, vec![CANCEL, ALTERNATE, CONFIRM]);
        assert_ne!(sheet.keys.on_escape, ALTERNATE);
        assert_ne!(sheet.keys.focus, ALTERNATE);
        assert!(Reply::from_answer(Some(answer(ALTERNATE)), &[]).alternate);
        assert!(!Reply::from_answer(Some(answer(ALTERNATE)), &[]).confirmed);
    }

    #[test]
    fn a_notice_can_offer_a_second_button_that_no_key_presses() {
        let sheet = Confirmation::notice("Saved".into(), "OK".into())
            .alternate("Show in Finder".into())
            .sheet(1, MIN_ROOM);
        let choices: Vec<u32> = sheet.buttons.iter().map(|b| b.choice).collect();
        assert_eq!(choices, vec![ALTERNATE, 0]);
        assert_eq!(sheet.keys.on_return, Some(0));
        assert_eq!(sheet.keys.on_escape, 0);
        assert!(Reply::from_answer(Some(answer(ALTERNATE)), &[]).alternate);
    }

    #[test]
    fn plain_confirmations_confirm_with_return() {
        let keys = confirmation(Kind::Plain).keys();
        assert_eq!(keys.on_return, Some(CONFIRM));
        assert_eq!(keys.on_escape, CANCEL);
    }

    fn answer(choice: u32) -> crate::swift_ui::Answered {
        crate::swift_ui::Answered {
            choice,
            values: Vec::new(),
        }
    }

    #[test]
    fn only_a_confirmed_answer_carries_the_fields_text() {
        let text = |choice| crate::swift_ui::Answered {
            choice,
            values: vec!["typed".into()],
        };
        let field = [Item::Field(Field {
            label: String::new(),
            text: String::new(),
            placeholder: String::new(),
            secure: false,
            titled: false,
            autofill: Autofill::Nothing,
            multiline: false,
            required: false,
        })];
        assert_eq!(
            Reply::from_answer(Some(text(CONFIRM)), &field).text(),
            Some("typed")
        );
        assert_eq!(Reply::from_answer(Some(text(CANCEL)), &field).text(), None);
    }

    #[test]
    fn answers_carry_the_button_and_the_checkbox() {
        assert_eq!(Reply::from_answer(None, &[]), Reply::default());
        assert!(Reply::from_answer(Some(answer(CONFIRM)), &[]).confirmed);
        assert!(!Reply::from_answer(Some(answer(CANCEL)), &[]).confirmed);
        let checked = Reply::from_answer(Some(answer(CANCEL + CHECKED)), &[]);
        assert!(!checked.confirmed && checked.checked);
        let both = Reply::from_answer(Some(answer(CONFIRM + CHECKED)), &[]);
        assert!(both.confirmed && both.checked);
        assert!(
            !Reply::from_answer(Some(answer(7)), &[]).confirmed,
            "an unknown button confirmed"
        );
    }

    #[test]
    fn the_sheet_sends_what_the_confirmation_says() {
        let mut c = confirmation(Kind::Granting);
        c.lines = vec!["example.com".into()];
        c.checkbox = Some("k".into());
        let sheet = c.sheet(9, MIN_ROOM);
        assert_eq!(sheet.request, 9);
        assert_eq!(sheet.lines, vec!["example.com".to_owned()]);
        assert_eq!(sheet.buttons[0].title, "x");
        assert_eq!(sheet.buttons[1].title, "c");
        assert_eq!(sheet.checkbox.as_deref(), Some("k"));
    }
}
