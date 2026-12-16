// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定ウィンドウ。

use crate::cocoa::{button, radio_button};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    NSControlStateValueOff, NSControlStateValueOn, NSTextAlignment, NSTextField, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSUserDefaults};

use crate::window::WindowController;

/// 設定「タブの表示」をコンパクト（ファビコンのみ）にしているか（NSUserDefaults のキー）
pub(crate) const DEFAULTS_SIDEBAR_COMPACT: &str = "SidebarCompact";

/// タブ（サイドバー）を隠しているか（NSUserDefaults のキー）
pub(crate) const DEFAULTS_SIDEBAR_HIDDEN: &str = "SidebarHidden";

/// 設定「テーマ」（NSUserDefaults のキー。値は Theme::key）
const DEFAULTS_THEME: &str = "Theme";

/// 設定ウィンドウの大きさ
const SETTINGS_WIDTH: f64 = 420.0;
const SETTINGS_HEIGHT: f64 = 230.0;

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

/// 設定ウィンドウの「テーマ」のラジオボタン 1 つ分の幅
const THEME_RADIO_WIDTH: f64 = 86.0;

/// 設定ウィンドウの「タブの表示」のラジオボタンの tag
const TAB_STYLE_NORMAL_TAG: isize = 0;
pub(crate) const TAB_STYLE_COMPACT_TAG: isize = 1;

impl WindowController {
    /// 設定ウィンドウ（テーマ、タブの表示、閲覧データの消去）を作る。
    pub(crate) fn make_settings_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(SETTINGS_WIDTH, SETTINGS_HEIGHT),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            "設定",
        );
        let content = window.contentView().expect("window has a content view");

        let theme_label = NSTextField::labelWithString(&NSString::from_str("テーマ:"), mtm);
        theme_label.setFrame(NSRect::new(
            NSPoint::new(20.0, 188.0),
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
                NSPoint::new(x, 188.0),
                NSSize::new(THEME_RADIO_WIDTH, 20.0),
            ));
            content.addSubview(&radio);
            x += THEME_RADIO_WIDTH;
        }

        let label = NSTextField::labelWithString(&NSString::from_str("タブの表示:"), mtm);
        label.setFrame(NSRect::new(
            NSPoint::new(20.0, 144.0),
            NSSize::new(110.0, 20.0),
        ));
        label.setAlignment(NSTextAlignment::Right);
        content.addSubview(&label);

        let compact = self.ivars().sidebar_compact.get();
        let options = [
            (
                TAB_STYLE_NORMAL_TAG,
                "通常（ファビコンとタイトル）",
                !compact,
                144.0,
            ),
            (
                TAB_STYLE_COMPACT_TAG,
                "コンパクト（ファビコンのみ）",
                compact,
                118.0,
            ),
        ];
        for (tag, title, selected, y) in options {
            // 同じ親・同じアクションのラジオボタンは、AppKit が 1 つだけ選べるようにまとめる
            let radio = radio_button(mtm, title, self, sel!(tabStyleChanged:));
            radio.setTag(tag);
            radio.setState(if selected {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            radio.setFrame(NSRect::new(
                NSPoint::new(140.0, y),
                NSSize::new(260.0, 20.0),
            ));
            content.addSubview(&radio);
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
}
