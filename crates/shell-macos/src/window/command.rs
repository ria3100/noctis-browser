// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Typed commands: menu items and buttons carry a `Command` as JSON and send `performCommand:`,
//! which runs it with `WindowController::perform`, the one place each command is carried out.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSControl, NSMenuItem};
use objc2_foundation::NSString;

use crate::agent::client_config::Client;
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
pub(crate) use crate::swift_ui::contract::Command;

use super::WindowController;
use crate::space::{self, Direction, Space, SpaceId};

fn direction(next: bool) -> Direction {
    if next {
        Direction::Next
    } else {
        Direction::Previous
    }
}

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

pub(crate) fn client(key: &str) -> Option<Client> {
    Client::ALL.into_iter().find(|c| client_key(*c) == key)
}

/// Whether `command` may run in a private window. Settings are shared by all windows; what
/// starts agents or terminals, or reads the user's spaces, is not available there.
fn allowed_in_private(command: &Command) -> bool {
    match command {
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
        | Command::ResetSiteZoom { .. }
        | Command::NewTab
        | Command::ShowRecipeSettings
        // A window's extensions are those of its own data; the actions check that list.
        | Command::PerformExtensionAction { .. }
        | Command::ToggleExtensionPinned { .. }
        | Command::AllowExtensionOnSite { .. } => true,
        Command::CloseTerminal { .. }
        | Command::ReopenClosedTerminal { .. }
        // Private windows keep no closed tabs or windows of their own in the menu.
        | Command::ReopenClosedTab { .. }
        | Command::ReopenClosedWindow { .. }
        | Command::RunRecipe { .. }
        // Private windows have no spaces.
        | Command::NewSpace { .. }
        | Command::SwitchToSpace { .. }
        | Command::SelectAdjacentSpace { .. }
        | Command::NewTabInSpace { .. }
        | Command::NewFolderInSpace { .. }
        | Command::EditSpace { .. }
        | Command::DeleteSpace { .. }
        | Command::ShowWorkingFolder { .. }
        | Command::MoveSpace { .. }
        | Command::ToggleAllSpaces { .. }
        | Command::EditProfile { .. }
        | Command::DeleteProfile { .. } => false,
    }
}

/// How a menu item for a command shows: whether it is enabled, and its checkmark if it has one.
pub(crate) struct CommandState {
    pub(crate) enabled: bool,
    pub(crate) checked: Option<bool>,
}

impl CommandState {
    fn enabled(enabled: bool) -> Self {
        Self {
            enabled,
            checked: None,
        }
    }
}

impl WindowController {
    /// The one entry for commands from menus, buttons, the palette and Swift screens; does
    /// nothing when `command_enabled` says no.
    #[expect(clippy::too_many_lines, reason = "one arm per command")]
    pub(crate) fn perform(&self, command: Command) {
        if !self.command_enabled(&command) {
            return;
        }
        match command {
            Command::CloseTerminal { terminal } => self.close_terminal_by_id(terminal),
            Command::ReopenClosedTerminal { closed } => self.reopen_closed_terminal(closed),
            Command::ReopenClosedTab { closed } => self.reopen_closed_tab_by_id(closed),
            Command::ReopenClosedWindow { closed } => {
                super::recently_closed::reopen_window(self.mtm(), closed);
            }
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
            Command::NewTab => {
                // Brings this window to the front even if another one (History) is in front.
                if let Some(window) = self.ivars().window.get() {
                    window.makeKeyAndOrderFront(None);
                }
                self.open_blank_tab();
                self.select_address_bar();
            }
            Command::ShowRecipeSettings => {
                self.open_settings_at(super::settings_window::Pane::Agent, Some("recipes"));
            }
            Command::PerformExtensionAction { id } => {
                self.perform_extension_action(&id);
            }
            Command::ToggleExtensionPinned { id } => {
                WindowController::toggle_extension_pinned(&id);
            }
            Command::AllowExtensionOnSite { id, host } => {
                self.allow_extension_on_site(&id, &host);
            }
            Command::NewSpace { space } => {
                let profile = space
                    .as_ref()
                    .and_then(|_| self.named_space(space.as_ref()));
                self.present_new_space(profile.map(|s| s.profile));
            }
            Command::SwitchToSpace { space } => {
                if let Some(space) = space::get(&SpaceId::new(space)) {
                    self.switch_space_with_slide(&space.id);
                }
            }
            Command::SelectAdjacentSpace { next } => self.step_space(direction(next)),
            Command::NewTabInSpace { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.new_tab_in_space(&space);
                }
            }
            Command::NewFolderInSpace { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.new_folder(space.id, None);
                }
            }
            Command::EditSpace { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.present_edit_space(&space);
                }
            }
            Command::DeleteSpace { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.confirm_delete_space(&space);
                }
            }
            Command::ShowWorkingFolder { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.show_working_folder_of(&space.id);
                }
            }
            Command::MoveSpace { space, up } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    super::space_order::move_space_by(&space.id, direction(!up));
                }
            }
            Command::ToggleAllSpaces { space } => {
                if let Some(space) = self.all_spaces_target(space.as_ref()) {
                    self.toggle_sidebar_mode(&space);
                }
            }
            Command::EditProfile { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.present_edit_profile(&space.profile);
                }
            }
            Command::DeleteProfile { space } => {
                if let Some(space) = self.named_space(space.as_ref()) {
                    self.confirm_delete_profile(&space.profile);
                }
            }
        }
    }

    /// Whether `command` can run in this window; menu items for it are enabled only then.
    pub(crate) fn command_enabled(&self, command: &Command) -> bool {
        self.command_state(command).enabled
    }

    pub(crate) fn command_state(&self, command: &Command) -> CommandState {
        if self.is_private() && !allowed_in_private(command) {
            return CommandState::enabled(false);
        }
        match command {
            Command::SwitchToSpace { space } => CommandState {
                enabled: space::get(&SpaceId::new(space.clone())).is_some(),
                checked: Some(self.current_space().is_some_and(|c| c.as_str() == space)),
            },
            Command::SelectAdjacentSpace { next } => {
                CommandState::enabled(self.space_step_target(direction(*next)).is_some())
            }
            Command::MoveSpace { space, up } => CommandState::enabled(
                self.named_space(space.as_ref())
                    .is_some_and(|s| super::space_order::can_move(&s.id, direction(!*up))),
            ),
            Command::ToggleAllSpaces { space } => {
                let target = self.all_spaces_target(space.as_ref());
                let checked = match space {
                    None => self.shows_all_spaces(),
                    Some(_) => target
                        .as_ref()
                        .is_some_and(|s| space::sidebar_mode(s) == space::SidebarMode::AllSpaces),
                };
                CommandState {
                    enabled: target.as_ref().is_some_and(space::can_show_all),
                    checked: Some(checked),
                }
            }
            Command::DeleteProfile { .. } => CommandState::enabled(space::has_several_profiles()),
            // A test build leaves the user's agent configuration alone.
            Command::RegisterAgentClient { .. } | Command::UnregisterAgentClient { .. } => {
                CommandState::enabled(!crate::profile::is_test_build())
            }
            _ => CommandState::enabled(true),
        }
    }

    /// Enables and checks a menu item carrying a command.
    pub(crate) fn validate_command_item(&self, item: &NSMenuItem) -> bool {
        let Some(command) = command_of(item) else {
            return false;
        };
        let state = self.command_state(&command);
        if let Some(checked) = state.checked {
            item.setState(if checked {
                objc2_app_kit::NSControlStateValueOn
            } else {
                objc2_app_kit::NSControlStateValueOff
            });
        }
        state.enabled
    }

    /// The space a command names, or the window's space (the one the menu bar acts on).
    fn named_space(&self, space: Option<&String>) -> Option<Space> {
        match space {
            Some(id) => space::get(&SpaceId::new(id.clone())),
            None => space::get(&self.library_space()),
        }
    }

    /// Show All Spaces acts on the shown space's profile when no space is named.
    fn all_spaces_target(&self, space: Option<&String>) -> Option<SpaceId> {
        match space {
            Some(id) => space::get(&SpaceId::new(id.clone())).map(|s| s.id),
            None => self.current_space(),
        }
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
            Command::ReopenClosedTab { closed: 1 },
            Command::ReopenClosedWindow { closed: 1 },
            Command::RunRecipe { recipe: id() },
            Command::NewSpace { space: None },
            Command::SwitchToSpace { space: id() },
            Command::SelectAdjacentSpace { next: true },
            Command::NewTabInSpace { space: None },
            Command::NewFolderInSpace { space: None },
            Command::EditSpace { space: None },
            Command::DeleteSpace { space: None },
            Command::ShowWorkingFolder { space: None },
            Command::MoveSpace {
                space: None,
                up: true,
            },
            Command::ToggleAllSpaces { space: None },
            Command::EditProfile { space: None },
            Command::DeleteProfile { space: None },
        ];
        let private = [
            Command::PerformExtensionAction { id: id() },
            Command::ToggleExtensionPinned { id: id() },
            Command::AllowExtensionOnSite {
                id: id(),
                host: id(),
            },
            Command::NewTab,
            Command::ShowRecipeSettings,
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
