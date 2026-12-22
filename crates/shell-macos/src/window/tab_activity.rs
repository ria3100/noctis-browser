// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Blinking yellow "busy" dot shown in a sidebar tab row in place of the (hidden) close button when
//! an agent is operating the tab, the tab's agent chat is replying, or a program in the tab's terminal
//! reports progress (OSC 9;4). Space headers show the same dot while their terminal reports progress.
//! The dot does not blink when Reduce Motion is on.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadOnly, msg_send};
use objc2_app_kit::{NSBox, NSBoxType, NSColor, NSTitlePosition, NSView, NSWorkspace};
use objc2_foundation::{NSNumber, NSSize, NSString};

use super::{Tab, WindowController};
use crate::agent;

const BUSY_DOT_SIZE: f64 = 7.0;

/// One-way duration in seconds (bright to dim).
const BUSY_BLINK_DURATION: f64 = 0.8;

const BUSY_BLINK_MIN_OPACITY: f64 = 0.25;

const UNREAD_RING_WIDTH: f64 = 1.5;

/// Layer animation key.
const BUSY_BLINK_KEY: &str = "noctisBusyBlink";

/// Gap between a space header's dot and its collapse chevron.
const HEADER_BUSY_DOT_GAP: f64 = 6.0;

/// Created hidden, centered on the close button `close`.
pub(super) fn make_busy_dot(content: &NSView, close: &NSView) -> Retained<NSBox> {
    let dot = new_busy_dot(content);
    for constraint in [
        dot.centerXAnchor()
            .constraintEqualToAnchor(&close.centerXAnchor()),
        dot.centerYAnchor()
            .constraintEqualToAnchor(&close.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    dot
}

/// Created hidden, just left of the collapse chevron `chevron`.
pub(super) fn make_header_busy_dot(content: &NSView, chevron: &NSView) -> Retained<NSBox> {
    let dot = new_busy_dot(content);
    for constraint in [
        dot.trailingAnchor()
            .constraintEqualToAnchor_constant(&chevron.leadingAnchor(), -HEADER_BUSY_DOT_GAP),
        dot.centerYAnchor()
            .constraintEqualToAnchor(&chevron.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    dot
}

/// Created hidden, at the top trailing corner of `view`.
pub(super) fn make_corner_dot(content: &NSView, view: &NSView) -> Retained<NSBox> {
    let dot = new_busy_dot(content);
    for constraint in [
        dot.trailingAnchor()
            .constraintEqualToAnchor(&view.trailingAnchor()),
        dot.topAnchor().constraintEqualToAnchor(&view.topAnchor()),
    ] {
        constraint.setActive(true);
    }
    dot
}

/// Sets only the size; callers position it.
fn new_busy_dot(content: &NSView) -> Retained<NSBox> {
    let dot = NSBox::new(content.mtm());
    dot.setBoxType(NSBoxType::Custom);
    dot.setTitlePosition(NSTitlePosition::NoTitle);
    dot.setBorderWidth(0.0);
    dot.setCornerRadius(BUSY_DOT_SIZE / 2.0);
    dot.setFillColor(&NSColor::systemYellowColor());
    dot.setContentViewMargins(NSSize::new(0.0, 0.0));
    dot.setTranslatesAutoresizingMaskIntoConstraints(false);
    dot.setHidden(true);
    // The dot only shows while the close button is hidden (hover hides it), so it never blocks the button.
    dot.setWantsLayer(true);
    content.addSubview(&dot);
    for constraint in [
        dot.widthAnchor().constraintEqualToConstant(BUSY_DOT_SIZE),
        dot.heightAnchor().constraintEqualToConstant(BUSY_DOT_SIZE),
    ] {
        constraint.setActive(true);
    }
    dot
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dot {
    Hidden,
    /// Blinking yellow: working.
    Busy,
    /// Steady accent color: a terminal needs attention.
    Attention,
    /// A steady ring: a space has unread site notifications.
    Unread,
}

pub(super) fn show_dot(dot: &NSBox, state: Dot) {
    dot.setHidden(state == Dot::Hidden);
    let fill = match state {
        Dot::Attention => NSColor::controlAccentColor(),
        Dot::Unread => NSColor::clearColor(),
        Dot::Hidden | Dot::Busy => NSColor::systemYellowColor(),
    };
    dot.setFillColor(&fill);
    if state == Dot::Unread {
        dot.setBorderColor(&NSColor::secondaryLabelColor());
        dot.setBorderWidth(UNREAD_RING_WIDTH);
    } else {
        dot.setBorderWidth(0.0);
    }
    set_blinking(dot, state == Dot::Busy);
}

/// Blinks `dot` (which wants a layer) unless Reduce Motion is on.
pub(super) fn set_blinking(dot: &NSView, on: bool) {
    let Some(layer) = dot.layer() else {
        return;
    };
    let key = NSString::from_str(BUSY_BLINK_KEY);
    // SAFETY: Passes an NSString to CALayer's animationForKey:, which returns an animation or nil.
    let blinking: Option<Retained<AnyObject>> =
        unsafe { msg_send![&*layer, animationForKey: &*key] };
    let blink = on && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    if blink == blinking.is_some() {
        return;
    }
    if !blink {
        // SAFETY: Passes an NSString to CALayer's removeAnimationForKey:.
        let () = unsafe { msg_send![&*layer, removeAnimationForKey: &*key] };
        return;
    }
    let Some(class) = AnyClass::get(c"CABasicAnimation") else {
        return;
    };
    let path = NSString::from_str("opacity");
    // SAFETY: Calls CABasicAnimation's class and setter methods with correctly typed arguments;
    // the layer copies the animation in addAnimation:forKey:.
    unsafe {
        let animation: Retained<AnyObject> = msg_send![class, animationWithKeyPath: &*path];
        let from = NSNumber::new_f64(1.0);
        let to = NSNumber::new_f64(BUSY_BLINK_MIN_OPACITY);
        let () = msg_send![&*animation, setFromValue: &*from];
        let () = msg_send![&*animation, setToValue: &*to];
        let () = msg_send![&*animation, setDuration: BUSY_BLINK_DURATION];
        let () = msg_send![&*animation, setAutoreverses: true];
        let () = msg_send![&*animation, setRepeatCount: f32::INFINITY];
        let () = msg_send![&*layer, addAnimation: &*animation, forKey: &*key];
    }
}

pub(super) fn tab_busy(tab: &Tab) -> bool {
    tab.agent_operated
        || tab
            .chat_session
            .as_deref()
            .and_then(agent::session_for_key)
            .is_some_and(agent::is_busy)
        || tab.terminal.as_ref().is_some_and(|view| view.is_working())
}

impl WindowController {
    /// Syncs every tab row's busy dot (and close button) with current activity.
    pub(crate) fn refresh_busy_dots(&self) {
        let tabs = self.ivars().tabs.borrow();
        let rows = self.ivars().tab_rows.borrow();
        for (tab, row) in tabs.iter().zip(rows.iter()) {
            self.refresh_row_close(tab, row);
        }
        drop((tabs, rows));
        self.refresh_space_busy_dots();
        self.refresh_space_strip_marks();
        self.refresh_strip_busy();
        crate::sleep_guard::refresh();
    }
}
