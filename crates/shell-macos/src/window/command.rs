// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Typed commands: menu items and buttons carry a `Command` as JSON and send `performCommand:`,
//! which runs it with `WindowController::perform`, the one place each command is carried out.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSControl, NSMenuItem};
use objc2_foundation::NSString;

use crate::agent::client_config::Client;
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
pub(crate) use crate::swift_ui::contract::Command;

use super::WindowController;

fn encode(command: &Command) -> Retained<NSString> {
    NSString::from_str(&serde_json::to_string(command).unwrap_or_default())
}

fn decode(object: Option<Retained<AnyObject>>) -> Option<Command> {
    let text = object?.downcast::<NSString>().ok()?;
    serde_json::from_str(&text.to_string()).ok()
}

/// A menu item that runs `command` in `target`'s window.
pub(crate) fn command_item(
    mtm: MainThreadMarker,
    title: &str,
    target: &WindowController,
    command: &Command,
) -> Retained<NSMenuItem> {
    let item = menu_item(mtm, title, None, "");
    set_item_command(&item, target, command);
    item
}

pub(crate) fn set_item_command(item: &NSMenuItem, target: &WindowController, command: &Command) {
    item.set_target_action(target, sel!(performCommand:));
    set_represented_object(item, &encode(command));
}

/// For the menu bar: the item has no target, so the front window runs `command`.
pub(crate) fn set_menu_bar_command(item: &NSMenuItem, command: &Command) {
    // SAFETY: performCommand: takes the sender and is answered through the responder chain.
    unsafe { item.setAction(Some(sel!(performCommand:))) };
    set_represented_object(item, &encode(command));
}

/// Makes `control` (a button) run `command` in `target`'s window.
pub(crate) fn set_control_command(
    control: &NSControl,
    target: &WindowController,
    command: &Command,
) {
    control.set_target_action(target, sel!(performCommand:));
    if let Some(cell) = control.cell() {
        // SAFETY: AppKit only retains a cell's representedObject; `command_of` checks its type.
        unsafe { cell.setRepresentedObject(Some(&encode(command))) };
    }
}

/// The command a menu item or control carries.
pub(crate) fn command_of(sender: &AnyObject) -> Option<Command> {
    if let Some(item) = sender.downcast_ref::<NSMenuItem>() {
        return decode(item.representedObject());
    }
    decode(
        sender
            .downcast_ref::<NSControl>()?
            .cell()?
            .representedObject(),
    )
}

pub(crate) fn client_key(client: Client) -> String {
    format!("{client:?}")
}

fn client(key: &str) -> Option<Client> {
    Client::ALL.into_iter().find(|c| client_key(*c) == key)
}

/// Whether `command` may run in a private window. Settings are shared by all windows; what
/// starts agents or terminals, or reads the user's spaces, is not available there.
fn allowed_in_private(command: &Command) -> bool {
    match command {
        Command::CloseTerminal { .. }
        | Command::ReopenClosedTerminal { .. }
        | Command::RunRecipe { .. } => false,
        Command::EditRecipe { .. }
        | Command::DeleteRecipe { .. }
        | Command::EditQuickPrompt { .. }
        | Command::DeleteQuickPrompt { .. }
        | Command::MoveQuickPrompt { .. }
        | Command::RegisterAgentClient { .. }
        | Command::UnregisterAgentClient { .. }
        | Command::ShowAgentClientContent { .. }
        | Command::RevealAgentClientConfig { .. }
        | Command::RevokeAgentClient { .. }
        | Command::ResetSiteZoom { .. } => true,
    }
}

impl WindowController {
    /// The one entry for commands from menus, buttons, the palette and Swift screens; does
    /// nothing when `command_enabled` says no.
    pub(crate) fn perform(&self, command: Command) {
        if !self.command_enabled(&command) {
            return;
        }
        match command {
            Command::CloseTerminal { terminal } => self.close_terminal_by_id(terminal),
            Command::ReopenClosedTerminal { closed } => self.reopen_closed_terminal(closed),
            Command::RunRecipe { recipe } => self.run_recipe(&recipe),
            Command::EditRecipe { recipe } => self.edit_recipe(&recipe),
            Command::DeleteRecipe { recipe } => self.confirm_delete_recipe(&recipe),
            Command::EditQuickPrompt { prompt } => self.edit_agent_prompt(&prompt),
            Command::DeleteQuickPrompt { prompt } => self.confirm_delete_agent_prompt(&prompt),
            Command::MoveQuickPrompt { prompt, up } => {
                super::agent_prompt_settings::move_prompt(&prompt, up);
            }
            Command::RegisterAgentClient { client: key } => {
                if let Some(client) = client(&key) {
                    self.confirm_register_agent_client(client);
                }
            }
            Command::UnregisterAgentClient { client: key } => {
                if let Some(client) = client(&key) {
                    self.change_agent_client(client, false);
                }
            }
            Command::ShowAgentClientContent { client: key } => {
                if let Some(client) = client(&key) {
                    self.show_agent_client_content(client);
                }
            }
            Command::RevealAgentClientConfig { client: key } => {
                if let Some(client) = client(&key) {
                    Self::reveal_agent_client_config(client);
                }
            }
            Command::RevokeAgentClient { client, space } => {
                self.revoke_agent_client(&client, &space);
            }
            Command::ResetSiteZoom { host } => super::site_zoom::reset_site(&host),
        }
    }

    /// Whether `command` can run in this window; menu items for it are enabled only then.
    pub(crate) fn command_enabled(&self, command: &Command) -> bool {
        !self.is_private() || allowed_in_private(command)
    }
}

#[cfg(test)]
mod tests {
    use super::{Client, Command, allowed_in_private, client, client_key};

    #[test]
    fn private_windows_allow_settings_but_not_agents_or_terminals() {
        let id = || "x".to_owned();
        let not_private = [
            Command::CloseTerminal { terminal: 1 },
            Command::ReopenClosedTerminal { closed: 1 },
            Command::RunRecipe { recipe: id() },
        ];
        let private = [
            Command::EditRecipe { recipe: id() },
            Command::DeleteRecipe { recipe: id() },
            Command::EditQuickPrompt { prompt: id() },
            Command::DeleteQuickPrompt { prompt: id() },
            Command::MoveQuickPrompt {
                prompt: id(),
                up: true,
            },
            Command::RegisterAgentClient { client: id() },
            Command::UnregisterAgentClient { client: id() },
            Command::ShowAgentClientContent { client: id() },
            Command::RevealAgentClientConfig { client: id() },
            Command::RevokeAgentClient {
                client: id(),
                space: id(),
            },
            Command::ResetSiteZoom { host: id() },
        ];
        assert!(not_private.iter().all(|c| !allowed_in_private(c)));
        assert!(private.iter().all(allowed_in_private));
    }

    #[test]
    fn commands_name_their_targets_in_json() {
        let command = Command::RevokeAgentClient {
            client: "k".into(),
            space: "s".into(),
        };
        let json = serde_json::to_string(&command).unwrap();
        assert_eq!(
            json,
            r#"{"type":"revokeAgentClient","client":"k","space":"s"}"#
        );
        assert_eq!(serde_json::from_str::<Command>(&json).unwrap(), command);
    }

    #[test]
    fn every_client_has_its_own_key() {
        for c in Client::ALL {
            assert_eq!(client(&client_key(c)), Some(c));
        }
    }
}
