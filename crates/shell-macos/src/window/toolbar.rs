// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ツールバーの項目と「…」メニュー（ズームを含む）。

use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use noctis_core::zoom;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEventModifierFlags, NSFontWeightRegular, NSImage,
    NSImageSymbolConfiguration, NSLayoutAttribute, NSMenu, NSMenuItem, NSStackView,
    NSTextAlignment, NSTextField, NSToolbar, NSToolbarDisplayMode,
    NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem, NSToolbarItemVisibilityPriorityHigh,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSCopying, NSPoint, NSRect, NSSet, NSSize, NSString};

use crate::ui::{OverflowView, symbol_image};
use crate::window::WindowController;
use crate::window::toolbar_button::{ButtonToolbarItem, TOOLBAR_BUTTON_HEIGHT, ToolbarButton};

/// 左のボタンどうしの間隔（Zen と同じく、ボタンの中心が 31pt おきになる）
const TOOLBAR_BUTTON_SPACING: f64 = 2.0;

/// サイドバーのボタンと戻るボタンの間隔（Zen は少し広い）
const SIDEBAR_BUTTON_SPACING: f64 = 5.0;

/// 「…」のメニューとボタンの間隔
pub(crate) const MORE_MENU_GAP: f64 = 4.0;

/// ツールバーのアイコンの大きさ（SF Symbols の pt）。Zen のツールバーのアイコンと同じくらいにする
const TOOLBAR_SYMBOL_POINT_SIZE: f64 = 13.0;

/// ツールバー用の大きさにした SF Symbols の画像
pub(crate) fn toolbar_symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    let image = symbol_image(name, description)?;
    // SAFETY: NSFontWeightRegular は AppKit が定義する変更されない定数で、読むだけ
    let weight = unsafe { NSFontWeightRegular };
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        TOOLBAR_SYMBOL_POINT_SIZE,
        weight,
    );
    image.imageWithSymbolConfiguration(&configuration)
}

/// 左のボタン（サイドバー・戻る・進む・再読み込み）をまとめた項目
pub(crate) const ITEM_NAVIGATION: &str = "noctis.navigation";

/// ボタンの名前（有効・無効の問い合わせに使う）
pub(crate) const ITEM_SIDEBAR: &str = "noctis.sidebar";

pub(crate) const ITEM_BACK: &str = "noctis.back";

pub(crate) const ITEM_FORWARD: &str = "noctis.forward";

pub(crate) const ITEM_ADDRESS: &str = "noctis.address";

pub(crate) const ITEM_RELOAD: &str = "noctis.reload";

pub(crate) const ITEM_MORE: &str = "noctis.more";

pub(crate) const ITEM_BLOCKER: &str = "noctis.blocker";

pub(crate) const ITEM_TRANSLATE: &str = "noctis.translate";

/// 翻訳のボタンのアイコン（訳してあるときは、アクセントカラーで塗る）
const TRANSLATE_SYMBOL: &str = "translate";

/// 広告ブロックのボタンのアイコン（ブロックしている / このサイトでは止めている）
const BLOCKER_ON_SYMBOL: &str = "shield.lefthalf.filled";
const BLOCKER_OFF_SYMBOL: &str = "shield.slash";

/// 「…」メニューのズームの行の幅と、「ズーム」の文字の位置（ほかの項目のタイトルにそろえる）
pub(crate) const ZOOM_MENU_WIDTH: f64 = 320.0;

pub(crate) const ZOOM_MENU_TITLE_X: f64 = 35.0;

pub(crate) fn toolbar_identifiers() -> Retained<NSArray<NSString>> {
    // SAFETY: AppKit が定義する定数を読むだけ。
    let flexible_space = unsafe { NSToolbarFlexibleSpaceItemIdentifier }.copy();
    NSArray::from_retained_slice(&[
        // 左にサイドバー・戻る・進む・再読み込み、中央にアドレスバー、右端に「…」メニュー
        NSString::from_str(ITEM_NAVIGATION),
        flexible_space.clone(),
        NSString::from_str(ITEM_ADDRESS),
        flexible_space,
        NSString::from_str(ITEM_TRANSLATE),
        NSString::from_str(ITEM_BLOCKER),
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
        if identifier.to_string() == ITEM_TRANSLATE {
            return Some(self.make_translate_item(identifier));
        }
        if identifier.to_string() == ITEM_BLOCKER {
            return Some(self.make_blocker_item(identifier));
        }
        if identifier.to_string() == ITEM_ADDRESS {
            let item =
                NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(self.mtm()), identifier);
            let address_box = self.ivars().address_box.get()?;
            // ツールバーは項目の高さを約 23pt に抑えるので、入れ物に入れて上下にはみ出させる
            // （入れ物はツールバーが決めた高さになり、アドレスバーはその中央に置く）
            let container = OverflowView::new(self.mtm());
            container.addSubview(address_box);
            for constraint in [
                address_box
                    .leadingAnchor()
                    .constraintEqualToAnchor(&container.leadingAnchor()),
                address_box
                    .trailingAnchor()
                    .constraintEqualToAnchor(&container.trailingAnchor()),
                address_box
                    .centerYAnchor()
                    .constraintEqualToAnchor(&container.centerYAnchor()),
            ] {
                constraint.setActive(true);
            }
            item.setView(Some(&container));
            item.setLabel(&NSString::from_str("アドレス"));
            item.setVisibilityPriority(NSToolbarItemVisibilityPriorityHigh);
            return Some(item);
        }
        if identifier.to_string() != ITEM_NAVIGATION {
            return None;
        }
        let mtm = self.mtm();
        // 左のボタンを 1 つの項目にまとめ、間隔を Zen にそろえる（別々の項目にすると
        // ツールバーが項目の間に広い余白を入れる）
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(TOOLBAR_BUTTON_SPACING);
        stack.setAlignment(NSLayoutAttribute::CenterY);
        // 高さをボタンにそろえる（そろえないと、ツールバーが縦に伸ばしてボタンが上に寄る）
        stack
            .heightAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_HEIGHT)
            .setActive(true);
        let mut labels = Vec::new();
        for (id, symbol, label, action) in [
            (
                ITEM_SIDEBAR,
                "sidebar.left",
                "タブを表示 / 隠す",
                sel!(toggleTabSidebar:),
            ),
            (ITEM_BACK, "chevron.left", "戻る", sel!(goBack:)),
            (ITEM_FORWARD, "chevron.right", "進む", sel!(goForward:)),
            (
                ITEM_RELOAD,
                "arrow.clockwise",
                "再読み込み",
                sel!(reloadOrStop:),
            ),
        ] {
            let image = toolbar_symbol(symbol, label);
            let button = ToolbarButton::new(mtm, id, image.as_deref(), label, self, action);
            stack.addArrangedSubview(&button);
            if id == ITEM_SIDEBAR {
                // サイドバーのボタンと戻るボタンの間だけ、少し広げる
                stack.setCustomSpacing_afterView(SIDEBAR_BUTTON_SPACING, &button);
            }
            labels.push(label);
        }
        let item = ButtonToolbarItem::new(mtm, identifier, &stack);
        item.setLabel(&NSString::from_str(&labels.join("・")));
        // 枠を付けない（付けると、まとめた全体に Liquid Glass の台が付く）
        item.setBordered(false);
        Some(Retained::into_super(item))
    }

    /// 翻訳のボタン（表示中のページを訳す / 原文に戻す）
    fn make_translate_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let label = "翻訳";
        let image = toolbar_symbol(TRANSLATE_SYMBOL, label);
        let button = ToolbarButton::new(
            mtm,
            ITEM_TRANSLATE,
            image.as_deref(),
            label,
            self,
            sel!(translatePage:),
        );
        let item = ButtonToolbarItem::new(mtm, identifier, &button);
        item.setLabel(&NSString::from_str(label));
        let _ = self.ivars().translate_button.set(button);
        self.refresh_translate_button();
        Retained::into_super(item)
    }

    /// 翻訳のボタンを、表示中のタブの翻訳の状態に合わせる
    pub(crate) fn refresh_translate_button(&self) {
        let Some(button) = self.ivars().translate_button.get() else {
            return;
        };
        let usable = self.active_web_view().is_some();
        let (tint, tip) = match self.active_translation() {
            super::translation::Translation::Original => (None, "ページを翻訳"),
            super::translation::Translation::Translating(_) => (
                Some(NSColor::controlAccentColor()),
                "翻訳しています（押すと原文に戻す）",
            ),
            super::translation::Translation::Translated => {
                (Some(NSColor::controlAccentColor()), "原文を表示")
            }
        };
        button.setContentTintColor(tint.as_deref());
        button.setToolTip(Some(&NSString::from_str(tip)));
        button.setEnabled(usable);
    }

    /// 広告ブロックのボタン（表示中のページのドメインで、ブロックするかを切り替える）
    fn make_blocker_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let label = "広告ブロック";
        let image = toolbar_symbol(BLOCKER_ON_SYMBOL, label);
        let button = ToolbarButton::new(
            mtm,
            ITEM_BLOCKER,
            image.as_deref(),
            label,
            self,
            sel!(toggleSiteContentBlocking:),
        );
        let item = ButtonToolbarItem::new(mtm, identifier, &button);
        item.setLabel(&NSString::from_str(label));
        let _ = self.ivars().blocker_button.set(button);
        self.refresh_blocker_button();
        Retained::into_super(item)
    }

    /// 広告ブロックのボタンを、表示中のページに合わせる
    pub(crate) fn refresh_blocker_button(&self) {
        let Some(button) = self.ivars().blocker_button.get() else {
            return;
        };
        let host = self.active_host();
        let usable = crate::content_blocker::enabled() && host.is_some();
        let off = host.as_deref().is_some_and(|h| {
            crate::content_blocker::is_exception(self.current_space().as_deref(), h)
        });
        let (symbol, tip) = match (usable, off) {
            (false, _) => (
                BLOCKER_ON_SYMBOL,
                "広告ブロック（このページでは使えません）".to_owned(),
            ),
            (true, false) => (
                BLOCKER_ON_SYMBOL,
                format!(
                    "{} で広告とトラッカーをブロックしています（押すと止める）",
                    crate::content_blocker::site_domain(host.as_deref().unwrap_or_default())
                ),
            ),
            (true, true) => (
                BLOCKER_OFF_SYMBOL,
                format!(
                    "{} ではブロックしていません（押すとブロックする）",
                    crate::content_blocker::site_domain(host.as_deref().unwrap_or_default())
                ),
            ),
        };
        button.setImage(toolbar_symbol(symbol, "広告ブロック").as_deref());
        button.setToolTip(Some(&NSString::from_str(&tip)));
        button.setEnabled(usable);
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
            let menu_item = menu_item(mtm, title, action, key);
            menu_item.setKeyEquivalentModifierMask(modifiers);
            menu_item.setImage(symbol_image(symbol, title).as_deref());
            if let Some(action) = action {
                menu_item.set_target_action(self, action);
            }
            menu_item.setEnabled(action.is_some());
            menu.addItem(&menu_item);
        };
        entry("新規タブ", "plus", Some(sel!(newTab:)), "t", command);
        entry(
            "新規ウィンドウ",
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
        entry(
            "設定…",
            "gearshape",
            Some(sel!(showSettings:)),
            ",",
            command,
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        entry(
            "レスポンシブデザインモード",
            "rectangle.and.hand.point.up.left",
            Some(sel!(toggleResponsiveDesignMode:)),
            "r",
            command_option,
        );
        entry(
            "Web インスペクタを表示",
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

        // 左のボタンと同じ見た目のボタンにし、押したらその下にメニューを出す
        let image = toolbar_symbol("ellipsis", "その他");
        let button = ToolbarButton::new(
            mtm,
            ITEM_MORE,
            image.as_deref(),
            "その他",
            self,
            sel!(showMoreMenu:),
        );
        // SAFETY: メニューはボタンが保持し、ボタンより先に解放されない
        unsafe { button.setMenu(Some(&menu)) };
        let item = ButtonToolbarItem::new(mtm, identifier, &button);
        item.setImage(image.as_deref());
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
        let zoom = self.active_web_view().map_or(1.0, |w| w.page_zoom());
        label.setStringValue(&NSString::from_str(&format!("{:.0}%", zoom * 100.0)));
    }

    pub(crate) fn step_zoom(&self, step: zoom::Step) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let current = web_view.page_zoom();
        if let Some(zoom) = zoom::next_level(current, step) {
            web_view.set_page_zoom(zoom);
        }
        self.refresh_zoom_label();
    }
}
