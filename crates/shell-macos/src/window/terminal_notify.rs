// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Notifies when a long terminal command finishes.
//!
//! Posts a macOS notification only when the command took at least `NOTIFY_AFTER` and the
//! terminal is not being watched; clicking it reveals the terminal. Private windows never
//! notify, to keep their history out of Notification Center.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::NSApplication;

use super::{TabId, WindowController, all_controllers};
use crate::space::SpaceId;
use crate::terminal::TerminalView;
use crate::ui::is_same_object;

const NOTIFY_AFTER: Duration = Duration::from_secs(10);

enum Place {
    Tab(TabId),
    Space { space: SpaceId, index: usize },
}

thread_local! {
    /// Notified terminals by notification serial, so a click can reveal them.
    static NOTIFIED: RefCell<HashMap<u64, Weak<TerminalView>>> = RefCell::new(HashMap::new());
    static SERIAL: Cell<u64> = const { Cell::new(0) };
}

/// `exit_code` is negative when unknown.
pub(crate) fn terminal_command_finished(view: &TerminalView, exit_code: i16, duration: Duration) {
    super::terminal_attention::mark(view);
    crate::sleep_guard::refresh();
    if duration < NOTIFY_AFTER || watched(view) || !crate::terminal_settings::notify_finished() {
        return;
    }
    let Some((controller, place)) = locate(view) else {
        return;
    };
    // Tab terminals cannot be revealed while "Use terminal" is off.
    let reachable = controller
        .reachable_terminals()
        .iter()
        .any(|v| crate::ui::is_same_object(&**v, view));
    if controller.is_private() || !reachable {
        return;
    }
    let title = if exit_code > 0 {
        tr!("terminal-command-failed", code = exit_code)
    } else {
        tr!("terminal-command-finished")
    };
    let body = tr!(
        "terminal-notification-body",
        place = place_name(&controller, &place),
        elapsed = elapsed(duration)
    );
    let serial = SERIAL.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    NOTIFIED.with(|n| {
        let mut notified = n.borrow_mut();
        notified.retain(|_, weak| weak.load().is_some());
        notified.insert(serial, Weak::from(view));
    });
    crate::notifications::notify_terminal(serial, &title, &body);
}

pub(crate) fn open_notified_terminal(serial: u64) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).activate();
    }
    if let Some(view) = NOTIFIED.with(|n| n.borrow().get(&serial).and_then(Weak::load)) {
        reveal(&view);
    }
}

/// Brings up the window, tab and terminal that `view` belongs to.
pub(super) fn reveal(view: &TerminalView) {
    let Some((controller, place)) = locate(view) else {
        return;
    };
    if let Some(window) = controller.window() {
        window.makeKeyAndOrderFront(None);
    }
    match place {
        Place::Tab(id) => {
            controller.activate_tab(id);
            controller.select_terminal(None);
        }
        Place::Space { space, index } => controller.show_space_terminal_of(&space, index),
    }
}

/// Noctis is frontmost, the terminal's window is key, and the terminal is not hidden.
pub(super) fn watched(view: &TerminalView) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    NSApplication::sharedApplication(mtm).isActive()
        && view.window().is_some_and(|w| w.isKeyWindow())
        && !view.isHiddenOrHasHiddenAncestor()
}

fn locate(view: &TerminalView) -> Option<(Retained<WindowController>, Place)> {
    for controller in all_controllers() {
        let ivars = controller.ivars();
        let tab = ivars
            .tabs
            .borrow()
            .iter()
            .find(|t| {
                t.terminal
                    .as_ref()
                    .is_some_and(|v| is_same_object(&**v, view))
            })
            .map(|t| t.id);
        if let Some(id) = tab {
            return Some((controller, Place::Tab(id)));
        }
        let space = ivars
            .space_terminals
            .borrow()
            .iter()
            .find_map(|(space, entry)| {
                entry
                    .views
                    .iter()
                    .position(|v| is_same_object(&**v, view))
                    .map(|index| (space.clone(), index))
            });
        if let Some((space, index)) = space {
            return Some((controller, Place::Space { space, index }));
        }
    }
    None
}

fn place_name(controller: &WindowController, place: &Place) -> String {
    match place {
        Place::Tab(id) => {
            let title = controller
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == *id)
                .map_or_default(super::sidebar_widgets::tab_title);
            tr!("terminal-of-tab", title = title)
        }
        Place::Space { space, .. } => {
            let name = crate::space::get(space).map_or_default(|s| s.name);
            tr!("terminal-of-space", name = name)
        }
    }
}

/// Human-readable duration (hours and minutes, or minutes and seconds).
fn elapsed(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match (seconds / 3600, seconds % 3600 / 60, seconds % 60) {
        (0, 0, s) => tr!("terminal-elapsed-seconds", seconds = s),
        (0, m, s) => tr!("terminal-elapsed-minutes", minutes = m, seconds = s),
        (h, m, _) => tr!("terminal-elapsed-hours", hours = h, minutes = m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_elapsed() {
        assert_eq!(elapsed(Duration::from_secs(12)), "12 sec");
        assert_eq!(elapsed(Duration::from_secs(125)), "2 min 5 sec");
        assert_eq!(elapsed(Duration::from_secs(3 * 3600 + 61)), "3 hr 1 min");
    }
}
