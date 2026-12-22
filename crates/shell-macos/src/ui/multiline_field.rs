// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A wrapping text field for longer text in a sheet: Return inserts a new line, ⌘Return presses
//! the sheet's default button, and Tab moves to the next field. While an input method composes
//! text, Return only confirms it (AppKit doesn't ask the delegate then).

use std::cell::RefCell;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{NSObjectProtocol, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSControl, NSControlTextEditingDelegate, NSEventModifierFlags, NSEventType,
    NSStandardKeyBindingResponding, NSTextField, NSTextFieldDelegate, NSTextView,
};
use objc2_foundation::{NSObject, NSString};

/// Key codes of Return and of Enter on the numeric keypad.
const RETURN_KEY_CODES: [u16; 2] = [36, 76];

define_class!(
    /// Delegate of multi-line fields, kept in `DELEGATES` while its field exists.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisMultilineFieldDelegate"]
    struct MultilineDelegate;

    unsafe impl NSObjectProtocol for MultilineDelegate {}

    unsafe impl NSControlTextEditingDelegate for MultilineDelegate {
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_do_command(
            &self,
            _control: &NSControl,
            text_view: &NSTextView,
            command: Sel,
        ) -> bool {
            let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
            let return_key = event.as_ref().is_some_and(|e| {
                e.r#type() == NSEventType::KeyDown && RETURN_KEY_CODES.contains(&e.keyCode())
            });
            let command_key = event
                .as_ref()
                .is_some_and(|e| e.modifierFlags().contains(NSEventModifierFlags::Command));
            let newline = command == sel!(insertNewline:);
            let confirm = return_key && command_key && (newline || command == sel!(noop:));
            if confirm {
                if let Some(button) = text_view.window().and_then(|w| w.defaultButtonCell()) {
                    // SAFETY: Clicks the window's own default button with no sender; a disabled
                    // button ignores it.
                    unsafe { button.performClick(None) };
                }
            } else if newline {
                // SAFETY: Inserts a line break at the selection; the sender may be nil.
                unsafe { text_view.insertNewlineIgnoringFieldEditor(None) };
            }
            confirm || newline
        }
    }

    unsafe impl NSTextFieldDelegate for MultilineDelegate {}
);

thread_local! {
    static DELEGATES: RefCell<Vec<(Weak<NSTextField>, Retained<MultilineDelegate>)>> =
        const { RefCell::new(Vec::new()) };
}

/// A wrapping field holding `text`, with `placeholder` shown while empty.
pub(crate) fn multiline_field(
    mtm: MainThreadMarker,
    text: &str,
    placeholder: &str,
) -> Retained<NSTextField> {
    let field = NSTextField::textFieldWithString(&NSString::from_str(text), mtm);
    field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
    field.setUsesSingleLineMode(false);
    if let Some(cell) = field.cell() {
        cell.setWraps(true);
        cell.setScrollable(false);
    }
    // SAFETY: Initializes a freshly allocated object using NSObject's init.
    let delegate: Retained<MultilineDelegate> =
        unsafe { msg_send![MultilineDelegate::alloc(mtm), init] };
    // SAFETY: The delegate is weak; `DELEGATES` keeps it until the field is gone.
    unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    DELEGATES.with_borrow_mut(|delegates| {
        delegates.retain(|(field, _)| field.load().is_some());
        delegates.push((Weak::from_retained(&field), delegate));
    });
    field
}
