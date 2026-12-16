// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定ウィンドウ。

use crate::cocoa::{TargetAction, button, radio_button};
use noctis_core::SearchEngine;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    NSControlStateValueOff, NSControlStateValueOn, NSPopUpButton, NSTextAlignment, NSTextField,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSUserDefaults};

use crate::window::WindowController;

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

/// 設定ウィンドウの大きさ
const SETTINGS_WIDTH: f64 = 420.0;
const SETTINGS_HEIGHT: f64 = 294.0;

/// テーマ（ライト / ダーク / システムに合わせる）。プライベートウィンドウは常にダーク
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    /// 保存するときの値
    fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    /// 設定ウィンドウのラジオボタンの文言
    fn title(self) -> &'static str {
        match self {
            Theme::System => "システム",
            Theme::Light => "ライト",
            Theme::Dark => "ダーク",
        }
    }

    /// ラジオボタンの tag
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

/// 設定ウィンドウの「テーマ」のラジオボタンの左端
const THEME_RADIO_X: f64 = 140.0;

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

/// 設定ウィンドウの「テーマ」のラジオボタン 1 つ分の幅
const THEME_RADIO_WIDTH: f64 = 86.0;

impl WindowController {
    /// 設定ウィンドウ（テーマ、閲覧データの消去）を作る。
    pub(crate) fn make_settings_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(SETTINGS_WIDTH, SETTINGS_HEIGHT),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            "設定",
        );
        let content = window.contentView().expect("window has a content view");

        self.add_content_blocking_row(&content);
        self.add_tab_sleep_row(&content);
        self.add_translation_row(&content);

        let engine_label = NSTextField::labelWithString(&NSString::from_str("検索エンジン:"), mtm);
        engine_label.setFrame(NSRect::new(
            NSPoint::new(20.0, 144.0),
            NSSize::new(110.0, 20.0),
        ));
        engine_label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&engine_label);
        let engines = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(
                NSPoint::new(THEME_RADIO_X - 3.0, 139.0),
                NSSize::new(180.0, 28.0),
            ),
            false,
        );
        let current_engine = search_engine();
        for (index, engine) in SearchEngine::ALL.into_iter().enumerate() {
            engines.addItemWithTitle(&NSString::from_str(engine.name()));
            if engine == current_engine {
                engines.selectItemAtIndex(isize::try_from(index).unwrap_or(0));
            }
        }
        engines.set_target_action(self, sel!(searchEngineChanged:));
        content.addSubview(&engines);

        let theme_label = NSTextField::labelWithString(&NSString::from_str("テーマ:"), mtm);
        theme_label.setFrame(NSRect::new(
            NSPoint::new(20.0, 108.0),
            NSSize::new(110.0, 20.0),
        ));
        theme_label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&theme_label);
        let current = Theme::load();
        let mut x = THEME_RADIO_X;
        for theme in Theme::ALL {
            let radio = radio_button(mtm, theme.title(), self, sel!(themeChanged:));
            radio.setTag(theme.tag());
            radio.setState(if theme == current {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            radio.setFrame(NSRect::new(
                NSPoint::new(x, 108.0),
                NSSize::new(THEME_RADIO_WIDTH, 20.0),
            ));
            content.addSubview(&radio);
            x += THEME_RADIO_WIDTH;
        }

        // 閲覧データ（キャッシュ、Cookie とサイトのデータ）の消去
        let data_label = NSTextField::labelWithString(&NSString::from_str("閲覧データ:"), mtm);
        data_label.setFrame(NSRect::new(
            NSPoint::new(20.0, 72.0),
            NSSize::new(110.0, 20.0),
        ));
        data_label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&data_label);
        let buttons = [
            ("キャッシュを消去…", sel!(clearCache:), 64.0),
            ("Cookie とサイトのデータを消去…", sel!(clearSiteData:), 30.0),
        ];
        for (title, action, y) in buttons {
            let button = button(mtm, title, self, action);
            button.sizeToFit();
            button.setFrameOrigin(NSPoint::new(134.0, y));
            content.addSubview(&button);
        }
        window.center();
        window
    }
    /// 設定ウィンドウの「翻訳」の行（ページの翻訳に使うもの）
    fn add_translation_row(&self, content: &objc2_app_kit::NSView) {
        let mtm = self.mtm();
        let label = NSTextField::labelWithString(&NSString::from_str("翻訳:"), mtm);
        label.setFrame(NSRect::new(
            NSPoint::new(20.0, 252.0),
            NSSize::new(110.0, 20.0),
        ));
        label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&label);
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(
                NSPoint::new(THEME_RADIO_X - 3.0, 247.0),
                NSSize::new(250.0, 28.0),
            ),
            false,
        );
        let current = translation_engine();
        for (index, engine) in TranslationEngine::ALL.into_iter().enumerate() {
            popup.addItemWithTitle(&NSString::from_str(engine.title()));
            if engine == current {
                popup.selectItemAtIndex(isize::try_from(index).unwrap_or(0));
            }
        }
        popup.set_target_action(self, sel!(translationEngineChanged:));
        content.addSubview(&popup);
    }

    /// 設定ウィンドウの「使っていないタブをスリープ」の行
    fn add_tab_sleep_row(&self, content: &objc2_app_kit::NSView) {
        let mtm = self.mtm();
        let label = NSTextField::labelWithString(&NSString::from_str("タブ:"), mtm);
        label.setFrame(NSRect::new(
            NSPoint::new(20.0, 216.0),
            NSSize::new(110.0, 20.0),
        ));
        label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&label);
        // SAFETY: target と action は渡さず（nil）、すぐ下で set_target_action で設定する
        let checkbox = unsafe {
            objc2_app_kit::NSButton::checkboxWithTitle_target_action(
                &NSString::from_str("使っていないタブを 30 分でスリープ"),
                None,
                None,
                mtm,
            )
        };
        checkbox.setState(if super::tab_sleep::enabled() {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        checkbox.set_target_action(self, sel!(tabSleepChanged:));
        checkbox.setFrame(NSRect::new(
            NSPoint::new(THEME_RADIO_X, 215.0),
            NSSize::new(260.0, 22.0),
        ));
        content.addSubview(&checkbox);
    }

    /// 設定ウィンドウの「広告とトラッカーをブロック」の行
    fn add_content_blocking_row(&self, content: &objc2_app_kit::NSView) {
        let mtm = self.mtm();
        // 広告とトラッカーのブロック
        let blocking_label =
            NSTextField::labelWithString(&NSString::from_str("プライバシー:"), mtm);
        blocking_label.setFrame(NSRect::new(
            NSPoint::new(20.0, 180.0),
            NSSize::new(110.0, 20.0),
        ));
        blocking_label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&blocking_label);
        // SAFETY: target と action は渡さず（nil）、すぐ下で set_target_action で設定する
        let blocking = unsafe {
            objc2_app_kit::NSButton::checkboxWithTitle_target_action(
                &NSString::from_str("広告とトラッカーをブロック"),
                None,
                None,
                mtm,
            )
        };
        blocking.setState(if crate::content_blocker::enabled() {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        blocking.set_target_action(self, sel!(contentBlockingChanged:));
        blocking.setFrame(NSRect::new(
            NSPoint::new(THEME_RADIO_X, 179.0),
            NSSize::new(240.0, 22.0),
        ));
        content.addSubview(&blocking);
    }
}
