// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! External agent connections in the agent settings pane: the space for external agents, the
//! `NOCTIS_CONNECT_SPACE` line to copy for another space, a Register button
//! for each client's config (a "…" menu once registered), followed by approved programs (one row
//! per space) and revoke buttons.
//!
//! Registering first shows the file and what is added. When the file can't be changed (e.g. JSON
//! with comments), the addition is shown to copy and add by hand.

use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString, NSWorkspace};
use objc2_foundation::{NSArray, NSString, NSURL};

use super::WindowController;
use super::settings_window::Pane;
use crate::agent::client_config::{self, Client};
use crate::agent::clients;

/// Redraws any open agent settings pane.
pub(crate) fn refresh() {
    for controller in super::all_controllers() {
        controller.refresh_settings_pane(Pane::Agent);
    }
}

impl WindowController {
    /// Register: shows the file and what is added, and registers if confirmed.
    pub(super) fn confirm_register_agent_client(&self, client: Client) {
        let Some(bridge) = crate::agent::bridge_path() else {
            self.change_agent_client(client, true);
            return;
        };
        let confirmation = register_confirmation(client, &client.snippet(&bridge));
        let this = objc2::Message::retain(self);
        self.confirm(&confirmation, move |reply| {
            if reply.confirmed {
                this.change_agent_client(client, true);
            }
        });
    }

    /// Shows what registering added, with a Copy button.
    pub(super) fn show_agent_client_content(&self, client: Client) {
        let Some(bridge) = crate::agent::bridge_path() else {
            return;
        };
        let title = tr!("agent-clients-content-title", client = client.title());
        self.present_snippet(
            title,
            client_config_location(client),
            client.snippet(&bridge),
        );
    }

    pub(super) fn reveal_agent_client_config(client: Client) {
        let Some(path) = client.path() else {
            return;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    }

    /// A sheet showing `snippet`, with Copy (Return) and Close (Esc).
    fn present_snippet(&self, title: String, message: String, snippet: String) {
        let confirmation = crate::sheet::Confirmation::new(
            crate::sheet::Kind::Plain,
            title,
            tr!("agent-clients-copy"),
            tr!("agent-clients-close"),
        )
        .message(message)
        .code(vec![snippet.clone()]);
        self.confirm(&confirmation, move |reply| {
            if reply.confirmed {
                let pasteboard = NSPasteboard::generalPasteboard();
                pasteboard.clearContents();
                // SAFETY: Reads an AppKit-defined constant.
                pasteboard.setString_forType(&NSString::from_str(&snippet), unsafe {
                    NSPasteboardTypeString
                });
            }
        });
    }

    pub(super) fn change_agent_client(&self, client: Client, register: bool) {
        // A test build leaves the user's agent configuration alone.
        if crate::profile::is_test_build() {
            return;
        }
        let result = if register {
            client_config::register(client)
        } else {
            client_config::unregister(client)
        };
        refresh();
        if let Err(error) = result {
            let title = tr!("agent-clients-change-failed", client = client.title());
            let bridge = crate::agent::bridge_path().filter(|_| register);
            let Some(bridge) = bridge else {
                self.notify(&title, &error);
                return;
            };
            let manual = if client == Client::ClaudeCode {
                tr!("agent-clients-manual-command", client = client.title())
            } else {
                tr!(
                    "agent-clients-manual-file",
                    file = client.location(),
                    client = client.title()
                )
            };
            self.present_snippet(
                title,
                format!("{error}\n\n{manual}"),
                client.snippet(&bridge),
            );
        } else if register {
            self.notify(
                &tr!("agent-clients-registered-title", client = client.title()),
                &tr!("agent-clients-registered-message", client = client.title()),
            );
        }
    }

    /// Asks before revoking the approval of agent `key` for space `space`.
    pub(super) fn revoke_agent_client(&self, key: &str, space: &str) {
        let Some(approved) = clients::approved()
            .into_iter()
            .find(|a| a.key == key && a.space.as_str() == space)
        else {
            return;
        };
        self.confirm(&revoke_confirmation(&approved.name), move |reply| {
            if reply.confirmed {
                clients::revoke(&approved.key, &approved.space);
                refresh();
            }
        });
    }
}

/// The config file's full path, or its short form if HOME is unknown.
fn client_config_location(client: Client) -> String {
    client
        .path()
        .map_or_else(|| client.location(), |p| p.display().to_string())
}

/// Selectable monospaced text.
/// Registering with `client`: where it is added and the `snippet` added; Return registers.
fn register_confirmation(client: Client, snippet: &str) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Plain,
        tr!("agent-clients-confirm-title", client = client.title()),
        tr!("agent-clients-register"),
        tr!("agent-cancel"),
    )
    .message(if client == Client::ClaudeCode {
        tr!("agent-clients-confirm-command")
    } else {
        tr!("agent-clients-confirm-file", file = client.location())
    })
    .code(vec![snippet.to_owned()])
}

/// Taking back an external agent's approval.
fn revoke_confirmation(name: &str) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("agent-clients-revoke-title", name = name),
        tr!("agent-clients-revoke"),
        tr!("agent-cancel"),
    )
    .message(tr!("agent-clients-revoke-message"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn registering_shows_where_and_what_is_added_and_return_registers() {
        let c = super::register_confirmation(super::Client::ClaudeCode, "{\"noctis\": {}}");
        assert_eq!(c.kind, crate::sheet::Kind::Plain);
        assert!(c.code);
        assert_eq!(c.lines, vec!["{\"noctis\": {}}".to_owned()]);
    }

    #[test]
    fn revoking_an_agent_names_the_program() {
        let c = super::revoke_confirmation("node");
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert!(c.title.contains("node"), "{}", c.title);
    }
}
