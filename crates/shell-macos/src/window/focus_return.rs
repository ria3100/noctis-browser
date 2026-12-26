// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where the focus goes when settings, a link preview or the agent column closes: back to where it
//! was when it opened, as long as the focus is still in the closing view.

use objc2::DefinedClass;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{NSControl, NSResponder, NSTextView, NSView};
use objc2_foundation::{NSRange, NSString};

use super::{TabId, WindowController};

/// The focus before something took it.
pub(crate) struct FocusReturn {
    /// The focused view; for a text field being edited, the field.
    target: Weak<NSResponder>,
    tab: Option<TabId>,
    /// Text and selection of the field being edited (the address bar text is replaced meanwhile).
    editing: Option<(Retained<NSString>, NSRange)>,
}

#[derive(Debug, PartialEq, Eq)]
enum Return<T> {
    /// The user moved the focus elsewhere while the view was open.
    Leave,
    Saved(T),
    Page,
}

/// `usable` is the saved focus if it can take the focus again.
fn decide<T>(focus_in_closing_view: bool, usable: Option<T>) -> Return<T> {
    match (focus_in_closing_view, usable) {
        (false, _) => Return::Leave,
        (true, Some(saved)) => Return::Saved(saved),
        (true, None) => Return::Page,
    }
}

/// The text field a field editor is editing.
fn edited_control(responder: &NSResponder) -> Option<Retained<NSControl>> {
    let editor = responder
        .downcast_ref::<NSTextView>()
        .filter(|t| t.isFieldEditor())?;
    let delegate = editor.delegate()?;
    let delegate: &AnyObject = ProtocolObject::as_ref(&*delegate);
    delegate.downcast_ref::<NSControl>().map(Into::into)
}

impl WindowController {
    /// Records the focus before opening something that takes it.
    pub(crate) fn remember_focus(&self) -> Option<FocusReturn> {
        let window = self.ivars().window.get()?;
        let responder = window.firstResponder()?;
        let tab = self.active_tab();
        if let Some(control) = edited_control(&responder) {
            let editing = control
                .currentEditor()
                .map(|editor| (editor.string(), editor.selectedRange()));
            return Some(FocusReturn {
                target: Weak::from_retained(&Retained::into_super(Retained::into_super(control))),
                tab,
                editing,
            });
        }
        // The window itself holds the focus when nothing else does.
        responder.downcast_ref::<NSView>()?;
        Some(FocusReturn {
            target: Weak::from_retained(&responder),
            tab,
            editing: None,
        })
    }

    /// Whether the focus is in `view` or nowhere; call before `view` leaves the window, which
    /// moves its focus to the window.
    pub(crate) fn focus_is_in(&self, view: &NSView) -> bool {
        let Some(responder) = self.ivars().window.get().and_then(|w| w.firstResponder()) else {
            return true;
        };
        responder
            .downcast_ref::<NSView>()
            .is_none_or(|focused| focused.isDescendantOf(view))
    }

    /// Whether a view in `view` has the focus.
    pub(super) fn has_focus_in(&self, view: &NSView) -> bool {
        self.ivars()
            .window
            .get()
            .and_then(|window| window.firstResponder())
            .and_then(|responder| responder.downcast::<NSView>().ok())
            .is_some_and(|focused| focused.isDescendantOf(view))
    }

    /// After a view closed: unless the focus had moved out of it (`focus_was_in` is false),
    /// focuses `saved` if it is still shown in the same tab, or the page.
    pub(crate) fn return_focus(&self, saved: Option<FocusReturn>, focus_was_in: bool) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let usable = saved
            .filter(|saved| saved.tab == self.active_tab())
            .and_then(|saved| saved.target.load().map(|target| (target, saved.editing)))
            .filter(|(target, _)| {
                target.downcast_ref::<NSView>().is_some_and(|view| {
                    view.window()
                        .is_some_and(|w| crate::ui::is_same_object(&*w, &**window))
                        && !view.isHiddenOrHasHiddenAncestor()
                })
            });
        match decide(focus_was_in, usable) {
            Return::Leave => {}
            Return::Saved((target, editing)) => {
                let control = target.downcast_ref::<NSControl>();
                if let (Some(control), Some((text, _))) = (control, &editing) {
                    control.setStringValue(text);
                }
                window.makeFirstResponder(Some(&target));
                if let (Some(editor), Some((text, range))) =
                    (control.and_then(NSControl::currentEditor), &editing)
                {
                    let length = text.length();
                    let location = range.location.min(length);
                    let range = NSRange::new(location, range.length.min(length - location));
                    editor.setSelectedRange(range);
                }
            }
            Return::Page => {
                match self.active_web_view() {
                    Some(web_view) => window.makeFirstResponder(Some(&web_view)),
                    None => window.makeFirstResponder(None),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Return, decide};

    #[test]
    fn focus_moved_elsewhere_is_left_alone() {
        assert_eq!(decide(false, Some(1)), Return::Leave);
        assert_eq!(decide::<i32>(false, None), Return::Leave);
    }

    #[test]
    fn focus_returns_to_the_saved_view_or_the_page() {
        assert_eq!(decide(true, Some(1)), Return::Saved(1));
        assert_eq!(decide::<i32>(true, None), Return::Page);
    }
}
