// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reading and writing settings (theme, search engine, translation, ...). The window is in `settings_window.rs`.

use std::path::{Path, PathBuf};

use block2::RcBlock;
use noctis_core::SearchEngine;
use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;
use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication};
use objc2_foundation::{NSBundle, NSError, NSString, NSURL, NSUserDefaults};

/// `SIDEBAR_COMPACT_WIDTH` means favicon-only tabs.
pub(crate) const DEFAULTS_SIDEBAR_WIDTH: &str = "SidebarWidth";

/// Legacy compact-tabs flag, read only when `SidebarWidth` is absent.
pub(crate) const DEFAULTS_SIDEBAR_COMPACT_LEGACY: &str = "SidebarCompact";

pub(crate) const DEFAULTS_SIDEBAR_HIDDEN: &str = "SidebarHidden";

const DEFAULTS_THEME: &str = "Theme";

const DEFAULTS_SEARCH_ENGINE: &str = "SearchEngine";

const DEFAULTS_NEW_TAB_TERMINAL: &str = "NewTabOpensTerminal";
const DEFAULTS_NEW_TAB_AGENT: &str = "NewTabOpensAgent";

/// Absent means allowed.
const DEFAULTS_AGENT_CONNECTIONS: &str = "AllowAgentConnections";

const DEFAULTS_SEARCH_SUGGESTIONS: &str = "SearchSuggestions";
const DEFAULTS_AGENT_CONFIRM_RISKY_ONLY: &str = "AgentConfirmRiskyOnly";
/// Absent means on.
const DEFAULTS_CLOSE_WINDOW_SHORTCUT: &str = "CloseWindowShortcut";
const DEFAULTS_DOWNLOAD_FOLDER: &str = "DownloadFolder";
const DEFAULTS_DOWNLOAD_ASK: &str = "DownloadAskWhereToSave";

/// Any web URL; asking macOS which app opens it tells the default browser.
const DEFAULT_BROWSER_PROBE: &str = "https://example.com/";
/// On when unset, so the bottom terminal stays for users from before the setting existed.
const DEFAULTS_USE_TERMINAL: &str = "UseTerminal";

/// Whether the bottom terminal is available (space terminals always are).
pub(crate) fn terminal_enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_USE_TERMINAL);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

/// Saves the setting and updates menus and windows; see `WindowController::apply_terminal_setting`.
pub(crate) fn set_terminal_enabled(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_USE_TERMINAL));
    if let Some(mtm) = MainThreadMarker::new() {
        crate::menu::apply_terminal_setting(mtm);
    }
    for controller in super::all_controllers() {
        controller.apply_terminal_setting();
    }
}

/// Whether macOS opens web links from other apps in this app.
pub(crate) fn is_default_browser() -> bool {
    let Some(probe) = NSURL::URLWithString(&NSString::from_str(DEFAULT_BROWSER_PROBE)) else {
        return false;
    };
    let handler = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&probe);
    let ours = NSBundle::mainBundle().bundleURL();
    handler.is_some_and(|handler| handler.path() == ours.path())
}

/// Asks macOS to make this app the default browser (it shows its own confirmation), then
/// refreshes the General settings pane.
pub(crate) fn make_default_browser() {
    let completion = RcBlock::new(|_error: *mut NSError| {
        crate::agent::on_main(|| {
            for controller in super::all_controllers() {
                controller.refresh_settings_pane(super::settings_window::Pane::General);
            }
        });
    });
    NSWorkspace::sharedWorkspace()
        .setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
            &NSBundle::mainBundle().bundleURL(),
            &NSString::from_str("http"),
            Some(&completion),
        );
}

/// Agent actions confirmed only when they may be hard to undo, not once per site.
pub(crate) fn agent_confirms_risky_only() -> bool {
    NSUserDefaults::standardUserDefaults()
        .boolForKey(&NSString::from_str(DEFAULTS_AGENT_CONFIRM_RISKY_ONLY))
}

pub(crate) fn set_agent_confirms_risky_only(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_AGENT_CONFIRM_RISKY_ONLY));
}

pub(crate) fn close_window_shortcut_enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_CLOSE_WINDOW_SHORTCUT);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_close_window_shortcut_enabled(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_CLOSE_WINDOW_SHORTCUT));
    if let Some(mtm) = MainThreadMarker::new() {
        crate::menu::apply_close_window_setting(mtm);
    }
}

pub(crate) fn agent_connections_allowed() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_AGENT_CONNECTIONS);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_agent_connections_allowed(allowed: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(allowed, &NSString::from_str(DEFAULTS_AGENT_CONNECTIONS));
    crate::agent::set_external_connections_allowed(allowed);
}

pub(crate) fn new_tab_opens_terminal() -> bool {
    NSUserDefaults::standardUserDefaults()
        .boolForKey(&NSString::from_str(DEFAULTS_NEW_TAB_TERMINAL))
}

pub(crate) fn new_tab_opens_agent() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(DEFAULTS_NEW_TAB_AGENT))
}

pub(crate) fn set_new_tab_opens_terminal(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_NEW_TAB_TERMINAL));
}

pub(crate) fn set_new_tab_opens_agent(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_NEW_TAB_AGENT));
}

/// Private windows are always dark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub(crate) const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    pub(crate) fn title(self) -> String {
        match self {
            Theme::System => tr!("window-theme-system"),
            Theme::Light => tr!("window-theme-light"),
            Theme::Dark => tr!("window-theme-dark"),
        }
    }

    pub(crate) fn tag(self) -> isize {
        match self {
            Theme::System => 0,
            Theme::Light => 1,
            Theme::Dark => 2,
        }
    }

    pub(crate) fn from_tag(tag: isize) -> Option<Theme> {
        Theme::ALL.into_iter().find(|theme| theme.tag() == tag)
    }

    pub(crate) fn load() -> Theme {
        let saved = NSUserDefaults::standardUserDefaults()
            .stringForKey(&NSString::from_str(DEFAULTS_THEME))
            .map(|value| value.to_string());
        Theme::ALL
            .into_iter()
            .find(|theme| saved.as_deref() == Some(theme.key()))
            .unwrap_or(Theme::System)
    }

    pub(crate) fn save(self) {
        // SAFETY: Stores an NSString value.
        unsafe {
            NSUserDefaults::standardUserDefaults().setObject_forKey(
                Some(&NSString::from_str(self.key())),
                &NSString::from_str(DEFAULTS_THEME),
            );
        }
    }

    /// Sets the app-wide appearance; private windows keep their own per-window appearance.
    pub(crate) fn apply(self, mtm: MainThreadMarker) {
        // SAFETY: Reads AppKit-defined constants.
        let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let name = match self {
            Theme::System => None,
            Theme::Light => Some(aqua),
            Theme::Dark => Some(dark),
        };
        let appearance = name.and_then(NSAppearance::appearanceNamed);
        NSApplication::sharedApplication(mtm).setAppearance(appearance.as_deref());
    }
}

/// Where downloads are saved: the chosen folder, or ~/Downloads.
pub(crate) fn download_folder() -> PathBuf {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(DEFAULTS_DOWNLOAD_FOLDER))
        .map(|path| PathBuf::from(path.to_string()))
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned()))
                .join("Downloads")
        })
}

pub(crate) fn set_download_folder(path: &Path) {
    // SAFETY: Stores an NSString value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&path.to_string_lossy())),
            &NSString::from_str(DEFAULTS_DOWNLOAD_FOLDER),
        );
    }
}

/// Off by default: downloads go to `download_folder` without asking.
pub(crate) fn ask_where_to_save() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(DEFAULTS_DOWNLOAD_ASK))
}

pub(crate) fn set_ask_where_to_save(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_DOWNLOAD_ASK));
}

/// Off by default: typed text is sent to the search engine.
pub(crate) fn search_suggestions_enabled() -> bool {
    NSUserDefaults::standardUserDefaults()
        .boolForKey(&NSString::from_str(DEFAULTS_SEARCH_SUGGESTIONS))
}

pub(crate) fn set_search_suggestions_enabled(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_SEARCH_SUGGESTIONS));
}

pub(crate) fn search_engine() -> SearchEngine {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(DEFAULTS_SEARCH_ENGINE))
        .and_then(|value| SearchEngine::from_key(&value.to_string()))
        .unwrap_or_default()
}

pub(crate) fn save_search_engine(engine: SearchEngine) {
    // SAFETY: Stores an NSString value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(engine.key())),
            &NSString::from_str(DEFAULTS_SEARCH_ENGINE),
        );
    }
}

const DEFAULTS_TRANSLATION_ENGINE: &str = "TranslationEngine";
/// Followed by the agent's key.
const DEFAULTS_TRANSLATION_MODEL_PREFIX: &str = "TranslationModel.";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TranslationEngine {
    /// On-device macOS translation.
    #[default]
    System,
    ClaudeCode,
    Agy,
}

impl TranslationEngine {
    pub(crate) const ALL: [Self; 3] = [Self::System, Self::ClaudeCode, Self::Agy];

    fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::ClaudeCode => "claude",
            Self::Agy => "agy",
        }
    }

    pub(crate) fn title(self) -> String {
        match self {
            Self::System => tr!("window-translation-engine-system"),
            Self::ClaudeCode => tr!("window-translation-engine-claude"),
            Self::Agy => tr!("window-translation-engine-agy"),
        }
    }

    pub(crate) fn agent(self) -> Option<noctis_agent::adapter::AgentKind> {
        match self {
            Self::System => None,
            Self::ClaudeCode => Some(noctis_agent::adapter::AgentKind::ClaudeCode),
            Self::Agy => Some(noctis_agent::adapter::AgentKind::Agy),
        }
    }
}

pub(crate) fn translation_engine() -> TranslationEngine {
    let value = NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(DEFAULTS_TRANSLATION_ENGINE))
        .map(|v| v.to_string());
    TranslationEngine::ALL
        .into_iter()
        .find(|e| Some(e.key()) == value.as_deref())
        .unwrap_or_default()
}

/// Model for page translation by `kind`: one of `kind.models()`; absent or unknown means the
/// default.
pub(crate) fn translation_model(kind: noctis_agent::adapter::AgentKind) -> String {
    let default = match kind {
        noctis_agent::adapter::AgentKind::ClaudeCode => {
            crate::agent::translate::DEFAULT_CLAUDE_MODEL
        }
        _ => crate::agent::translate::DEFAULT_AGY_MODEL,
    };
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(&translation_model_key(kind)))
        .map(|v| v.to_string())
        .filter(|id| kind.models().iter().any(|c| c.id == id))
        .unwrap_or_else(|| default.to_owned())
}

pub(crate) fn save_translation_model(kind: noctis_agent::adapter::AgentKind, model: &str) {
    // SAFETY: Stores an NSString value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(model)),
            &NSString::from_str(&translation_model_key(kind)),
        );
    }
}

fn translation_model_key(kind: noctis_agent::adapter::AgentKind) -> String {
    format!("{DEFAULTS_TRANSLATION_MODEL_PREFIX}{}", kind.key())
}

pub(crate) fn save_translation_engine(engine: TranslationEngine) {
    // SAFETY: Stores an NSString value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(engine.key())),
            &NSString::from_str(DEFAULTS_TRANSLATION_ENGINE),
        );
    }
}
