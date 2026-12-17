// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定の値（テーマ・検索エンジン・翻訳など）の読み書き。ウィンドウは `settings_window.rs`。

use noctis_core::SearchEngine;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication};
use objc2_foundation::{NSString, NSUserDefaults};

/// サイドバーの幅（NSUserDefaults のキー。SIDEBAR_COMPACT_WIDTH ならファビコンだけの表示）
pub(crate) const DEFAULTS_SIDEBAR_WIDTH: &str = "SidebarWidth";

/// 以前の設定「タブの表示」をコンパクトにしていたか（SidebarWidth がまだないときだけ読む）
pub(crate) const DEFAULTS_SIDEBAR_COMPACT_LEGACY: &str = "SidebarCompact";

/// タブ（サイドバー）を隠しているか（NSUserDefaults のキー）
pub(crate) const DEFAULTS_SIDEBAR_HIDDEN: &str = "SidebarHidden";

/// 設定「テーマ」（NSUserDefaults のキー。値は Theme::key）
const DEFAULTS_THEME: &str = "Theme";

/// 設定「検索エンジン」（NSUserDefaults のキー。値は SearchEngine::key）
const DEFAULTS_SEARCH_ENGINE: &str = "SearchEngine";

/// 設定「新しいタブでターミナルを開く」「新しいタブでエージェントを開く」（NSUserDefaults のキー。既定は切）
const DEFAULTS_NEW_TAB_TERMINAL: &str = "NewTabOpensTerminal";
const DEFAULTS_NEW_TAB_AGENT: &str = "NewTabOpensAgent";

/// 新しいタブを開いたときに、そのタブで下部ターミナルを開くか
pub(crate) fn new_tab_opens_terminal() -> bool {
    NSUserDefaults::standardUserDefaults()
        .boolForKey(&NSString::from_str(DEFAULTS_NEW_TAB_TERMINAL))
}

/// 新しいタブを開いたときに、そのタブでエージェントのカラムを開くか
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

/// テーマ（ライト / ダーク / システムに合わせる）。プライベートウィンドウは常にダーク
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub(crate) const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    /// 保存するときの値
    fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    /// 設定ウィンドウのポップアップの文言
    pub(crate) fn title(self) -> &'static str {
        match self {
            Theme::System => "システムに合わせる",
            Theme::Light => "ライト",
            Theme::Dark => "ダーク",
        }
    }

    /// ポップアップの項目の tag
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

    /// 保存したテーマ（保存していなければシステムに合わせる）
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
        // SAFETY: NSString を値として保存するだけ
        unsafe {
            NSUserDefaults::standardUserDefaults().setObject_forKey(
                Some(&NSString::from_str(self.key())),
                &NSString::from_str(DEFAULTS_THEME),
            );
        }
    }

    /// アプリ全体の外観にする（ウィンドウごとに外観を決めているプライベートウィンドウは変わらない）
    pub(crate) fn apply(self, mtm: MainThreadMarker) {
        // SAFETY: AppKit が定義する定数を読むだけ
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

/// 保存した検索エンジン（保存していなければ Google）
pub(crate) fn search_engine() -> SearchEngine {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(DEFAULTS_SEARCH_ENGINE))
        .and_then(|value| SearchEngine::from_key(&value.to_string()))
        .unwrap_or_default()
}

pub(crate) fn save_search_engine(engine: SearchEngine) {
    // SAFETY: NSString を値として保存するだけ
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(engine.key())),
            &NSString::from_str(DEFAULTS_SEARCH_ENGINE),
        );
    }
}

/// 設定「翻訳」（NSUserDefaults のキー。値は TranslationEngine::key）
const DEFAULTS_TRANSLATION_ENGINE: &str = "TranslationEngine";

/// ページの翻訳に使うもの
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TranslationEngine {
    /// macOS の翻訳（端末の中で訳す）
    #[default]
    System,
    /// Claude Code（Haiku）に頼む
    ClaudeCode,
    /// Antigravity（Gemini 4 Hydrogen）に頼む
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

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::System => "macOS の翻訳（端末内）",
            Self::ClaudeCode => "Claude Code（Haiku）",
            Self::Agy => "Antigravity（Gemini 4 Hydrogen）",
        }
    }

    /// 頼むエージェント（macOS の翻訳なら None）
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

pub(crate) fn save_translation_engine(engine: TranslationEngine) {
    // SAFETY: NSString を値として保存するだけ
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(engine.key())),
            &NSString::from_str(DEFAULTS_TRANSLATION_ENGINE),
        );
    }
}
