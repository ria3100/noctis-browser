// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A row whose actions (edit, delete, reorder) show only while the pointer is over the row or
//! the keyboard focus is on one of them. Hidden actions are only transparent, so VoiceOver and
//! the key view loop still reach them.

use std::cell::{Cell, OnceCell};

use objc2::rc::Retained;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSEvent, NSResponder, NSTrackingArea,
    NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{NSObject, NSRect};

use super::tokens::motion;

#[derive(Default)]
pub(crate) struct State {
    hovered: Cell<bool>,
    focused: Cell<bool>,
    actions: OnceCell<Retained<NSView>>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisRevealRow"]
    #[ivars = State]
    pub(crate) struct RevealRow;

    impl RevealRow {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: The owner is self, which outlives the tracking area and removes it; no userInfo is passed.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            // SAFETY: Calls NSView's implementation of the same method.
            let () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().hovered.set(true);
            self.refresh();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().hovered.set(false);
            self.refresh();
        }
    }
);

impl RevealRow {
    fn refresh(&self) {
        let Some(actions) = self.ivars().actions.get() else {
            return;
        };
        let shown = self.ivars().hovered.get() || self.ivars().focused.get();
        let target = actions.clone();
        let changes =
            block2::RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
                // SAFETY: AppKit passes the current animation context.
                unsafe { context.as_ref() }.setDuration(super::animation_duration(motion::SHORT));
                target
                    .animator()
                    .setAlphaValue(if shown { 1.0 } else { 0.0 });
            });
        NSAnimationContext::runAnimationGroup(&changes);
    }
}

/// `row` in a view that shows `actions` (a view inside `row`) only under the pointer or while
/// one of them has the keyboard focus.
pub(crate) fn reveal_row(
    mtm: MainThreadMarker,
    row: &NSView,
    actions: &NSView,
) -> Retained<NSView> {
    let holder = RevealRow::alloc(mtm).set_ivars(State::default());
    // SAFETY: Calls NSView's init on a freshly allocated object with ivars set.
    let holder: Retained<RevealRow> = unsafe { msg_send![super(holder), init] };
    // The tracked area follows the visible rect, which reaches out to the clipping ancestor's
    // unless the row clips to its bounds.
    holder.setClipsToBounds(true);
    holder.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    holder.addSubview(row);
    for (a, b) in [
        (row.leadingAnchor(), holder.leadingAnchor()),
        (row.trailingAnchor(), holder.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    for (a, b) in [
        (row.topAnchor(), holder.topAnchor()),
        (row.bottomAnchor(), holder.bottomAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    actions.setAlphaValue(0.0);
    let _ = holder.ivars().actions.set(actions.retain());
    Retained::into_super(holder)
}

/// Tells the reveal row holding `view`, if any, that the keyboard focus moved onto or off it.
pub(crate) fn focus_changed(view: &NSView, focused: bool) {
    // SAFETY: Reads the view hierarchy on the main thread.
    let mut ancestor = unsafe { view.superview() };
    while let Some(candidate) = ancestor {
        if let Some(row) = candidate.downcast_ref::<RevealRow>() {
            row.ivars().focused.set(focused);
            row.refresh();
            return;
        }
        // SAFETY: As above.
        ancestor = unsafe { candidate.superview() };
    }
}

/// Shows a reveal row's actions as if the pointer were over it, for the design gallery.
pub(crate) fn show_actions(row: &NSView) {
    if let Some(row) = row.downcast_ref::<RevealRow>() {
        row.ivars().hovered.set(true);
        if let Some(actions) = row.ivars().actions.get() {
            actions.setAlphaValue(1.0);
        }
    }
}
