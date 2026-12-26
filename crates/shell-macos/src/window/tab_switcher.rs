// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ⌃⇥ / ⌃⇧⇥: switches tabs in the window in most-recently-used order. While ⌃ is held a small
//! list is shown; releasing ⌃ switches to the selected tab, Esc cancels. Not while a terminal has
//! focus.

mod swift;

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};

use super::{TabId, WindowController};
use crate::terminal::TerminalView;
use crate::ui::tokens::spacing;

const TAB_KEY_CODE: u16 = 48;
const ESCAPE_KEY_CODE: u16 = 53;
const WIDTH: f64 = 420.0;
const PADDING: f64 = spacing::STANDARD;
/// Rows shown at once; the list scrolls to keep the selection visible.
const MAX_ROWS: usize = 12;

struct Switch {
    controller: Retained<WindowController>,
    /// Most recently used first.
    order: Vec<TabId>,
    index: usize,
    /// The list, and its rows as made at the start.
    swift: Option<crate::swift_ui::SwiftView>,
    swift_rows: Vec<crate::swift_ui::contract::SwitcherRow>,
}

thread_local! {
    static SWITCH: RefCell<Option<Switch>> = const { RefCell::new(None) };
    static MONITOR: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

/// Installs the app-wide key monitor. Call once at launch.
pub(crate) fn install() {
    let handler = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event.
        let event = unsafe { event.as_ref() };
        if handle(event) {
            std::ptr::null_mut()
        } else {
            std::ptr::from_ref(event).cast_mut()
        }
    });
    // SAFETY: The handler returns the event unchanged or nil, as the API requires.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::FlagsChanged,
            &handler,
        )
    };
    MONITOR.with_borrow_mut(|m| *m = monitor);
}

/// ⌃ without ⌘ or ⌥ (with or without ⇧).
fn is_switch_chord(flags: NSEventModifierFlags) -> bool {
    let other = NSEventModifierFlags::Command | NSEventModifierFlags::Option;
    flags.contains(NSEventModifierFlags::Control) && !flags.intersects(other)
}

/// A focused terminal gets ⌃⇥ itself.
fn starts_with(in_terminal: bool) -> bool {
    !in_terminal
}

/// Most recently used first.
fn by_recent_use<Id, At: Ord + Copy>(mut tabs: Vec<(Id, At)>) -> Vec<Id> {
    tabs.sort_by_key(|(_, last)| std::cmp::Reverse(*last));
    tabs.into_iter().map(|(id, _)| id).collect()
}

/// The next selection, wrapping at both ends; `len` is not zero.
fn stepped(index: usize, len: usize, backward: bool) -> usize {
    if backward {
        (index + len - 1) % len
    } else {
        (index + 1) % len
    }
}

/// Returns whether the event was used.
fn handle(event: &NSEvent) -> bool {
    let flags = event.modifierFlags();
    let control = flags.contains(NSEventModifierFlags::Control);
    let active = SWITCH.with_borrow(Option::is_some);
    if event.r#type() == NSEventType::FlagsChanged {
        if active && !control {
            finish(true);
        }
        return false;
    }
    if active && event.keyCode() == ESCAPE_KEY_CODE {
        finish(false);
        return true;
    }
    if event.keyCode() != TAB_KEY_CODE || !is_switch_chord(flags) {
        return false;
    }
    let backward = flags.contains(NSEventModifierFlags::Shift);
    if active {
        step(backward);
        return true;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(window) = event.window(mtm) else {
        return false;
    };
    // A focused terminal gets the keys itself.
    let in_terminal = window
        .firstResponder()
        .is_some_and(|responder| responder.downcast_ref::<TerminalView>().is_some());
    if !starts_with(in_terminal) {
        return false;
    }
    let Some(controller) = super::controller_for_window(&window) else {
        return false;
    };
    start(controller, backward)
}

fn start(controller: Retained<WindowController>, backward: bool) -> bool {
    let tabs: Vec<(TabId, std::time::Instant)> = controller
        .ivars()
        .tabs
        .borrow()
        .iter()
        .filter(|t| !t.hidden)
        .map(|t| (t.id, t.last_active))
        .collect();
    if tabs.len() < 2 {
        return false;
    }
    let order = by_recent_use(tabs);
    // From the current tab (the first), so a quick press goes to the one used before it.
    let index = stepped(0, order.len(), backward);
    SWITCH.with_borrow_mut(|s| {
        *s = Some(Switch {
            controller,
            order,
            index,
            swift: None,
            swift_rows: Vec::new(),
        });
    });
    swift::show();
    true
}

fn step(backward: bool) {
    SWITCH.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.index = stepped(s.index, s.order.len(), backward);
        }
    });
    swift::show();
}

fn finish(commit: bool) {
    let Some(switch) = SWITCH.with_borrow_mut(Option::take) else {
        return;
    };
    if let Some(swift) = &switch.swift {
        swift.view.removeFromSuperview();
    }
    if commit && let Some(&id) = switch.order.get(switch.index) {
        switch.controller.activate_tab(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_ordered_by_recent_use_and_a_quick_press_goes_back() {
        let order = by_recent_use(vec![('a', 1), ('b', 3), ('c', 2)]);
        assert_eq!(order, ['b', 'c', 'a']);
        assert_eq!(order[stepped(0, order.len(), false)], 'c');
        assert_eq!(order[stepped(0, order.len(), true)], 'a');
    }

    #[test]
    fn the_selection_wraps() {
        assert_eq!(stepped(2, 3, false), 0);
        assert_eq!(stepped(0, 3, true), 2);
    }

    #[test]
    fn only_control_starts_a_switch_and_a_terminal_keeps_it() {
        let control = NSEventModifierFlags::Control;
        assert!(is_switch_chord(control));
        assert!(is_switch_chord(control | NSEventModifierFlags::Shift));
        assert!(!is_switch_chord(control | NSEventModifierFlags::Command));
        assert!(!is_switch_chord(control | NSEventModifierFlags::Option));
        assert!(!is_switch_chord(NSEventModifierFlags::Shift));
        assert!(starts_with(false));
        assert!(!starts_with(true));
    }
}
