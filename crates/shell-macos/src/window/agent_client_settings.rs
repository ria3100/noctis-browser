// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! External agent connections in the agent settings pane: register/unregister buttons for
//! each client's config, followed by approved programs (with their space) and revoke buttons.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSView};
use objc2_foundation::NSString;

use super::WindowController;
use super::settings_window::{Pane, Row};
use crate::agent::client_config::{self, Client};
use crate::agent::clients;

/// Redraws any open agent settings pane.
pub(crate) fn refresh() {
    for controller in super::all_controllers() {
        controller.refresh_settings_pane(Pane::Agent);
    }
}

impl WindowController {
    pub(super) fn agent_client_settings_section(&self) -> (Option<String>, Vec<Row>) {
        let bridge = crate::agent::bridge_path();
        let mut rows = vec![Row {
            title: tr!("agent-clients-allow-connections"),
            description: Some(tr!("agent-clients-allow-connections-description")),
            control: self.settings_switch(
                super::settings::agent_connections_allowed(),
                sel!(agentConnectionsChanged:),
            ),
        }];
        rows.extend(Client::ALL.iter().enumerate().map(|(index, client)| {
            let registered = client_config::registered(*client);
            let (description, title, action) = match &registered {
                Some(path) if Some(path) == bridge.as_ref() => (
                    tr!("agent-clients-registered", file = client.location()),
                    tr!("agent-clients-unregister"),
                    sel!(unregisterAgentClient:),
                ),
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
        let spaces = crate::space::all();
        for (index, approved) in clients::approved().iter().enumerate() {
            let space = spaces
                .iter()
                .find(|s| s.id == approved.space)
                .map_or_else(|| tr!("agent-clients-unknown-space"), |s| s.name.clone());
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
        (Some(tr!("agent-clients")), rows)
    }

    /// Text button carrying `index` in its tag.
    fn tagged_button(&self, title: &str, action: Sel, index: usize) -> Retained<NSView> {
        let button = crate::cocoa::button(self.mtm(), title, self, action);
        button.setTag(isize::try_from(index).unwrap_or(0));
        Retained::into_super(Retained::into_super(button))
    }

    pub(super) fn change_agent_client(&self, index: isize, register: bool) {
        let Some(client) = usize::try_from(index)
            .ok()
            .and_then(|i| Client::ALL.get(i).copied())
        else {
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
            alert.setInformativeText(&NSString::from_str(&error));
            self.present_alert_sheet(&alert, |_| {});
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
                clients::revoke(&approved.key);
                refresh();
            }
        });
    }
}
