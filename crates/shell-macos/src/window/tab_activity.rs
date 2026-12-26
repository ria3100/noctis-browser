// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What the marks in the sidebar show: a tab is busy while an agent operates it or its agent chat
//! is replying, and a space while one of its terminals reports progress (OSC 9;4).

use super::{Tab, WindowController};
use crate::agent;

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

pub(super) fn tab_busy(tab: &Tab) -> bool {
    tab.agent_operated
        || tab
            .chat_session
            .as_deref()
            .and_then(agent::session_for_key)
            .is_some_and(agent::is_busy)
}

impl WindowController {
    /// Syncs every busy mark in the sidebar with current activity.
    pub(crate) fn refresh_busy_dots(&self) {
        self.refresh_space_strip_marks();
        self.refresh_terminal_strip();
        crate::sleep_guard::refresh();
    }
}
