// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unread marks for terminals nobody is watching: set when a command finishes, the bell rings, a
//! program posts a notification (OSC 9 / 777), or a program stops reporting progress (it is
//! usually waiting for input). Shown as a blue dot in the terminal strip, the tab row and the
//! space header; cleared once the terminal is watched.

use objc2::DefinedClass;
use objc2::rc::Retained;

use super::terminal_notify::{reveal, watched};
use super::{WindowController, all_controllers};
use crate::space::SpaceId;
use crate::terminal::TerminalView;
use crate::ui::is_same_object;

/// Marks `view` unless it is being watched.
pub(crate) fn mark(view: &TerminalView) {
    if !view.has_surface() || watched(view) || !view.set_attention(true) {
        return;
    }
    if let Some(controller) = super::controller_for_view(view).or_else(|| owner(view)) {
        controller.refresh_busy_dots();
    }
}

/// Clears `view`'s mark once it is being watched.
pub(crate) fn clear_if_watched(view: &TerminalView) {
    if view.needs_attention()
        && watched(view)
        && view.set_attention(false)
        && let Some(controller) = super::controller_for_view(view)
    {
        controller.refresh_busy_dots();
    }
}

/// The window that owns `view`, also while the view is not in a window.
fn owner(view: &TerminalView) -> Option<Retained<WindowController>> {
    all_controllers()
        .into_iter()
        .find(|c| c.terminals().iter().any(|v| is_same_object(&**v, view)))
}

impl WindowController {
    /// Clears the mark of the terminal shown in this window if it is being watched.
    pub(crate) fn clear_watched_attention(&self) {
        let shown = self.ivars().terminal_view.borrow().clone();
        if let Some(view) = shown {
            clear_if_watched(&view);
        }
    }

    /// Develop > Next Terminal Needing Attention: reveals the next marked terminal, starting
    /// after the one shown in this window and continuing through the other windows.
    pub(crate) fn show_next_attention_terminal(&self) {
        let mut marked: Vec<Retained<TerminalView>> = Vec::new();
        let mut controllers = all_controllers();
        if let Some(index) = controllers.iter().position(|c| is_same_object(&**c, self)) {
            controllers.rotate_left(index);
        }
        for controller in &controllers {
            marked.extend(
                controller
                    .reachable_terminals()
                    .into_iter()
                    .filter(|v| v.needs_attention()),
            );
        }
        let shown = self.ivars().terminal_view.borrow().clone();
        let start = shown
            .and_then(|s| marked.iter().position(|v| is_same_object(&**v, &*s)))
            .map_or(0, |i| i + 1);
        if let Some(view) = marked.get(start % marked.len().max(1)).cloned() {
            reveal(&view);
            if let Some(window) = view.window() {
                window.makeFirstResponder(Some(&*view));
            }
        } else {
            objc2_app_kit::NSBeep();
        }
    }

    /// Whether a terminal of space `space_id` is marked.
    pub(crate) fn space_terminals_need_attention(&self, space_id: &SpaceId) -> bool {
        self.ivars()
            .space_terminals
            .borrow()
            .get(space_id)
            .is_some_and(|e| e.views.iter().any(|v| v.needs_attention()))
    }
}

/// Whether any window has a marked terminal.
pub(crate) fn any() -> bool {
    all_controllers()
        .iter()
        .any(|c| c.reachable_terminals().iter().any(|v| v.needs_attention()))
}
