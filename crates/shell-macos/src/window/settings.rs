// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定ウィンドウ。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSControlStateValueOff, NSControlStateValueOn, NSTextAlignment, NSTextField,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::window::WindowController;

/// 設定「タブの表示」をコンパクト（ファビコンのみ）にしているか（NSUserDefaults のキー）
pub(crate) const DEFAULTS_SIDEBAR_COMPACT: &str = "SidebarCompact";

/// タブ（サイドバー）を隠しているか（NSUserDefaults のキー）
pub(crate) const DEFAULTS_SIDEBAR_HIDDEN: &str = "SidebarHidden";

/// 設定ウィンドウの大きさ
const SETTINGS_WIDTH: f64 = 420.0;
const SETTINGS_HEIGHT: f64 = 190.0;

/// 設定ウィンドウの「タブの表示」のラジオボタンの tag
const TAB_STYLE_NORMAL_TAG: isize = 0;
pub(crate) const TAB_STYLE_COMPACT_TAG: isize = 1;

impl WindowController {
    /// 設定ウィンドウ（タブの表示: 通常 / コンパクト）を作る。
    pub(crate) fn make_settings_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(SETTINGS_WIDTH, SETTINGS_HEIGHT),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            "設定",
        );
        let content = window.contentView().expect("window has a content view");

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
            // SAFETY: target は弱参照。設定ウィンドウを開いた WindowController は設定ウィンドウより長く生きる（閉じたら作り直す）
            let radio = unsafe {
                NSButton::radioButtonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(self),
                    Some(sel!(tabStyleChanged:)),
                    mtm,
                )
            };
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
            // SAFETY: target は弱参照。設定ウィンドウを開いた WindowController は設定ウィンドウより長く生きる（閉じたら作り直す）
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(self),
                    Some(action),
                    mtm,
                )
            };
            button.sizeToFit();
            button.setFrameOrigin(NSPoint::new(134.0, y));
            content.addSubview(&button);
        }
        window.center();
        window
    }
}
