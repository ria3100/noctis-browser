// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The terminal strip's items drawn in Swift. The terminals and what a press does stay in Rust,
//! which looks the terminal up by ID when the press arrives.

use objc2::rc::Weak;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, msg_send};
use objc2_app_kit::{NSLayoutConstraint, NSView};
use objc2_foundation::NSArray;

use crate::swift_ui::contract::{
    Action, TerminalStripAction, TerminalStripItem, TerminalStripSnapshot,
};
use crate::window::WindowController;
use crate::window::command::Command;

impl WindowController {
    /// Adds the strip to `panel`.
    pub(super) fn add_swift_terminal_strip(&self, panel: &NSView) {
        let controller = Weak::from_retained(&self.retain());
        let Some(swift) = crate::swift_ui::make_terminal_strip_view(
            &self.terminal_strip_snapshot(),
            move |action| {
                if let (Some(controller), Action::TerminalStrip { action }) =
                    (controller.load(), action)
                {
                    controller.perform_terminal_strip(&action);
                }
            },
        ) else {
            return;
        };
        let strip = NSView::new(self.mtm());
        panel.addSubview(&strip);
        strip.addSubview(&swift.view);
        let constraints = [
            swift
                .view
                .leadingAnchor()
                .constraintEqualToAnchor(&strip.leadingAnchor()),
            swift
                .view
                .trailingAnchor()
                .constraintEqualToAnchor(&strip.trailingAnchor()),
            swift
                .view
                .topAnchor()
                .constraintEqualToAnchor(&strip.topAnchor()),
            swift
                .view
                .bottomAnchor()
                .constraintEqualToAnchor(&strip.bottomAnchor()),
        ];
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&constraints));
        let _ = self.ivars().terminal_strip_swift.set(swift);
        let _ = self.ivars().terminal_strip.set(strip);
    }

    /// Redraws the items with the terminals, the shown one and their activity.
    pub(crate) fn refresh_terminal_strip(&self) {
        if let Some(swift) = self.ivars().terminal_strip_swift.get() {
            swift.update(&self.terminal_strip_snapshot());
        }
    }

    fn terminal_strip_snapshot(&self) -> TerminalStripSnapshot {
        TerminalStripSnapshot {
            items: self
                .strip_items()
                .into_iter()
                .map(|item| TerminalStripItem {
                    id: item.terminal,
                    title: item.title,
                    tooltip: item.tooltip,
                    selected: item.selected,
                    working: item.working,
                    attention: item.attention,
                })
                .collect(),
            can_add: self.terminal_space().is_some(),
        }
    }

    fn perform_terminal_strip(&self, action: &TerminalStripAction) {
        match *action {
            TerminalStripAction::Select { id } => {
                // The terminal may have closed, or the space changed, since it was drawn.
                if let Some(index) = self
                    .strip_items()
                    .iter()
                    .position(|item| item.terminal == id)
                {
                    self.select_terminal(index);
                }
            }
            TerminalStripAction::Close { id } => {
                self.perform(Command::CloseTerminal { terminal: id });
            }
            TerminalStripAction::New => {
                // SAFETY: The controller implements `newTerminal:`, which takes a sender.
                let _: () = unsafe { msg_send![self, newTerminal: None::<&AnyObject>] };
            }
        }
    }
}
