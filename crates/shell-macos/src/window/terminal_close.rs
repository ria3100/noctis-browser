// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Confirmation before closing a terminal, tab, window or the app while a program other than the
//! shell runs in a terminal.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle};
use objc2_foundation::NSString;

use super::{TabId, WindowController};
use crate::terminal::TerminalView;

#[derive(Clone, Copy)]
enum Closing {
    Terminal,
    Tab,
    Tabs,
    Window,
}

impl WindowController {
    /// Every terminal of this window: tab terminals and space terminals.
    pub(crate) fn terminals(&self) -> Vec<Retained<TerminalView>> {
        let ivars = self.ivars();
        let mut views: Vec<_> = ivars
            .tabs
            .borrow()
            .iter()
            .filter_map(|t| t.terminal.clone())
            .collect();
        for entry in ivars.space_terminals.borrow().values() {
            views.extend(entry.views.iter().cloned());
        }
        views
    }

    /// Terminals the user can reveal: tab terminals only while "Use terminal" is on.
    pub(crate) fn reachable_terminals(&self) -> Vec<Retained<TerminalView>> {
        if super::settings::terminal_enabled() {
            return self.terminals();
        }
        self.ivars()
            .space_terminals
            .borrow()
            .values()
            .flat_map(|entry| entry.views.iter().cloned())
            .collect()
    }

    /// Terminals of this window running a program other than the shell.
    pub(crate) fn running_terminal_count(&self) -> usize {
        self.terminals()
            .iter()
            .filter(|v| v.is_running_program())
            .count()
    }

    fn ask_close(&self, closing: Closing, count: usize, on_confirm: impl Fn(&Self) + 'static) {
        let (title, confirm) = match closing {
            Closing::Terminal => (
                tr!("terminal-close-running-title-terminal"),
                tr!("terminal-close"),
            ),
            Closing::Tab => (
                tr!("terminal-close-running-title-tab"),
                tr!("terminal-close-tab"),
            ),
            Closing::Tabs => (
                tr!("terminal-close-running-title-tabs"),
                tr!("terminal-close-tabs"),
            ),
            Closing::Window => (
                tr!("terminal-close-running-title-window"),
                tr!("terminal-close-window"),
            ),
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(&tr!(
            "terminal-close-running-message",
            count = count
        )));
        let close = alert.addButtonWithTitle(&NSString::from_str(&confirm));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("terminal-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &close, &cancel);
        let this = self.retain();
        self.present_alert_sheet(&alert, move |response| {
            let _ = &escape;
            if response == NSAlertFirstButtonReturn {
                on_confirm(&this);
            }
        });
    }

    /// Closes tab `id` from a user, page or extension action, asking first if its terminal runs a
    /// program.
    pub(crate) fn close_tab_confirming(&self, id: TabId) {
        if self.tab_runs_program(id) {
            self.ask_close(Closing::Tab, 1, move |this| this.close_tab_by_id(id));
        } else {
            self.close_tab_by_id(id);
        }
    }

    /// Whether tab `id`'s terminal runs a program other than the shell.
    pub(crate) fn tab_runs_program(&self, id: TabId) -> bool {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.terminal.clone())
            .is_some_and(|v| v.is_running_program())
    }

    /// Closes tabs `ids` together, asking first if any of their terminals runs a program.
    pub(crate) fn close_tabs_confirming(&self, ids: Vec<TabId>) {
        let count = ids.iter().filter(|id| self.tab_runs_program(**id)).count();
        let close = move |this: &Self| {
            for id in &ids {
                this.close_tab_by_id(*id);
            }
        };
        if count > 0 {
            self.ask_close(Closing::Tabs, count, close);
        } else {
            close(self);
        }
    }

    /// Strip "Close Terminal", asking first if the terminal runs a program.
    pub(crate) fn close_space_terminal_confirming(&self, index: usize) {
        let Some(view) = self.space_terminal_at(index) else {
            return;
        };
        if view.is_running_program() {
            self.ask_close(Closing::Terminal, 1, move |this| {
                this.close_space_terminal(&view);
            });
        } else {
            self.close_space_terminal(&view);
        }
    }

    /// For windowShouldClose: returns whether to close now; otherwise asks and closes on confirm.
    pub(crate) fn window_may_close(&self) -> bool {
        let count = self.running_terminal_count();
        if count == 0 {
            return true;
        }
        self.ask_close(Closing::Window, count, |this| {
            if let Some(window) = this.ivars().window.get() {
                window.close();
            }
        });
        false
    }
}

/// For applicationShouldTerminate: asks once for all windows; returns whether to quit.
pub(crate) fn app_may_quit(mtm: MainThreadMarker) -> bool {
    let count: usize = super::all_controllers()
        .iter()
        .map(|c| c.running_terminal_count())
        .sum();
    if count == 0 {
        return true;
    }
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&tr!(
        "terminal-close-running-title-quit"
    )));
    alert.setInformativeText(&NSString::from_str(&tr!(
        "terminal-close-running-message",
        count = count
    )));
    let quit = alert.addButtonWithTitle(&NSString::from_str(&tr!("terminal-quit")));
    let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("terminal-cancel")));
    let _escape = crate::ui::cancel_by_default(&alert, &quit, &cancel);
    alert.runModal() == NSAlertFirstButtonReturn
}
