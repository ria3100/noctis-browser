// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A muted "?" button beside a control: its tooltip is a help text, and pressing it (also from the
//! keyboard or VoiceOver) shows the same text in a popover, which Esc closes on its own.

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSFont, NSPopover, NSPopoverBehavior, NSTextField, NSView,
    NSViewController,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSRectEdge, NSSize, NSString};

use super::tokens::spacing;
use std::cell::{OnceCell, RefCell};

const SYMBOL: &str = "questionmark.circle";
/// Width the popover's text wraps at.
const TEXT_WIDTH: f64 = 260.0;
/// Space around the popover's text.
const PADDING: f64 = spacing::MEDIUM;

#[derive(Default)]
struct Ivars {
    text: OnceCell<String>,
}

define_class!(
    /// The target of a help button, kept in `TARGETS` while its button exists.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisHelpButtonTarget"]
    #[ivars = Ivars]
    struct HelpTarget;

    unsafe impl NSObjectProtocol for HelpTarget {}

    impl HelpTarget {
        #[unsafe(method(showHelp:))]
        fn show_help(&self, sender: &NSButton) {
            if let Some(text) = self.ivars().text.get() {
                show_popover(sender, text);
            }
        }
    }
);

thread_local! {
    /// Targets of the help buttons made so far; a button holds its target weakly.
    static TARGETS: RefCell<Vec<(Weak<NSButton>, Retained<HelpTarget>)>> =
        const { RefCell::new(Vec::new()) };
}

/// A "?" button named `label` for VoiceOver, whose tooltip and popover show `text`.
pub(crate) fn help_button(mtm: MainThreadMarker, label: &str, text: &str) -> Retained<NSButton> {
    let target = HelpTarget::alloc(mtm).set_ivars(Ivars::default());
    // SAFETY: Initializes a freshly allocated object with ivars set using NSObject's init.
    let target: Retained<HelpTarget> = unsafe { msg_send![super(target), init] };
    let _ = target.ivars().text.set(text.to_owned());
    let button = super::symbol_button(mtm, SYMBOL, label, &target, sel!(showHelp:));
    button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    button.setToolTip(Some(&NSString::from_str(text)));
    button.setAccessibilityLabel(Some(&NSString::from_str(label)));
    TARGETS.with_borrow_mut(|targets| {
        targets.retain(|(button, _)| button.load().is_some());
        targets.push((Weak::from_retained(&button), target));
    });
    button
}

fn show_popover(button: &NSButton, text: &str) {
    let mtm = button.mtm();
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    label.setSelectable(true);
    let size = label.sizeThatFits(NSSize::new(TEXT_WIDTH, f64::MAX));
    let content = NSView::new(mtm);
    content.setFrameSize(NSSize::new(
        TEXT_WIDTH + PADDING * 2.0,
        size.height.ceil() + PADDING * 2.0,
    ));
    label.setFrame(NSRect::new(
        NSPoint::new(PADDING, PADDING),
        NSSize::new(TEXT_WIDTH, size.height.ceil()),
    ));
    content.addSubview(&label);
    let controller = NSViewController::new(mtm);
    controller.setView(&content);
    let popover = NSPopover::new(mtm);
    popover.setBehavior(NSPopoverBehavior::Transient);
    popover.setContentViewController(Some(&controller));
    popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), button, NSRectEdge::MaxX);
}
