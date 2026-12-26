// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The tour's pages. Importing, finding agents and registering them are done here; settings
//! change through the same functions as on the settings screen.

use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::NSView;

use super::{Step, TourController, current, end_tour};
use crate::agent::client_config::{self, Client};
use crate::swift_ui::contract::{
    Action, TourChatAgent, TourClient, TourImportSource, TourImportStatus, TourSnapshot,
};
use crate::swift_ui::settings as shared;

impl TourController {
    /// Puts the screen over `root`; false if it could not be made.
    pub(super) fn build_swift(&self, root: &NSView) -> bool {
        self.ivars()
            .sources
            .replace(crate::window::detect_sources());
        let Some(swift) = crate::swift_ui::make_tour_view(&self.swift_snapshot(), |action| {
            if let Some(controller) = current() {
                controller.perform_swift(action);
            }
        }) else {
            return false;
        };
        let view = &swift.view;
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(view);
        for constraint in [
            view.leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            view.trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            view.topAnchor().constraintEqualToAnchor(&root.topAnchor()),
            view.bottomAnchor()
                .constraintEqualToAnchor(&root.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = self.ivars().swift.set(swift);
        true
    }

    pub(super) fn update_swift(&self) {
        if let Some(swift) = self.ivars().swift.get() {
            swift.update(&self.swift_snapshot());
        }
    }

    fn swift_snapshot(&self) -> TourSnapshot {
        let ivars = self.ivars();
        let found = ivars.found.borrow();
        let bridge = crate::agent::bridge_path();
        let several = crate::space::has_several_profiles();
        TourSnapshot {
            first: ivars.first.get(),
            step: u32::try_from(ivars.step.get()).unwrap_or(0),
            steps: u32::try_from(Step::ALL.len()).unwrap_or(0),
            sources: ivars
                .sources
                .borrow()
                .iter()
                .map(|source| TourImportSource {
                    name: crate::window::source_name(source),
                })
                .collect(),
            profiles: if several {
                crate::space::profile_targets(None)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect()
            } else {
                Vec::new()
            },
            import_status: ivars.import_status.borrow().clone(),
            theme: shared::theme_choice(),
            engines: shared::search_engine_choices(),
            engine: crate::window::search_engine().key().to_owned(),
            content_blocking: crate::content_blocker::enabled(),
            cookie_consent: crate::window::cookie_consent::enabled(),
            chat_agents: noctis_agent::adapter::AgentKind::ALL
                .iter()
                .enumerate()
                .map(|(index, kind)| TourChatAgent {
                    title: kind.title().to_owned(),
                    found: found.as_ref().and_then(|f| f.get(index).copied()),
                })
                .collect(),
            clients: Client::ALL
                .iter()
                .map(|&client| TourClient {
                    key: crate::window::command::client_key(client),
                    title: client.title().to_owned(),
                    location: client.location(),
                    registered: client_config::registered(client)
                        .is_some_and(|path| Some(&path) == bridge.as_ref()),
                })
                .collect(),
            test_build: crate::profile::is_test_build(),
            terminal_enabled: crate::window::settings::terminal_enabled(),
        }
    }

    fn perform_swift(&self, action: Action) {
        let mtm = self.mtm();
        match action {
            Action::TourContinue => {
                let next = self.ivars().step.get() + 1;
                if next < Step::ALL.len() {
                    self.show_step(next);
                }
            }
            Action::TourBack => {
                let step = self.ivars().step.get();
                if step > 0 {
                    self.show_step(step - 1);
                }
            }
            Action::TourEnd => end_tour(),
            Action::TourImport { source, profile } => self.start_swift_import(source, profile),
            Action::TourOpenFullDiskAccess => crate::window::open_full_disk_access(),
            Action::TourRegisterClient { client } => {
                if let Some(index) = crate::window::command::client(&client)
                    .and_then(|c| Client::ALL.iter().position(|&each| each == c))
                {
                    self.register_client_at(index);
                }
            }
            Action::SetTheme { theme } => {
                shared::set_theme(mtm, &theme);
                shared::refresh_all();
                self.update_swift();
            }
            Action::SetSearchEngine { key } => {
                shared::set_search_engine(&key);
                shared::refresh_all();
                self.update_swift();
            }
            Action::SetContentBlocking { on } => {
                crate::content_blocker::set_enabled(on);
                shared::refresh_all();
                self.update_swift();
            }
            Action::SetCookieConsent { on } => {
                crate::window::cookie_consent::set_enabled(on);
                shared::refresh_all();
                self.update_swift();
            }
            Action::SetTerminalEnabled { on } => {
                shared::set_terminal_enabled(mtm, on);
                shared::refresh_all();
                self.update_swift();
            }
            _ => {}
        }
    }

    pub(super) fn show_agents_found(&self, found: &[bool]) {
        self.ivars().found.replace(Some(found.to_vec()));
        self.update_swift();
    }

    fn register_client_at(&self, index: usize) {
        let Some(client) = Client::ALL.get(index).copied() else {
            return;
        };
        let result = client_config::register(client);
        self.update_swift();
        crate::window::agent_client_settings::refresh();
        if let Err(error) = result
            && let Some(window) = self.window()
        {
            let notice = crate::sheet::Confirmation::notice(
                tr!("agent-clients-change-failed", client = client.title()),
                tr!("window-ok"),
            )
            .message(error);
            crate::sheet::present(Some(&window), &notice, |_| {});
        }
    }

    /// Imports after "Importing…" has been drawn.
    fn start_swift_import(&self, source: u32, profile: u32) {
        let Some(source) = usize::try_from(source)
            .ok()
            .and_then(|i| self.ivars().sources.borrow().get(i).cloned())
        else {
            return;
        };
        let targets = crate::space::profile_targets(None);
        let space = usize::try_from(profile)
            .ok()
            .filter(|_| crate::space::has_several_profiles())
            .and_then(|i| targets.get(i))
            .map_or_else(crate::space::first_id, |(_, id)| id.clone());
        self.ivars()
            .import_status
            .replace(Some(TourImportStatus::Importing));
        self.update_swift();
        crate::agent::on_main(move || {
            let result = crate::window::import_everything(&source, &space);
            let Some(controller) = current() else {
                return;
            };
            controller.ivars().import_status.replace(Some(match result {
                Ok(summary) => TourImportStatus::Done {
                    browser: crate::window::source_name(&source),
                    summary,
                },
                Err(failure) => TourImportStatus::Failed {
                    message: failure.message,
                    needs_permission: failure.needs_permission,
                },
            }));
            controller.update_swift();
        });
    }
}
