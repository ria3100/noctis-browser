// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The General settings pane in SwiftUI. Values are read and written through the same functions
//! as the AppKit pane.

use objc2::MainThreadMarker;

use super::contract::{Action, GeneralSnapshot, LanguageChoice};
use super::{SwiftView, ffi, make_view, register_view};
use crate::window::settings;

pub(crate) fn snapshot() -> GeneralSnapshot {
    GeneralSnapshot {
        is_default_browser: settings::is_default_browser(),
        language_editable: !crate::profile::is_temporary(),
        chosen_language: crate::i18n::chosen_language().map(str::to_owned),
        languages: crate::i18n::LANGUAGES
            .iter()
            .map(|(code, name)| LanguageChoice {
                code: (*code).to_owned(),
                name: (*name).to_owned(),
            })
            .collect(),
        restart_needed: crate::i18n::restart_needed(),
        close_window_shortcut: settings::close_window_shortcut_enabled(),
    }
}

/// Makes the pane's view. Its actions run after the current event, never inside a Rust borrow.
pub(crate) fn make(mtm: MainThreadMarker) -> Option<SwiftView> {
    let id = register_view(move |action| perform(mtm, action));
    make_view(id, &snapshot(), ffi::noctis_ui_general_view)
}

fn perform(mtm: MainThreadMarker, action: Action) {
    match action {
        Action::MakeDefaultBrowser => settings::make_default_browser(),
        Action::SetLanguage { code } => {
            let code = code.and_then(|code| {
                crate::i18n::LANGUAGES
                    .iter()
                    .map(|(c, _)| *c)
                    .find(|c| *c == code)
            });
            crate::i18n::choose_language(code);
            refresh_all();
        }
        Action::Restart => crate::app::restart(mtm),
        Action::SetCloseWindowShortcut { on } => {
            settings::set_close_window_shortcut_enabled(on);
        }
        Action::ShowTour => crate::tour::show(mtm, crate::tour::Launch::Later),
        Action::Run { command } => {
            if let Some(controller) = crate::window::front_controller() {
                controller.perform(command);
            }
        }
        Action::Answer { .. } | Action::Ping { .. } => {}
    }
}

fn refresh_all() {
    for controller in crate::window::all_controllers() {
        controller.refresh_settings_pane(crate::window::settings_window::Pane::General);
    }
}

#[cfg(test)]
pub(crate) fn sample_snapshot() -> GeneralSnapshot {
    GeneralSnapshot {
        is_default_browser: false,
        language_editable: true,
        chosen_language: Some("ja".to_owned()),
        languages: crate::i18n::LANGUAGES
            .iter()
            .map(|(code, name)| LanguageChoice {
                code: (*code).to_owned(),
                name: (*name).to_owned(),
            })
            .collect(),
        restart_needed: false,
        close_window_shortcut: true,
    }
}
