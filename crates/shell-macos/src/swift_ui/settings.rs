// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The settings screen in SwiftUI: the category column and the panes built in Swift. Values are
//! read and written through the same functions as the AppKit panes, and every open settings screen
//! gets a new snapshot after a change.

use std::cell::Cell;

use objc2::MainThreadMarker;
use objc2::rc::Weak;

use super::contract::{
    Action, AppearanceSnapshot, GeneralSnapshot, LanguageChoice, SettingsPane, SettingsReveal,
    SettingsSnapshot, TabsSnapshot, ThemeChoice,
};
use super::{CommandOwner, SwiftView, ffi, make_view, register_view};
use crate::window::settings::{self, Theme};
use crate::window::settings_window::Pane;
use crate::window::{WindowController, all_controllers, site_stacks, tab_sleep};

thread_local! {
    static NEXT_REVEAL: Cell<u64> = const { Cell::new(1) };
}

pub(crate) fn snapshot(
    controller: &WindowController,
    reveal_section: Option<&str>,
) -> SettingsSnapshot {
    SettingsSnapshot {
        pane: contract_pane(controller.settings_pane()),
        nav_width: controller.settings_nav_width(),
        reveal: reveal_section.map(|section| SettingsReveal {
            section: section.to_owned(),
            nonce: NEXT_REVEAL.replace(NEXT_REVEAL.get() + 1),
        }),
        general: general(),
        appearance: AppearanceSnapshot {
            theme: match Theme::load() {
                Theme::System => ThemeChoice::System,
                Theme::Light => ThemeChoice::Light,
                Theme::Dark => ThemeChoice::Dark,
            },
        },
        tabs: tabs(),
    }
}

fn general() -> GeneralSnapshot {
    GeneralSnapshot {
        is_default_browser: settings::is_default_browser(),
        language_editable: !crate::profile::is_temporary(),
        chosen_language: crate::i18n::chosen_language().map(str::to_owned),
        languages: languages(),
        restart_needed: crate::i18n::restart_needed(),
        close_window_shortcut: settings::close_window_shortcut_enabled(),
    }
}

fn languages() -> Vec<LanguageChoice> {
    crate::i18n::LANGUAGES
        .iter()
        .map(|(code, name)| LanguageChoice {
            code: (*code).to_owned(),
            name: (*name).to_owned(),
        })
        .collect()
}

fn tabs() -> TabsSnapshot {
    TabsSnapshot {
        sleep_minutes: tab_sleep::minutes(),
        sleep_choices: tab_sleep::CHOICES.to_vec(),
        site_stacks: site_stacks::enabled(),
        never_stacked: site_stacks::never_stacked(),
        new_tab_opens_agent: settings::new_tab_opens_agent(),
    }
}

pub(crate) fn contract_pane(pane: Pane) -> SettingsPane {
    match pane {
        Pane::General => SettingsPane::General,
        Pane::Appearance => SettingsPane::Appearance,
        Pane::Tabs => SettingsPane::Tabs,
        Pane::Browsing => SettingsPane::Browsing,
        Pane::Terminal => SettingsPane::Terminal,
        Pane::Agent => SettingsPane::Agent,
        Pane::Privacy => SettingsPane::Privacy,
        Pane::Extensions => SettingsPane::Extensions,
        Pane::SitePermissions => SettingsPane::SitePermissions,
    }
}

fn window_pane(pane: &SettingsPane) -> Pane {
    match pane {
        SettingsPane::General => Pane::General,
        SettingsPane::Appearance => Pane::Appearance,
        SettingsPane::Tabs => Pane::Tabs,
        SettingsPane::Browsing => Pane::Browsing,
        SettingsPane::Terminal => Pane::Terminal,
        SettingsPane::Agent => Pane::Agent,
        SettingsPane::Privacy => Pane::Privacy,
        SettingsPane::Extensions => Pane::Extensions,
        SettingsPane::SitePermissions => Pane::SitePermissions,
    }
}

/// Makes the screen for `controller`'s window. Its actions run after the current event, never
/// inside a Rust borrow, and do nothing once the window is gone.
pub(crate) fn make(controller: &WindowController) -> Option<SwiftView> {
    let mtm = MainThreadMarker::from(controller);
    let window = Weak::from(controller);
    let id = register_view(CommandOwner::window(controller), move |action| {
        if let Some(controller) = window.load() {
            perform(mtm, &controller, action);
        }
    });
    make_view(
        id,
        &snapshot(controller, None),
        ffi::noctis_ui_settings_view,
    )
}

fn perform(mtm: MainThreadMarker, controller: &WindowController, action: Action) {
    match action {
        Action::SelectSettingsPane { pane } => controller.show_settings_pane(window_pane(&pane)),
        Action::CloseSettings => controller.close_settings(),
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
            refresh_all();
        }
        Action::ShowTour => crate::tour::show(mtm, crate::tour::Launch::Later),
        Action::SetTheme { theme } => {
            let theme = match theme {
                ThemeChoice::System => Theme::System,
                ThemeChoice::Light => Theme::Light,
                ThemeChoice::Dark => Theme::Dark,
            };
            crate::window::choose_theme(mtm, theme);
            refresh_all();
        }
        Action::SetTabSleep { minutes } => {
            if tab_sleep::CHOICES.contains(&minutes) {
                tab_sleep::set_minutes(minutes);
            }
            refresh_all();
        }
        // These refresh the settings panes themselves.
        Action::SetSiteStacks { on } => site_stacks::set_enabled(on),
        Action::ClearNeverStacked => site_stacks::clear_never_stacked(),
        Action::SetNewTabOpensAgent { on } => {
            settings::set_new_tab_opens_agent(on);
            refresh_all();
        }
        // The bridge runs commands in the view's window and answers requests itself.
        Action::Run { .. } | Action::Answer { .. } | Action::Ping { .. } => {}
    }
}

/// Sends every open settings screen its current values.
fn refresh_all() {
    for controller in all_controllers() {
        controller.refresh_swift_settings();
    }
}

#[cfg(test)]
pub(crate) fn sample_snapshot() -> SettingsSnapshot {
    SettingsSnapshot {
        pane: SettingsPane::General,
        nav_width: 240.0,
        reveal: None,
        general: GeneralSnapshot {
            is_default_browser: false,
            language_editable: true,
            chosen_language: Some("ja".to_owned()),
            languages: languages(),
            restart_needed: false,
            close_window_shortcut: true,
        },
        appearance: AppearanceSnapshot {
            theme: ThemeChoice::Dark,
        },
        tabs: TabsSnapshot {
            sleep_minutes: 30,
            sleep_choices: tab_sleep::CHOICES.to_vec(),
            site_stacks: true,
            never_stacked: vec!["example.com".to_owned()],
            new_tab_opens_agent: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{Pane, contract_pane, window_pane};

    #[test]
    fn every_pane_crosses_the_contract_and_back() {
        for pane in Pane::ALL {
            assert_eq!(window_pane(&contract_pane(pane)), pane);
        }
    }
}
