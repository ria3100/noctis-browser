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

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSFont, NSPasteboard,
    NSPasteboardTypeString, NSPopUpButton, NSStackView, NSTextField, NSView, NSWorkspace,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSURL};

use super::WindowController;
use super::settings_panes::POPUP_WIDTH;
use super::settings_window::{Pane, Row, Section};
use crate::agent::client_config::{self, Client};
use crate::agent::clients;
use crate::cocoa::TargetAction as _;
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::tokens::{color, spacing};

const CONNECT_LINE_SPACING: f64 = spacing::STANDARD;

/// Shown before "Registered".
const REGISTERED_SYMBOL: &str = "checkmark.circle";
/// Widest the pop-up of spaces for the `NOCTIS_CONNECT_SPACE` line grows to fit its choices.
const CONNECT_POPUP_MAX_WIDTH: f64 = 300.0;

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
            description: Some(tr!("agent-clients-allow-connections-note")),
            help: Some(tr!("agent-clients-allow-connections-description")),
            reveal: false,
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
            description: None,
            help: Some(tr!("agent-clients-default-space-description")),
            reveal: false,
            control: self.settings_popup(&names, selected, sel!(agentDefaultSpaceChanged:)),
        });
        rows.push(self.connect_space_row(&default_space));
        rows.extend(Client::ALL.iter().enumerate().map(|(index, client)| {
            let registered = client_config::registered(*client);
            let (description, help, title, action) = match &registered {
                Some(path) if Some(path) == bridge.as_ref() => {
                    return Row {
                        title: client.title().into(),
                        description: None,
                        help: Some(tr!("agent-clients-registered", file = client.location())),
                        reveal: false,
                        control: self.registered_client_control(index),
                    };
                }
                Some(_) => (
                    Some(tr!(
                        "agent-clients-registered-elsewhere",
                        file = client.location()
                    )),
                    None,
                    tr!("agent-clients-reregister"),
                    sel!(registerAgentClient:),
                ),
                None => (
                    None,
                    Some(tr!(
                        "agent-clients-not-registered",
                        file = client.location()
                    )),
                    tr!("agent-clients-register"),
                    sel!(registerAgentClient:),
                ),
            };
            Row {
                title: client.title().into(),
                description,
                help,
                reveal: false,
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
                help: None,
                reveal: true,
                control: self.tagged_button(
                    &tr!("agent-clients-revoke"),
                    sel!(revokeAgentClient:),
                    index,
                ),
            });
        }
        Section::new("clients", Some(tr!("agent-clients")), rows)
    }

    /// The `NOCTIS_CONNECT_SPACE` line for a chosen space, to copy into an agent's environment;
    /// choosing does not change any setting.
    fn connect_space_row(&self, current: &crate::space::SpaceId) -> Row {
        use noctis_core::agent_space::{
            AGENTS_SPACE_NAME, ConnectTarget, connect_line, connect_targets,
        };
        let mtm = self.mtm();
        let (targets, lines) = crate::space::read_registry(|r| {
            let targets = connect_targets(r);
            let lines: Vec<String> = targets
                .iter()
                .map(|t| connect_line(r, t).unwrap_or_default())
                .collect();
            (targets, lines)
        });
        let several = crate::space::has_several_profiles();
        let labels: Vec<String> = targets
            .iter()
            .map(|target| match target {
                ConnectTarget::Space(id) => crate::space::label_of(id).unwrap_or_default(),
                ConnectTarget::CreateAgents(profile) => {
                    let space = if several {
                        tr!(
                            "spaces-space-in-profile",
                            space = AGENTS_SPACE_NAME,
                            profile = crate::space::profile_name(profile)
                        )
                    } else {
                        AGENTS_SPACE_NAME.to_owned()
                    };
                    tr!("agent-clients-create-on-connect", space = space)
                }
            })
            .collect();
        let names: Vec<(&str, isize)> = labels.iter().map(|l| (l.as_str(), 0)).collect();
        let selected = targets
            .iter()
            .position(|t| *t == ConnectTarget::Space(current.clone()))
            .unwrap_or(0);
        let popup = crate::ui::form::popup(
            mtm,
            &names,
            selected,
            self,
            sel!(agentConnectSpaceChanged:),
            POPUP_WIDTH,
        );
        // Wide enough for the longest choice up to a limit; longer ones are read in the tooltip.
        let fitted = popup
            .intrinsicContentSize()
            .width
            .clamp(POPUP_WIDTH, CONNECT_POPUP_MAX_WIDTH);
        for constraint in &popup.constraints() {
            if constraint.firstAttribute() == objc2_app_kit::NSLayoutAttribute::Width {
                constraint.setConstant(fitted);
            }
        }
        popup.setToolTip(popup.titleOfSelectedItem().as_deref());
        let title = tr!("agent-clients-connect-space");
        popup.setAccessibilityLabel(Some(&NSString::from_str(&title)));
        let line = NSTextField::labelWithString(
            &NSString::from_str(lines.get(selected).map_or("", String::as_str)),
            mtm,
        );
        line.setSelectable(true);
        line.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
            NSFont::smallSystemFontSize(),
            0.0,
        )));
        let copy = ui_button(
            mtm,
            ButtonKind::Normal,
            &tr!("agent-clients-copy"),
            self,
            sel!(copyAgentConnectSpace:),
        );
        let value = NSStackView::stackViewWithViews(
            &NSArray::from_slice(&[&*line as &NSView, &*copy as &NSView]),
            mtm,
        );
        value.setSpacing(CONNECT_LINE_SPACING);
        let control = NSStackView::stackViewWithViews(
            &NSArray::from_slice(&[&*popup as &NSView, &*value as &NSView]),
            mtm,
        );
        control.setOrientation(objc2_app_kit::NSUserInterfaceLayoutOrientation::Vertical);
        control.setAlignment(objc2_app_kit::NSLayoutAttribute::Trailing);
        control.setSpacing(CONNECT_LINE_SPACING);
        self.ivars().connect_lines.replace(Some((line, lines)));
        Row {
            title,
            description: None,
            help: Some(tr!("agent-clients-connect-space-description")),
            reveal: false,
            control: Retained::into_super(control),
        }
    }

    pub(super) fn show_connect_line(&self, popup: &NSPopUpButton) {
        popup.setToolTip(popup.titleOfSelectedItem().as_deref());
        let index = popup.indexOfSelectedItem();
        if let Some((field, lines)) = &*self.ivars().connect_lines.borrow()
            && let Some(line) = usize::try_from(index).ok().and_then(|i| lines.get(i))
        {
            field.setStringValue(&NSString::from_str(line));
        }
    }

    pub(super) fn copy_connect_line(&self) {
        let Some(line) = self
            .ivars()
            .connect_lines
            .borrow()
            .as_ref()
            .map(|(field, _)| field.stringValue())
        else {
            return;
        };
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: Reads an AppKit-defined constant.
        pasteboard.setString_forType(&line, unsafe { NSPasteboardTypeString });
    }

    /// "Registered" with a check mark, then the "…" menu.
    fn registered_client_control(&self, index: usize) -> Retained<NSView> {
        let mtm = self.mtm();
        let status = tr!("agent-clients-registered-status");
        let mark = objc2_app_kit::NSImageView::new(mtm);
        mark.setImage(crate::ui::symbol_image(REGISTERED_SYMBOL, &status).as_deref());
        mark.setContentTintColor(Some(&color::secondary_text()));
        let label = NSTextField::labelWithString(&NSString::from_str(&status), mtm);
        label.setTextColor(Some(&color::secondary_text()));
        let stack = NSStackView::new(mtm);
        stack.setSpacing(spacing::SMALL);
        stack.addArrangedSubview(&mark);
        stack.addArrangedSubview(&label);
        stack.setCustomSpacing_afterView(spacing::STANDARD, &label);
        stack.addArrangedSubview(&self.registered_client_menu(index));
        Retained::into_super(stack)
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
        let kind = if action == sel!(revokeAgentClient:) {
            ButtonKind::Destructive
        } else {
            ButtonKind::Normal
        };
        let button = ui_button(self.mtm(), kind, title, self, action);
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
        crate::ui::add_cancel_button(&alert, &tr!("agent-cancel"));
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
        crate::ui::add_cancel_button(alert, &tr!("agent-clients-close"));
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
        let revoke = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-clients-revoke")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &revoke, &cancel);
        self.present_alert_sheet(&alert, move |response| {
            let _ = &escape;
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
