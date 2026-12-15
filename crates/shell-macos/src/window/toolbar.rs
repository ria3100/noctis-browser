// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ツールバーの項目と「…」メニュー（ズームを含む）。

use noctis_core::zoom;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSEventModifierFlags, NSMenu, NSMenuItem, NSMenuToolbarItem, NSTextAlignment,
    NSTextField, NSToolbar, NSToolbarDisplayMode, NSToolbarFlexibleSpaceItemIdentifier,
    NSToolbarItem, NSToolbarItemVisibilityPriorityHigh, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSCopying, NSPoint, NSRect, NSSet, NSSize, NSString};

use crate::ui::symbol_image;
use crate::window::WindowController;

pub(crate) const ITEM_SIDEBAR: &str = "noctis.sidebar";

pub(crate) const ITEM_BACK: &str = "noctis.back";

pub(crate) const ITEM_FORWARD: &str = "noctis.forward";

pub(crate) const ITEM_ADDRESS: &str = "noctis.address";

pub(crate) const ITEM_RELOAD: &str = "noctis.reload";

pub(crate) const ITEM_MORE: &str = "noctis.more";

/// 「…」メニューのズームの行の幅と、「ズーム」の文字の位置（ほかの項目のタイトルにそろえる）
pub(crate) const ZOOM_MENU_WIDTH: f64 = 320.0;

pub(crate) const ZOOM_MENU_TITLE_X: f64 = 35.0;

pub(crate) fn toolbar_identifiers() -> Retained<NSArray<NSString>> {
    // SAFETY: AppKit が定義する定数を読むだけ。
    let flexible_space = unsafe { NSToolbarFlexibleSpaceItemIdentifier }.copy();
    NSArray::from_retained_slice(&[
        // 左にサイドバー・戻る・進む・再読み込み、中央にアドレスバー、右端に「…」メニュー
        NSString::from_str(ITEM_SIDEBAR),
        NSString::from_str(ITEM_BACK),
        NSString::from_str(ITEM_FORWARD),
        NSString::from_str(ITEM_RELOAD),
        flexible_space.clone(),
        NSString::from_str(ITEM_ADDRESS),
        flexible_space,
        NSString::from_str(ITEM_MORE),
    ])
}

impl WindowController {
    /// ツールバーを作ってウィンドウに付ける（項目は make_toolbar_item で作る）
    pub(super) fn make_toolbar(&self, window: &NSWindow) {
        let mtm = self.mtm();
        let toolbar = NSToolbar::initWithIdentifier(
            NSToolbar::alloc(mtm),
            &NSString::from_str("noctis.main"),
        );
        toolbar.setDelegate(Some(ProtocolObject::from_ref(self)));
        toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
        toolbar.setCenteredItemIdentifiers(&NSSet::from_retained_slice(&[NSString::from_str(
            ITEM_ADDRESS,
        )]));
        window.setToolbar(Some(&toolbar));
        let _ = self.ivars().toolbar.set(toolbar);
    }

    pub(crate) fn make_toolbar_item(
        &self,
        identifier: &NSString,
    ) -> Option<Retained<NSToolbarItem>> {
        if identifier.to_string() == ITEM_MORE {
            return Some(self.make_more_menu_item(identifier));
        }
        let item =
            NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(self.mtm()), identifier);
        let button = |symbol: &str, label: &str, action: Sel| {
            item.setImage(symbol_image(symbol, label).as_deref());
            item.setLabel(&NSString::from_str(label));
            item.setToolTip(Some(&NSString::from_str(label)));
            item.setBordered(true);
            // SAFETY: target は弱参照。self（WindowController）はウィンドウが閉じるまで一覧（registry）が持っている。action は self が持つメソッド
            unsafe {
                item.setTarget(Some(self));
                item.setAction(Some(action));
            }
        };
        match identifier.to_string().as_str() {
            ITEM_SIDEBAR => {
                button("sidebar.left", "タブを表示 / 隠す", sel!(toggleTabSidebar:));
                // 戻る・進むと同じ先頭のまとまりに入れ、その左端に置く
                item.setNavigational(true);
            }
            ITEM_BACK => {
                button("chevron.left", "戻る", sel!(goBack:));
                item.setNavigational(true);
            }
            ITEM_FORWARD => {
                button("chevron.right", "進む", sel!(goForward:));
                item.setNavigational(true);
            }
            ITEM_RELOAD => button("arrow.clockwise", "再読み込み", sel!(reloadOrStop:)),
            ITEM_ADDRESS => {
                let address_box = self.ivars().address_box.get()?;
                item.setView(Some(address_box));
                item.setLabel(&NSString::from_str("アドレス"));
                item.setVisibilityPriority(NSToolbarItemVisibilityPriorityHigh);
            }
            _ => return None,
        }
        Some(item)
    }

    /// 右端の「…」ボタン（押すとメニューを出す）。
    pub(crate) fn make_more_menu_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        // 開くたびにズームの倍率を表示中のタブに合わせる
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        // 未実装の項目を確実に押せない表示にするため、有効・無効は自分で決める
        menu.setAutoenablesItems(false);
        let command = NSEventModifierFlags::Command;
        let command_option = NSEventModifierFlags::Command | NSEventModifierFlags::Option;
        // (タイトル, アイコン, アクション, キー, 修飾キー)。アクションが None の項目は未実装で、押せない表示になる
        let entry = |title: &str,
                     symbol: &str,
                     action: Option<Sel>,
                     key: &str,
                     modifiers: NSEventModifierFlags| {
            // SAFETY: action は self が持つメソッド（または None）。項目は作ったばかり
            let menu_item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    action,
                    &NSString::from_str(key),
                )
            };
            menu_item.setKeyEquivalentModifierMask(modifiers);
            menu_item.setImage(symbol_image(symbol, title).as_deref());
            if action.is_some() {
                // SAFETY: target は弱参照。self（WindowController）はウィンドウが閉じるまで一覧（registry）が持っている
                unsafe { menu_item.setTarget(Some(self)) };
            }
            menu_item.setEnabled(action.is_some());
            menu.addItem(&menu_item);
        };
        entry("新しいタブ", "plus", Some(sel!(newTab:)), "t", command);
        entry(
            "新しいウィンドウ",
            "macwindow",
            Some(sel!(newWindow:)),
            "n",
            command,
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry(
            "履歴",
            "clock.arrow.circlepath",
            Some(sel!(showHistory:)),
            "y",
            command,
        );
        entry(
            "ブックマーク",
            "bookmark",
            Some(sel!(showBookmarks:)),
            "b",
            command_option,
        );
        entry(
            "ダウンロード",
            "arrow.down.circle",
            Some(sel!(showDownloads:)),
            "l",
            command_option,
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let zoom = NSMenuItem::new(mtm);
        zoom.setView(Some(&self.make_zoom_menu_view()));
        menu.addItem(&zoom);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry("設定", "gearshape", Some(sel!(showSettings:)), ",", command);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry(
            "レスポンシブデザインモード",
            "rectangle.and.hand.point.up.left",
            None,
            "",
            command,
        );
        entry(
            "DevTools",
            "wrench.and.screwdriver",
            Some(sel!(showWebInspector:)),
            "i",
            command_option,
        );
        entry(
            "ターミナル",
            "terminal",
            Some(sel!(toggleTerminal:)),
            "`",
            NSEventModifierFlags::Control,
        );

        let item =
            NSMenuToolbarItem::initWithItemIdentifier(NSMenuToolbarItem::alloc(mtm), identifier);
        item.setMenu(&menu);
        item.setShowsIndicator(false);
        item.setImage(symbol_image("ellipsis", "その他").as_deref());
        item.setLabel(&NSString::from_str("その他"));
        item.setToolTip(Some(&NSString::from_str("その他")));
        Retained::into_super(item)
    }

    /// 「…」メニューのズームの行（ズーム − 100% + | 全画面）。押してもメニューは閉じない。
    pub(crate) fn make_zoom_menu_view(&self) -> Retained<NSView> {
        let mtm = self.mtm();
        let view = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(ZOOM_MENU_WIDTH, 36.0)),
        );
        let label = NSTextField::labelWithString(&NSString::from_str("ズーム"), mtm);
        label.setFrame(NSRect::new(
            NSPoint::new(ZOOM_MENU_TITLE_X, 8.0),
            NSSize::new(80.0, 20.0),
        ));
        view.addSubview(&label);

        let symbol_button = |symbol: &str, description: &str, action: Sel, x: f64| {
            let button = crate::ui::symbol_button(mtm, symbol, description, self, action);
            button.setToolTip(Some(&NSString::from_str(description)));
            button.setFrame(NSRect::new(NSPoint::new(x, 6.0), NSSize::new(28.0, 24.0)));
            view.addSubview(&button);
        };
        symbol_button("minus", "縮小", sel!(zoomOut:), 140.0);
        let percent = NSTextField::labelWithString(&NSString::from_str("100%"), mtm);
        percent.setAlignment(NSTextAlignment::Center);
        percent.setFrame(NSRect::new(
            NSPoint::new(170.0, 8.0),
            NSSize::new(56.0, 20.0),
        ));
        view.addSubview(&percent);
        let _ = self.ivars().zoom_label.set(percent);
        symbol_button("plus", "拡大", sel!(zoomIn:), 228.0);

        let divider = NSBox::new(mtm);
        divider.setBoxType(NSBoxType::Separator);
        divider.setFrame(NSRect::new(
            NSPoint::new(268.0, 6.0),
            NSSize::new(1.0, 24.0),
        ));
        view.addSubview(&divider);
        symbol_button(
            "arrow.up.left.and.arrow.down.right",
            "フルスクリーン",
            sel!(toggleWindowFullScreen:),
            280.0,
        );
        view
    }

    /// ズームの行の倍率を、表示中のタブの倍率に合わせる。
    pub(crate) fn refresh_zoom_label(&self) {
        let Some(label) = self.ivars().zoom_label.get() else {
            return;
        };
        let zoom = self
            .active_web_view()
            // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
            .map_or(1.0, |w| unsafe { w.pageZoom() });
        label.setStringValue(&NSString::from_str(&format!("{:.0}%", zoom * 100.0)));
    }

    pub(crate) fn step_zoom(&self, step: zoom::Step) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
        let current = unsafe { web_view.pageZoom() };
        if let Some(zoom) = zoom::next_level(current, step) {
            // SAFETY: メインスレッドで、表示中のタブの Web ビューの倍率を変えるだけ
            unsafe { web_view.setPageZoom(zoom) };
        }
        self.refresh_zoom_label();
    }
}
