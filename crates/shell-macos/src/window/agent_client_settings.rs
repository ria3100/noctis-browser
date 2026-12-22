// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! External agent connections in the agent settings pane: the default space, a Register button
//! for each client's config (a "…" menu once registered), followed by approved programs (one row
//! per space) and revoke buttons.
//!
//! Registering first shows the file and what is added. When the file can't be changed (e.g. JSON
//! with comments), the addition is shown to copy and add by hand.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSFont, NSPasteboard, NSPasteboardTypeString,
    NSPopUpButton, NSTextField, NSView, NSWorkspace,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSURL};

use super::WindowController;
use super::settings_window::{Pane, Row, Section};
use crate::agent::client_config::{self, Client};
use crate::agent::clients;
use crate::cocoa::TargetAction as _;

/// Width of the text showing what registering adds.
const SNIPPET_WIDTH: f64 = 420.0;

/// Redraws any open agent settings pane.
pub(crate) fn refresh() {
    for controller in super::all_controllers() {
        controller.refresh_settings_pane(Pane::Agent);
    }
}

impl WindowController {
    pub(super) fn agent_client_settings_section(&self) -> Section {
        let bridge = crate::agent::bridge_path();
        let mut rows = vec![Row {
            title: tr!("agent-clients-allow-connections"),
            description: Some(tr!("agent-clients-allow-connections-description")),
            control: self.settings_switch(
                super::settings::agent_connections_allowed(),
                sel!(agentConnectionsChanged:),
            ),
        }];
        let spaces = crate::space::all();
        let labels: Vec<String> = spaces.iter().map(crate::space::space_label).collect();
        let names: Vec<(&str, isize)> = labels.iter().map(|l| (l.as_str(), 0)).collect();
        let default_space = clients::default_space();
        let selected = spaces
            .iter()
            .position(|s| s.id == default_space)
            .unwrap_or(0);
        rows.push(Row {
            title: tr!("agent-clients-default-space"),
            description: Some(tr!("agent-clients-default-space-description")),
            control: self.settings_popup(&names, selected, sel!(agentDefaultSpaceChanged:)),
        });
        rows.extend(Client::ALL.iter().enumerate().map(|(index, client)| {
            let registered = client_config::registered(*client);
            let (description, title, action) = match &registered {
                Some(path) if Some(path) == bridge.as_ref() => {
                    return Row {
                        title: client.title().into(),
                        description: Some(tr!(
                            "agent-clients-registered",
                            file = client.location()
                        )),
                        control: self.registered_client_menu(index),
                    };
                }
                Some(_) => (
                    tr!(
                        "agent-clients-registered-elsewhere",
                        file = client.location()
                    ),
                    tr!("agent-clients-reregister"),
                    sel!(registerAgentClient:),
                ),
                None => (
                    tr!("agent-clients-not-registered", file = client.location()),
                    tr!("agent-clients-register"),
                    sel!(registerAgentClient:),
                ),
            };
            Row {
                title: client.title().into(),
                description: Some(description),
                control: self.tagged_button(&title, action, index),
            }
        }));
        for (index, approved) in clients::approved().iter().enumerate() {
            let space = spaces.iter().find(|s| s.id == approved.space).map_or_else(
                || tr!("agent-clients-unknown-space"),
                crate::space::space_label,
            );
            rows.push(Row {
                title: tr!(
                    "agent-clients-approved",
                    name = approved.name.as_str(),
                    space = space
                ),
                description: Some(approved.path.clone()),
                control: self.tagged_button(
                    &tr!("agent-clients-revoke"),
                    sel!(revokeAgentClient:),
                    index,
                ),
            });
        }
        Section::new("clients", Some(tr!("agent-clients")), rows)
    }

    /// The "…" menu of a registered client; items carry `index` in their tags.
    fn registered_client_menu(&self, index: usize) -> Retained<NSView> {
        let mtm = self.mtm();
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
            true,
        );
        // In a pull-down menu the first item is the button title.
        popup.addItemWithTitle(&NSString::from_str("…"));
        for (title, action) in [
            (
                tr!("agent-clients-show-content"),
                sel!(showAgentClientContent:),
            ),
            (
                tr!("agent-clients-show-in-finder"),
                sel!(revealAgentClientConfig:),
            ),
            (
                tr!("agent-clients-unregister"),
                sel!(unregisterAgentClient:),
            ),
        ] {
            popup.addItemWithTitle(&NSString::from_str(&title));
            if let Some(item) = popup.lastItem() {
                item.setTag(isize::try_from(index).unwrap_or(0));
                item.set_target_action(self, action);
            }
        }
        popup.setToolTip(Some(&NSString::from_str(&tr!("agent-clients-more"))));
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }

    /// Text button carrying `index` in its tag.
    fn tagged_button(&self, title: &str, action: Sel, index: usize) -> Retained<NSView> {
        let button = crate::cocoa::button(self.mtm(), title, self, action);
        button.setTag(isize::try_from(index).unwrap_or(0));
        Retained::into_super(Retained::into_super(button))
    }

    /// Register: shows the file and what is added, and registers if confirmed.
    pub(super) fn confirm_register_agent_client(&self, index: isize) {
        let Some(client) = client_at(index) else {
            return;
        };
        let Some(bridge) = crate::agent::bridge_path() else {
            self.change_agent_client(index, true);
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&tr!(
            "agent-clients-confirm-title",
            client = client.title()
        )));
        alert.setInformativeText(&NSString::from_str(&if client == Client::ClaudeCode {
            tr!("agent-clients-confirm-command")
        } else {
            tr!("agent-clients-confirm-file", file = client.location())
        }));
        alert.setAccessoryView(Some(&snippet_view(self, &client.snippet(&bridge))));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-clients-register")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-cancel")));
        let this = objc2::Message::retain(self);
        self.present_alert_sheet(&alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                this.change_agent_client(index, true);
            }
        });
    }

    /// Shows what registering added, with a Copy button.
    pub(super) fn show_agent_client_content(&self, index: isize) {
        let (Some(client), Some(bridge)) = (client_at(index), crate::agent::bridge_path()) else {
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&tr!(
            "agent-clients-content-title",
            client = client.title()
        )));
        alert.setInformativeText(&NSString::from_str(&client_config_location(client)));
        self.present_snippet(&alert, client.snippet(&bridge));
    }

    pub(super) fn reveal_agent_client_config(index: isize) {
        let Some(path) = client_at(index).and_then(Client::path) else {
            return;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    }

    /// An alert showing `snippet` with Copy and Close buttons.
    fn present_snippet(&self, alert: &NSAlert, snippet: String) {
        alert.setAccessoryView(Some(&snippet_view(self, &snippet)));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-clients-copy")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-clients-close")));
        self.present_alert_sheet(alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                let pasteboard = NSPasteboard::generalPasteboard();
                pasteboard.clearContents();
                // SAFETY: Reads an AppKit-defined constant.
                pasteboard.setString_forType(&NSString::from_str(&snippet), unsafe {
                    NSPasteboardTypeString
                });
            }
        });
    }

    pub(super) fn change_agent_client(&self, index: isize, register: bool) {
        let Some(client) = client_at(index) else {
            return;
        };
        let result = if register {
            client_config::register(client)
        } else {
            client_config::unregister(client)
        };
        refresh();
        if let Err(error) = result {
            let alert = NSAlert::new(self.mtm());
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.setMessageText(&NSString::from_str(&tr!(
                "agent-clients-change-failed",
                client = client.title()
            )));
            let bridge = crate::agent::bridge_path().filter(|_| register);
            let Some(bridge) = bridge else {
                alert.setInformativeText(&NSString::from_str(&error));
                self.present_alert_sheet(&alert, |_| {});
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
            alert.setInformativeText(&NSString::from_str(&format!("{error}\n\n{manual}")));
            self.present_snippet(&alert, client.snippet(&bridge));
        } else if register {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(&tr!(
                "agent-clients-registered-title",
                client = client.title()
            )));
            alert.setInformativeText(&NSString::from_str(&tr!(
                "agent-clients-registered-message",
                client = client.title()
            )));
            self.present_alert_sheet(&alert, |_| {});
        }
    }

    pub(super) fn revoke_agent_client(&self, index: isize) {
        let Some(approved) = usize::try_from(index)
            .ok()
            .and_then(|i| clients::approved().get(i).cloned())
        else {
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&tr!(
            "agent-clients-revoke-title",
            name = approved.name.as_str()
        )));
        alert.setInformativeText(&NSString::from_str(&tr!("agent-clients-revoke-message")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-clients-revoke")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-cancel")));
        self.present_alert_sheet(&alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                clients::revoke(&approved.key, &approved.space);
                refresh();
            }
        });
    }
}

fn client_at(index: isize) -> Option<Client> {
    usize::try_from(index)
        .ok()
        .and_then(|i| Client::ALL.get(i).copied())
}

/// The config file's full path, or its short form if HOME is unknown.
fn client_config_location(client: Client) -> String {
    client
        .path()
        .map_or_else(|| client.location(), |p| p.display().to_string())
}

/// Selectable monospaced text.
fn snippet_view(controller: &WindowController, text: &str) -> Retained<NSView> {
    let field = NSTextField::wrappingLabelWithString(&NSString::from_str(text), controller.mtm());
    field.setSelectable(true);
    field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        NSFont::smallSystemFontSize(),
        0.0,
    )));
    field.setPreferredMaxLayoutWidth(SNIPPET_WIDTH);
    let height = field
        .sizeThatFits(NSSize::new(SNIPPET_WIDTH, f64::MAX))
        .height;
    field.setFrame(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(SNIPPET_WIDTH, height),
    ));
    Retained::into_super(Retained::into_super(field))
}
