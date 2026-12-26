// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The settings screen in SwiftUI: the category column and the panes. Every open settings screen
//! gets a new snapshot after a change.

use crate::window::site_permissions_settings as permissions;
use std::cell::Cell;

use objc2::MainThreadMarker;
use objc2::rc::Weak;

use super::contract::{
    Action, AgentClientRow, AppearanceSnapshot, BrowsingSnapshot, ExtensionsSnapshot,
    FilterListStatus, GeneralSnapshot, LanguageChoice, ModelChoice, PrivacySnapshot,
    SearchEngineChoice, SettingsPane, SettingsReveal, SettingsSnapshot, SiteZoom, TabsSnapshot,
    TerminalSnapshot, TerminalThemeChoice, ThemeChoice, TranslationEngineChoice, UnblockedSite,
};
#[cfg(test)]
use super::contract::{
    AgentClientState, AgentSettingsSnapshot, ApprovedClientRow, ConnectTargetKind,
    ConnectTargetRow, ExtensionProfiles, ExtensionRow, ExtensionSource, PermissionChoice,
    PermissionKind, QuickPromptDelivery, QuickPromptRow, QuickPromptTarget, RecipeRow,
    RecipeSchedule, SettingsNav, SitePermissionRow, SitePermissionsSnapshot, SpaceChoice,
};
use super::{CommandOwner, SwiftView, ffi, make_view, register_view};
use crate::terminal_settings::{self, FONT_SIZES, SCROLLBACK_SIZES};
use crate::window::settings::{self, Theme, TranslationEngine};
use crate::window::settings_panes::filter_list_date;
use crate::window::settings_window::Pane;
use crate::window::terminal_settings_rows as terminal_rows;
use crate::window::{
    WindowController, all_controllers, picture_in_picture, site_stacks, site_zoom, tab_sleep,
};

thread_local! {
    static NEXT_REVEAL: Cell<u64> = const { Cell::new(1) };
}

/// Values that read many files or draw images: the external agents' registrations, the
/// extensions with their icons and the Safari extensions found. Read when settings open, when
/// their pane is shown and when it reports a change; other updates reuse them.
#[derive(Default)]
pub(crate) struct SlowValues {
    agent_clients: Option<Vec<AgentClientRow>>,
    extensions: Option<ExtensionsSnapshot>,
}

/// Which slow values an update reads again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reread {
    /// None; those not read since settings opened are read.
    Nothing,
    /// Those `Pane` shows.
    Pane(Pane),
}

impl SlowValues {
    fn agent_clients(&mut self, reread: Reread) -> Vec<AgentClientRow> {
        if reread == Reread::Pane(Pane::Agent) || self.agent_clients.is_none() {
            self.agent_clients = Some(crate::window::agent_settings_snapshot::client_rows());
        }
        self.agent_clients.clone().unwrap_or_default()
    }

    fn extensions(&mut self, reread: Reread) -> ExtensionsSnapshot {
        if reread == Reread::Pane(Pane::Extensions) || self.extensions.is_none() {
            self.extensions = Some(crate::window::extension_settings::swift_snapshot());
        }
        self.extensions.clone().unwrap_or(ExtensionsSnapshot {
            extensions: Vec::new(),
            safari: Vec::new(),
        })
    }
}

pub(crate) fn snapshot(
    controller: &WindowController,
    reveal_section: Option<&str>,
    slow: &mut SlowValues,
    reread: Reread,
) -> SettingsSnapshot {
    SettingsSnapshot {
        pane: contract_pane(controller.settings_pane()),
        nav: controller.settings_nav(),
        covered_top: controller.settings_covered_top(),
        opening: controller.settings_opening(),
        reveal: reveal_section.map(|section| SettingsReveal {
            section: section.to_owned(),
            nonce: NEXT_REVEAL.replace(NEXT_REVEAL.get() + 1),
        }),
        general: general(),
        appearance: AppearanceSnapshot {
            theme: theme_choice(),
        },
        tabs: tabs(),
        browsing: browsing(),
        terminal: terminal(),
        privacy: privacy(),
        agent: crate::window::agent_settings_snapshot::snapshot(slow.agent_clients(reread)),
        extensions: slow.extensions(reread),
        site_permissions: crate::window::site_permissions_settings::snapshot(controller),
    }
}

fn privacy() -> PrivacySnapshot {
    let several = crate::space::has_several_profiles();
    let lists = crate::content_filters::statuses();
    PrivacySnapshot {
        content_blocking: crate::content_blocker::enabled(),
        cookie_consent: crate::window::cookie_consent::enabled(),
        https_only: crate::https_only::enabled(),
        unblocked: crate::space::profiles()
            .into_iter()
            .flat_map(|profile| {
                let name = several.then(|| crate::space::profile_name(&profile));
                crate::content_blocker::exceptions_of(&profile)
                    .into_iter()
                    .map(move |domain| UnblockedSite {
                        profile: profile.to_string(),
                        profile_name: name.clone(),
                        domain,
                    })
            })
            .collect(),
        filter_lists_updated: lists
            .iter()
            .filter_map(|list| list.updated)
            .max()
            .map(filter_list_date),
        filter_lists: lists
            .into_iter()
            .map(|list| FilterListStatus {
                name: list.name.to_owned(),
                updated: list.updated.map(filter_list_date),
                downloading: list.downloading,
                failed: list.failed,
            })
            .collect(),
        filter_lists_downloading: crate::content_filters::is_downloading(),
    }
}

fn terminal() -> TerminalSnapshot {
    TerminalSnapshot {
        enabled: settings::terminal_enabled(),
        theme: match terminal_settings::theme() {
            terminal_settings::Theme::System => TerminalThemeChoice::System,
            terminal_settings::Theme::Light => TerminalThemeChoice::Light,
            terminal_settings::Theme::Dark => TerminalThemeChoice::Dark,
        },
        theme_name: terminal_settings::theme_name(),
        font_family: terminal_settings::font_family(),
        font_size: terminal_settings::font_size(),
        font_sizes: FONT_SIZES.to_vec(),
        scrollback_megabytes: terminal_settings::scrollback_megabytes(),
        scrollback_sizes: SCROLLBACK_SIZES.to_vec(),
        option_as_meta: terminal_settings::option_as_meta(),
        notify_finished: terminal_settings::notify_finished(),
        restore_content: terminal_settings::restore_content(),
        prevent_sleep: terminal_settings::prevent_sleep(),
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

fn browsing() -> BrowsingSnapshot {
    let folder = settings::download_folder();
    let engine = settings::translation_engine();
    let models = engine.agent().map(|kind| (kind, kind.models()));
    BrowsingSnapshot {
        search_engines: search_engine_choices(),
        search_engine: settings::search_engine().key().to_owned(),
        search_suggestions: settings::search_suggestions_enabled(),
        download_folder: objc2_foundation::NSString::from_str(&folder.to_string_lossy())
            .stringByAbbreviatingWithTildeInPath()
            .to_string(),
        ask_where_to_save: settings::ask_where_to_save(),
        translation_engine: contract_engine(engine),
        translation_models: models.map_or_else(Vec::new, |(_, models)| {
            models
                .iter()
                .map(|choice| ModelChoice {
                    id: choice.id.to_owned(),
                    name: choice.title.to_owned(),
                })
                .collect()
        }),
        translation_model: models
            .map_or_else(String::new, |(kind, _)| settings::translation_model(kind)),
        zoom_levels: noctis_core::zoom::LEVELS.to_vec(),
        default_zoom: site_zoom::default_zoom(),
        site_zooms: site_zoom::sites()
            .into_iter()
            .map(|(host, zoom)| SiteZoom { host, zoom })
            .collect(),
        auto_picture_in_picture: picture_in_picture::auto_enabled(),
    }
}

fn contract_engine(engine: TranslationEngine) -> TranslationEngineChoice {
    match engine {
        TranslationEngine::System => TranslationEngineChoice::System,
        TranslationEngine::ClaudeCode => TranslationEngineChoice::ClaudeCode,
        TranslationEngine::Agy => TranslationEngineChoice::Agy,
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
pub(crate) fn make(controller: &WindowController, slow: &mut SlowValues) -> Option<SwiftView> {
    let mtm = MainThreadMarker::from(controller);
    let window = Weak::from(controller);
    let id = register_view(CommandOwner::window(controller), move |action| {
        if let Some(controller) = window.load() {
            perform(mtm, &controller, action);
        }
    });
    make_view(
        id,
        &snapshot(controller, None, slow, Reread::Nothing),
        ffi::noctis_ui_settings_view,
    )
}

#[expect(clippy::too_many_lines, reason = "one arm for every action")]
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
            set_theme(mtm, &theme);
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
        Action::SetSearchEngine { .. }
        | Action::SetSearchSuggestions { .. }
        | Action::ChooseDownloadFolder
        | Action::SetAskWhereToSave { .. }
        | Action::SetTranslationEngine { .. }
        | Action::SetTranslationModel { .. }
        | Action::SetDefaultZoom { .. }
        | Action::SetAutoPictureInPicture { .. } => perform_browsing(controller, action),
        Action::SetTerminalEnabled { .. }
        | Action::SetTerminalTheme { .. }
        | Action::SetTerminalThemeName { .. }
        | Action::SetTerminalFont { .. }
        | Action::SetTerminalFontSize { .. }
        | Action::SetTerminalScrollback { .. }
        | Action::SetTerminalOptionAsMeta { .. }
        | Action::SetTerminalNotify { .. }
        | Action::SetTerminalRestoreContent { .. }
        | Action::SetTerminalPreventSleep { .. } => perform_terminal(mtm, action),
        Action::SetContentBlocking { .. }
        | Action::SetCookieConsent { .. }
        | Action::SetHttpsOnly { .. }
        | Action::BlockSiteAgain { .. }
        | Action::UpdateFilterLists
        | Action::ClearBrowsingData
        | Action::SetAgentConfirmsRiskyOnly { .. }
        | Action::SetAgentConnections { .. }
        | Action::SetAgentDefaultSpace { .. }
        | Action::AddQuickPrompt
        | Action::AddRecipe => perform_privacy_and_agent(controller, action),
        Action::AddExtensionFromStore
        | Action::AddExtensionFromFile
        | Action::AddSafariExtension { .. }
        | Action::RemoveExtension { .. }
        | Action::ReviewExtensionUpdate { .. }
        | Action::SetExtensionEnabled { .. }
        | Action::ChooseExtensionProfiles { .. }
        | Action::SetExtensionPrivate { .. }
        | Action::SetExtensionPinned { .. }
        | Action::SetExtensionSiteAccess { .. }
        | Action::RemoveExtensionSite { .. }
        | Action::OpenExtensionOptions { .. } => perform_extensions(controller, action),
        Action::SetPermissionDefault { .. }
        | Action::ShowPermissionsOfSpace { .. }
        | Action::SetSitePermission { .. }
        | Action::ForgetSitePermissions { .. } => perform_permissions(controller, action),
        // The bridge runs commands in the view's window and answers requests itself; the
        // tour's, the library windows' and the new tab pages' own actions go to them.
        Action::Library { .. }
        | Action::NewTab { .. }
        | Action::Palette { .. }
        | Action::FindBar { .. }
        | Action::Downloads { .. }
        | Action::Chat { .. }
        | Action::Approval { .. }
        | Action::Peek { .. }
        | Action::Explain { .. }
        | Action::TerminalStrip { .. }
        | Action::Sidebar { .. }
        | Action::SpaceStrip { .. }
        | Action::Toolbar { .. }
        | Action::OpenSuggestion { .. }
        | Action::PrivateNewTab { .. }
        | Action::Responsive { .. }
        | Action::Run { .. }
        | Action::Answer { .. }
        | Action::SheetChanged { .. }
        | Action::Ping { .. }
        | Action::TourContinue
        | Action::TourBack
        | Action::TourEnd
        | Action::TourImport { .. }
        | Action::TourOpenFullDiskAccess
        | Action::TourRegisterClient { .. } => {}
    }
}

fn perform_browsing(controller: &WindowController, action: Action) {
    match action {
        Action::SetSearchEngine { key } => {
            set_search_engine(&key);
            refresh_all();
        }
        Action::SetSearchSuggestions { on } => {
            settings::set_search_suggestions_enabled(on);
            refresh_all();
        }
        Action::ChooseDownloadFolder => controller.choose_download_folder(),
        Action::SetAskWhereToSave { on } => {
            settings::set_ask_where_to_save(on);
            refresh_all();
        }
        Action::SetTranslationEngine { engine } => {
            settings::save_translation_engine(match engine {
                TranslationEngineChoice::System => TranslationEngine::System,
                TranslationEngineChoice::ClaudeCode => TranslationEngine::ClaudeCode,
                TranslationEngineChoice::Agy => TranslationEngine::Agy,
            });
            refresh_all();
        }
        Action::SetTranslationModel { id } => {
            if let Some(kind) = settings::translation_engine().agent()
                && kind.models().iter().any(|choice| choice.id == id)
            {
                settings::save_translation_model(kind, &id);
            }
            refresh_all();
        }
        Action::SetDefaultZoom { zoom } => {
            site_zoom::choose_default_zoom(zoom);
            refresh_all();
        }
        Action::SetAutoPictureInPicture { on } => {
            picture_in_picture::set_auto_enabled(on);
            refresh_all();
        }
        _ => {}
    }
}

fn perform_terminal(mtm: MainThreadMarker, action: Action) {
    match action {
        Action::SetTerminalEnabled { on } => {
            set_terminal_enabled(mtm, on);
            refresh_all();
        }
        Action::SetTerminalTheme { theme } => {
            terminal_rows::set_theme(match theme {
                TerminalThemeChoice::System => terminal_settings::Theme::System,
                TerminalThemeChoice::Light => terminal_settings::Theme::Light,
                TerminalThemeChoice::Dark => terminal_settings::Theme::Dark,
            });
            refresh_all();
        }
        Action::SetTerminalThemeName { name } => {
            terminal_rows::set_theme_name(&name);
            refresh_all();
        }
        Action::SetTerminalFont { family } => {
            terminal_rows::set_font_family(&family);
            refresh_all();
        }
        Action::SetTerminalFontSize { points } => {
            terminal_rows::set_font_size(points);
            refresh_all();
        }
        Action::SetTerminalScrollback { megabytes } => {
            terminal_rows::set_scrollback(megabytes);
            refresh_all();
        }
        Action::SetTerminalOptionAsMeta { on } => {
            terminal_rows::set_option_as_meta(on);
            refresh_all();
        }
        Action::SetTerminalNotify { on } => {
            terminal_settings::set_notify_finished(on);
            refresh_all();
        }
        Action::SetTerminalRestoreContent { on } => {
            terminal_rows::set_restore_content(on);
            refresh_all();
        }
        Action::SetTerminalPreventSleep { on } => {
            terminal_rows::set_prevent_sleep(on);
            refresh_all();
        }
        _ => {}
    }
}

fn perform_permissions(controller: &WindowController, action: Action) {
    match action {
        Action::SetPermissionDefault { permission, deny } => {
            permissions::set_default(&permission, deny);
            refresh_all();
        }
        Action::ShowPermissionsOfSpace { space } => permissions::show_space(controller, &space),
        Action::SetSitePermission {
            space,
            origin,
            permission,
            choice,
        } => permissions::set_permission(&space, &origin, &permission, choice),
        Action::ForgetSitePermissions { space, origin } => {
            permissions::forget_site(&space, &origin);
        }
        _ => {}
    }
}

/// Each change names the extension (and host) the row was drawn for.
fn perform_extensions(controller: &WindowController, action: Action) {
    use crate::window::extension_settings as panes;
    match action {
        Action::AddExtensionFromStore => controller.add_extension_from_store(),
        Action::AddExtensionFromFile => controller.add_extension_from_file(),
        Action::AddSafariExtension { path } => {
            controller.add_safari_extension_at(std::path::Path::new(&path));
        }
        Action::RemoveExtension { id } => controller.confirm_remove_extension(&id),
        Action::ReviewExtensionUpdate { id } => controller.confirm_update(&id),
        Action::SetExtensionEnabled { id, on } => panes::set_enabled_everywhere(&id, on),
        Action::ChooseExtensionProfiles { id } => controller.choose_extension_spaces(&id),
        Action::SetExtensionPrivate { id, on } => {
            crate::extensions::set_enabled(&id, &crate::space::DataScope::Private, on);
        }
        Action::SetExtensionPinned { id, on } => crate::extensions::set_pinned(&id, on),
        Action::SetExtensionSiteAccess { id, limited } => panes::set_site_access(&id, limited),
        Action::RemoveExtensionSite { id, host } => panes::remove_allowed_site(&id, &host),
        Action::OpenExtensionOptions { id } => controller.open_extension_options(&id),
        _ => {}
    }
}

fn perform_privacy_and_agent(controller: &WindowController, action: Action) {
    match action {
        Action::SetContentBlocking { on } => {
            crate::content_blocker::set_enabled(on);
            refresh_all();
        }
        Action::SetCookieConsent { on } => {
            crate::window::cookie_consent::set_enabled(on);
            refresh_all();
        }
        Action::SetHttpsOnly { on } => {
            crate::https_only::set_enabled(on);
            refresh_all();
        }
        Action::BlockSiteAgain { profile, domain } => {
            WindowController::block_again(&profile, &domain);
        }
        Action::UpdateFilterLists => {
            crate::content_filters::update_now();
            refresh_all();
        }
        Action::SetAgentConfirmsRiskyOnly { on } => {
            settings::set_agent_confirms_risky_only(on);
            refresh_all();
        }
        Action::SetAgentConnections { on } => {
            settings::set_agent_connections_allowed(on);
            refresh_all();
        }
        Action::SetAgentDefaultSpace { space } => {
            if let Some(space) = crate::space::all()
                .into_iter()
                .find(|s| s.id.as_str() == space)
            {
                crate::agent::clients::set_default_space(&space.id);
            }
            refresh_all();
        }
        Action::AddQuickPrompt => controller.add_agent_prompt(),
        Action::AddRecipe => controller.add_recipe(),
        Action::ClearBrowsingData => {
            if let Some(window) = controller.window() {
                controller
                    .confirm_clear_browsing_data(window, crate::site_data::Selection::DEFAULT);
            }
        }
        _ => {}
    }
}

/// Sends every open settings screen its current values.
/// Settings the tour also changes go through these, as the settings screen's do.
pub(crate) fn set_theme(mtm: MainThreadMarker, theme: &ThemeChoice) {
    crate::window::choose_theme(
        mtm,
        match theme {
            ThemeChoice::System => Theme::System,
            ThemeChoice::Light => Theme::Light,
            ThemeChoice::Dark => Theme::Dark,
        },
    );
}

pub(crate) fn set_search_engine(key: &str) {
    if let Some(engine) = noctis_core::SearchEngine::ALL
        .iter()
        .find(|engine| engine.key() == key)
    {
        settings::save_search_engine(*engine);
        // The new tab page's placeholder names the engine.
        crate::window::shortcuts_changed();
    }
}

/// Turning the terminal off asks first while terminals are running.
pub(crate) fn set_terminal_enabled(mtm: MainThreadMarker, on: bool) {
    if on || crate::window::terminal_close::terminal_may_turn_off(mtm) {
        settings::set_terminal_enabled(on);
    }
}

pub(crate) fn theme_choice() -> ThemeChoice {
    match Theme::load() {
        Theme::System => ThemeChoice::System,
        Theme::Light => ThemeChoice::Light,
        Theme::Dark => ThemeChoice::Dark,
    }
}

pub(crate) fn search_engine_choices() -> Vec<SearchEngineChoice> {
    noctis_core::SearchEngine::ALL
        .iter()
        .map(|engine| SearchEngineChoice {
            key: engine.key().to_owned(),
            name: engine.name().to_owned(),
        })
        .collect()
}

pub(crate) fn refresh_all() {
    for controller in all_controllers() {
        controller.refresh_swift_settings();
    }
}

#[cfg(test)]
pub(crate) fn sample_snapshot() -> SettingsSnapshot {
    SettingsSnapshot {
        pane: SettingsPane::General,
        nav: SettingsNav::Column { width: 240.0 },
        covered_top: 0.0,
        opening: 0,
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
        browsing: BrowsingSnapshot {
            search_engines: vec![SearchEngineChoice {
                key: "google".to_owned(),
                name: "Google".to_owned(),
            }],
            search_engine: "google".to_owned(),
            search_suggestions: false,
            download_folder: "~/Downloads".to_owned(),
            ask_where_to_save: true,
            translation_engine: TranslationEngineChoice::ClaudeCode,
            translation_models: vec![ModelChoice {
                id: "haiku".to_owned(),
                name: "Haiku".to_owned(),
            }],
            translation_model: "haiku".to_owned(),
            zoom_levels: vec![0.9, 1.0, 1.1],
            default_zoom: 1.0,
            site_zooms: vec![SiteZoom {
                host: "example.com".to_owned(),
                zoom: 1.25,
            }],
            auto_picture_in_picture: false,
        },
        terminal: TerminalSnapshot {
            enabled: true,
            theme: TerminalThemeChoice::System,
            theme_name: String::new(),
            font_family: "Menlo".to_owned(),
            font_size: 0,
            font_sizes: FONT_SIZES.to_vec(),
            scrollback_megabytes: 10,
            scrollback_sizes: SCROLLBACK_SIZES.to_vec(),
            option_as_meta: true,
            notify_finished: false,
            restore_content: true,
            prevent_sleep: false,
        },
        privacy: PrivacySnapshot {
            content_blocking: true,
            cookie_consent: false,
            https_only: false,
            unblocked: vec![UnblockedSite {
                profile: "default".to_owned(),
                profile_name: Some("Work".to_owned()),
                domain: "example.com".to_owned(),
            }],
            filter_lists: vec![FilterListStatus {
                name: "EasyList".to_owned(),
                updated: Some("Dec 25, 2026 at 10:00".to_owned()),
                downloading: false,
                failed: true,
            }],
            filter_lists_updated: Some("Dec 25, 2026 at 10:00".to_owned()),
            filter_lists_downloading: false,
        },
        agent: sample_agent(),
        extensions: sample_extensions(),
        site_permissions: sample_site_permissions(),
    }
}

#[cfg(test)]
fn sample_agent() -> AgentSettingsSnapshot {
    AgentSettingsSnapshot {
        confirms_risky_only: true,
        connections_allowed: true,
        spaces: vec![SpaceChoice {
            id: "space".to_owned(),
            label: "Space".to_owned(),
        }],
        default_space: "space".to_owned(),
        connect_targets: vec![ConnectTargetRow {
            key: "create:default".to_owned(),
            target: ConnectTargetKind::CreateAgents {
                space: "Agents".to_owned(),
                profile_name: None,
            },
            line: "NOCTIS_CONNECT_SPACE=agents".to_owned(),
        }],
        connect_target: 0,
        test_build: true,
        clients: vec![AgentClientRow {
            key: "ClaudeCode".to_owned(),
            title: "Claude Code".to_owned(),
            location: "~/.claude.json".to_owned(),
            state: AgentClientState::NotRegistered,
        }],
        approved: vec![ApprovedClientRow {
            key: "k".to_owned(),
            name: "node".to_owned(),
            path: "/usr/bin/node".to_owned(),
            space: "gone".to_owned(),
            space_label: None,
        }],
        prompts: vec![QuickPromptRow {
            id: "p".to_owned(),
            name: "Summarize".to_owned(),
            text: "Summarize this page".to_owned(),
            target: QuickPromptTarget::Page,
            delivery: QuickPromptDelivery::Send,
        }],
        recipes: vec![RecipeRow {
            id: "r".to_owned(),
            name: "Morning".to_owned(),
            prompt: "News for {topic}".to_owned(),
            space_label: Some("Space".to_owned()),
            agent: "Claude Code".to_owned(),
            schedule: RecipeSchedule::Weekly {
                weekday_name: "Monday".to_owned(),
                minute: 540,
            },
            asks_variables: true,
        }],
    }
}

#[cfg(test)]
fn sample_extensions() -> ExtensionsSnapshot {
    ExtensionsSnapshot {
        extensions: vec![ExtensionRow {
            id: "ext".into(),
            name: Some("Example".into()),
            version: "1.0".into(),
            description: None,
            icon_png: None,
            source: ExtensionSource::File,
            load_error: None,
            unsupported: Vec::new(),
            held_update: None,
            profiles: ExtensionProfiles::Single { enabled: true },
            in_private: false,
            allowed_sites: Some(vec!["example.com".into()]),
            pinned: true,
            has_options: false,
        }],
        safari: Vec::new(),
    }
}

#[cfg(test)]
fn sample_site_permissions() -> SitePermissionsSnapshot {
    SitePermissionsSnapshot {
        defaults: Vec::new(),
        spaces: Vec::new(),
        space: "space".into(),
        space_name: "Space".into(),
        kinds: vec![PermissionKind::Camera],
        sites: vec![SitePermissionRow {
            origin: "https://example.com".into(),
            last_used: None,
            last_used_text: None,
            choices: vec![PermissionChoice::Allow],
        }],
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
