// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定ウィンドウ（Zen の設定に寄せた形）。
//!
//! 左のサイドバーで分類（一般・外観・タブ・プライバシー）を選び、右にその分類の設定を並べる。
//! 設定は見出しの下の角丸の枠にまとめ、1 行ずつ「名前（と説明）」を左、操作を右に置く。
//! 入れる・切るはスイッチ、選ぶものはポップアップ、消去などはボタン。
//! 「サイトの許可」は別のウィンドウなので、サイドバーでは右に ↗ を付けて、押すとそのウィンドウを開く。

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSImageView, NSLayoutConstraintOrientation, NSPopUpButton, NSScrollView, NSStackView, NSSwitch,
    NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectView, NSWindow,
    NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSEdgeInsets, NSSize, NSString};

use super::WindowController;
use super::settings::{Theme, TranslationEngine, search_engine, translation_engine};
use crate::cocoa::{TargetAction, button};
use crate::ui::{FlippedView, symbol_image};

/// ウィンドウの大きさ
const SETTINGS_WIDTH: f64 = 720.0;
const SETTINGS_HEIGHT: f64 = 500.0;

/// サイドバーの幅と、上の余白（タイトルバーの信号のボタンの下から並べる）、左右の余白
const NAV_WIDTH: f64 = 210.0;
const NAV_TOP: f64 = 52.0;
const NAV_INSET: f64 = 10.0;

/// サイドバーの 1 行の高さ、角の丸み、行どうしの間
const NAV_ROW_HEIGHT: f64 = 30.0;
const NAV_ROW_CORNER_RADIUS: f64 = 7.0;
const NAV_ROW_SPACING: f64 = 2.0;

/// 右側の上下左右の余白
const PANE_INSET: f64 = 24.0;
const PANE_TOP: f64 = 20.0;

/// 分類の題名の文字の大きさ、見出しの文字の大きさ、見出しと枠の間、枠どうしの間
const PANE_TITLE_FONT_SIZE: f64 = 20.0;
const SECTION_TITLE_FONT_SIZE: f64 = 13.0;
const SECTION_TITLE_GAP: f64 = 6.0;
const SECTION_SPACING: f64 = 22.0;

/// 枠の塗り（文字色に対する不透明度）と角の丸み
const CARD_FILL_ALPHA: f64 = 0.05;
const CARD_CORNER_RADIUS: f64 = 10.0;

/// 枠の中の 1 行の最小の高さと、上下・左右の余白、説明の文字の大きさ
const ROW_MIN_HEIGHT: f64 = 44.0;
const ROW_VERTICAL_INSET: f64 = 10.0;
const ROW_HORIZONTAL_INSET: f64 = 14.0;
const ROW_DESCRIPTION_FONT_SIZE: f64 = 11.0;

/// ポップアップの幅
const POPUP_WIDTH: f64 = 200.0;

/// 行の中の、名前と操作の間
const ROW_SPACING: f64 = 16.0;

/// 枠の幅（ウィンドウの幅は変えないので決まる）
const CARD_WIDTH: f64 = SETTINGS_WIDTH - NAV_WIDTH - PANE_INSET * 2.0;

/// 設定の分類
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pane {
    General,
    Appearance,
    Tabs,
    Privacy,
    Extensions,
}

impl Pane {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Appearance,
        Self::Tabs,
        Self::Privacy,
        Self::Extensions,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => "一般",
            Self::Appearance => "外観",
            Self::Tabs => "タブ",
            Self::Privacy => "プライバシー",
            Self::Extensions => "拡張機能",
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Appearance => "paintpalette",
            Self::Tabs => "square.on.square",
            Self::Privacy => "hand.raised",
            Self::Extensions => "puzzlepiece.extension",
        }
    }

    fn tag(self) -> isize {
        let index = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        isize::try_from(index).unwrap_or(0)
    }

    fn from_tag(tag: isize) -> Option<Self> {
        usize::try_from(tag)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }
}

/// 設定ウィンドウの部品（選んだ分類で右側を作り直すのに使う）
pub(crate) struct SettingsUi {
    /// サイドバーの行（背景と、中のボタン）。Pane::ALL と同じ順
    nav: Vec<(Retained<NSBox>, Retained<NSButton>)>,
    /// 右側のスクロールの中身
    document: Retained<FlippedView>,
    /// 選んでいる分類
    pane: Cell<Pane>,
}

/// 枠の中の 1 行
pub(super) struct Row {
    pub(super) title: String,
    pub(super) description: Option<String>,
    pub(super) control: Retained<NSView>,
}

impl WindowController {
    /// 設定ウィンドウを作る
    pub(crate) fn make_settings_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(SETTINGS_WIDTH, SETTINGS_HEIGHT),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::FullSizeContentView,
            "設定",
        );
        // タイトルバーを透かし、サイドバーを上端まで伸ばす（題名は出さない）
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        let content = window.contentView().expect("window has a content view");

        let sidebar = NSVisualEffectView::new(mtm);
        sidebar.setMaterial(NSVisualEffectMaterial::Sidebar);
        sidebar.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        sidebar.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(&sidebar);
        let nav = self.make_settings_nav(&sidebar);

        let scroll = NSScrollView::new(mtm);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        // SAFETY: FlippedView は NSView の子クラスで、init で使える状態になる
        let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        scroll.setDocumentView(Some(&document));
        content.addSubview(&scroll);
        let clip = scroll.contentView();
        for constraint in [
            sidebar
                .leadingAnchor()
                .constraintEqualToAnchor(&content.leadingAnchor()),
            sidebar
                .topAnchor()
                .constraintEqualToAnchor(&content.topAnchor()),
            sidebar
                .bottomAnchor()
                .constraintEqualToAnchor(&content.bottomAnchor()),
            sidebar.widthAnchor().constraintEqualToConstant(NAV_WIDTH),
            scroll
                .leadingAnchor()
                .constraintEqualToAnchor(&sidebar.trailingAnchor()),
            scroll
                .trailingAnchor()
                .constraintEqualToAnchor(&content.trailingAnchor()),
            scroll
                .topAnchor()
                .constraintEqualToAnchor(&content.topAnchor()),
            scroll
                .bottomAnchor()
                .constraintEqualToAnchor(&content.bottomAnchor()),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .trailingAnchor()
                .constraintEqualToAnchor(&clip.trailingAnchor()),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = self.ivars().settings_ui.set(SettingsUi {
            nav,
            document,
            pane: Cell::new(Pane::General),
        });
        self.show_settings_pane(Pane::General);
        window.center();
        window
    }

    /// サイドバーの行（分類と「サイトの許可」）
    fn make_settings_nav(&self, sidebar: &NSView) -> Vec<(Retained<NSBox>, Retained<NSButton>)> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(NAV_ROW_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&stack);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor_constant(&sidebar.topAnchor(), NAV_TOP),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), NAV_INSET),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -NAV_INSET),
        ] {
            constraint.setActive(true);
        }
        let mut rows = Vec::new();
        for pane in Pane::ALL {
            let (row, button) = self.make_nav_row(
                pane.title(),
                pane.symbol(),
                sel!(settingsPaneSelected:),
                false,
            );
            button.setTag(pane.tag());
            stack.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor(&stack.widthAnchor())
                .setActive(true);
            rows.push((row, button));
        }
        // 別のウィンドウを開く行は、区切りの下に ↗ を付けて置く
        let separator = NSBox::new(mtm);
        separator.setBoxType(NSBoxType::Separator);
        stack.addArrangedSubview(&separator);
        separator
            .widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
        let (row, _) = self.make_nav_row(
            "サイトの許可",
            "checkmark.shield",
            sel!(showSitePermissions:),
            true,
        );
        stack.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
        rows
    }

    /// サイドバーの 1 行（選んでいるときにアクセントカラーで塗る背景と、アイコンと名前のボタン）
    fn make_nav_row(
        &self,
        title: &str,
        symbol: &str,
        action: Sel,
        opens_window: bool,
    ) -> (Retained<NSBox>, Retained<NSButton>) {
        let mtm = self.mtm();
        let row = NSBox::new(mtm);
        row.setBoxType(NSBoxType::Custom);
        row.setTitlePosition(NSTitlePosition::NoTitle);
        row.setBorderWidth(0.0);
        row.setCornerRadius(NAV_ROW_CORNER_RADIUS);
        row.setFillColor(&NSColor::clearColor());
        row.setContentViewMargins(NSSize::new(0.0, 0.0));
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        let button = button(mtm, title, self, action);
        button.setBordered(false);
        button.setImage(symbol_image(symbol, title).as_deref());
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        button.setAlignment(objc2_app_kit::NSTextAlignment::Left);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&NSColor::labelColor()));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = row.contentView().expect("NSBox has a content view");
        inner.addSubview(&button);
        let mut constraints = vec![
            row.heightAnchor().constraintEqualToConstant(NAV_ROW_HEIGHT),
            button
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&inner.leadingAnchor(), 8.0),
            button
                .trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            button
                .topAnchor()
                .constraintEqualToAnchor(&inner.topAnchor()),
            button
                .bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
        ];
        if opens_window {
            let arrow = NSImageView::new(mtm);
            arrow.setImage(symbol_image("arrow.up.right", "別のウィンドウで開く").as_deref());
            arrow.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
            arrow.setTranslatesAutoresizingMaskIntoConstraints(false);
            inner.addSubview(&arrow);
            constraints.push(
                arrow
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&inner.trailingAnchor(), -8.0),
            );
            constraints.push(
                arrow
                    .centerYAnchor()
                    .constraintEqualToAnchor(&inner.centerYAnchor()),
            );
        }
        for constraint in constraints {
            constraint.setActive(true);
        }
        (row, button)
    }

    /// 設定ウィンドウを開いて、拡張機能を選ぶ
    pub(crate) fn show_extension_settings(&self) {
        let window = self
            .ivars()
            .settings_window
            .get_or_init(|| self.make_settings_window());
        self.show_settings_pane(Pane::Extensions);
        window.makeKeyAndOrderFront(None);
    }

    /// 拡張機能を表示しているなら、作り直す（拡張を入れた・外した・切り替えたとき）
    pub(crate) fn refresh_extension_settings(&self) {
        let showing = self
            .ivars()
            .settings_ui
            .get()
            .is_some_and(|ui| ui.pane.get() == Pane::Extensions);
        if showing {
            self.show_settings_pane(Pane::Extensions);
        }
    }

    /// 設定ウィンドウ（シートを出す先）
    pub(crate) fn settings_window(&self) -> Option<Retained<NSWindow>> {
        self.ivars().settings_window.get().cloned()
    }

    /// サイドバーで分類を選んだ
    pub(crate) fn select_settings_pane(&self, tag: isize) {
        if let Some(pane) = Pane::from_tag(tag) {
            self.show_settings_pane(pane);
        }
    }

    /// 分類を選び、サイドバーの行を塗り分けて、右側をその分類の設定で作り直す
    fn show_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        ui.pane.set(pane);
        for ((row, button), candidate) in ui.nav.iter().zip(Pane::ALL) {
            let selected = candidate == pane;
            let (fill, tint) = if selected {
                (NSColor::controlAccentColor(), NSColor::whiteColor())
            } else {
                (NSColor::clearColor(), NSColor::labelColor())
            };
            row.setFillColor(&fill);
            button.setContentTintColor(Some(&tint));
        }
        for view in &ui.document.subviews() {
            view.removeFromSuperview();
        }
        let stack = self.settings_pane_view(pane);
        ui.document.addSubview(&stack);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor(&ui.document.topAnchor()),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor(&ui.document.leadingAnchor()),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor(&ui.document.trailingAnchor()),
            stack
                .bottomAnchor()
                .constraintEqualToAnchor(&ui.document.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
    }

    /// 分類の設定を並べたビュー（題名と、見出しごとの枠）
    fn settings_pane_view(&self, pane: Pane) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        stack.setSpacing(SECTION_SPACING);
        stack.setEdgeInsets(NSEdgeInsets {
            top: PANE_TOP,
            left: PANE_INSET,
            bottom: PANE_INSET,
            right: PANE_INSET,
        });
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::from_str(pane.title()), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(PANE_TITLE_FONT_SIZE)));
        stack.addArrangedSubview(&title);
        for (heading, rows) in self.settings_sections(pane) {
            let section = self.settings_section(heading.as_deref(), rows);
            stack.addArrangedSubview(&section);
            section
                .widthAnchor()
                .constraintEqualToAnchor_constant(&stack.widthAnchor(), -PANE_INSET * 2.0)
                .setActive(true);
        }
        stack
    }

    /// 分類ごとの見出しと行
    fn settings_sections(&self, pane: Pane) -> Vec<(Option<String>, Vec<Row>)> {
        match pane {
            Pane::General => vec![
                (
                    Some("検索".into()),
                    vec![Row {
                        title: "検索エンジン".into(),
                        description: Some("アドレスバーに URL 以外を入れたときに使います".into()),
                        control: self.search_engine_popup(),
                    }],
                ),
                (
                    Some("翻訳".into()),
                    vec![Row {
                        title: "ページの翻訳".into(),
                        description: Some(
                            "エージェントを選ぶと、その軽いモデルに頼んで訳します（プライベートウィンドウでは macOS の翻訳）".into(),
                        ),
                        control: self.translation_popup(),
                    }],
                ),
            ],
            Pane::Appearance => vec![(
                None,
                vec![Row {
                    title: "テーマ".into(),
                    description: Some("プライベートウィンドウは常にダークです".into()),
                    control: self.theme_popup(),
                }],
            )],
            Pane::Tabs => vec![
                (
                    None,
                    vec![Row {
                        title: "使っていないタブをスリープ".into(),
                        description: Some(
                            "30 分表示していないタブのページを閉じて、メモリを空けます（表示すると読み込み直します）".into(),
                        ),
                        control: self
                            .settings_switch(super::tab_sleep::enabled(), sel!(tabSleepChanged:)),
                    }],
                ),
                (
                    Some("新しいタブ".into()),
                    vec![
                        Row {
                            title: "ターミナルを開く".into(),
                            description: Some("新しいタブを開くと、そのタブで下部のターミナルも開きます".into()),
                            control: self.settings_switch(
                                super::settings::new_tab_opens_terminal(),
                                sel!(newTabTerminalChanged:),
                            ),
                        },
                        Row {
                            title: "エージェントを開く".into(),
                            description: Some(
                                "新しいタブを開くと、そのタブでエージェントのカラムも開きます（プライベートウィンドウを除く）".into(),
                            ),
                            control: self.settings_switch(
                                super::settings::new_tab_opens_agent(),
                                sel!(newTabAgentChanged:),
                            ),
                        },
                    ],
                ),
            ],
            Pane::Extensions => self.extension_sections(),
            Pane::Privacy => vec![
                (
                    None,
                    vec![Row {
                        title: "広告とトラッカーをブロック".into(),
                        description: Some(
                            "サイトごとの切り替えは、アドレスバーの盾のボタンでできます".into(),
                        ),
                        control: self.settings_switch(
                            crate::content_blocker::enabled(),
                            sel!(contentBlockingChanged:),
                        ),
                    }],
                ),
                (
                    Some("閲覧データ".into()),
                    vec![
                        Row {
                            title: "キャッシュ".into(),
                            description: None,
                            control: self.settings_button("消去…", sel!(clearCache:)),
                        },
                        Row {
                            title: "Cookie とサイトのデータ".into(),
                            description: Some("サイトからログアウトします".into()),
                            control: self.settings_button("消去…", sel!(clearSiteData:)),
                        },
                    ],
                ),
            ],
        }
    }

    /// 見出しと、行をまとめた角丸の枠
    fn settings_section(&self, heading: Option<&str>, rows: Vec<Row>) -> Retained<NSView> {
        let mtm = self.mtm();
        let section = NSStackView::new(mtm);
        section.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        section.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        section.setSpacing(SECTION_TITLE_GAP);
        if let Some(heading) = heading {
            let label = NSTextField::labelWithString(&NSString::from_str(heading), mtm);
            label.setFont(Some(&NSFont::boldSystemFontOfSize(SECTION_TITLE_FONT_SIZE)));
            label.setTextColor(Some(&NSColor::secondaryLabelColor()));
            section.addArrangedSubview(&label);
        }
        let card = NSBox::new(mtm);
        card.setBoxType(NSBoxType::Custom);
        card.setTitlePosition(NSTitlePosition::NoTitle);
        card.setBorderWidth(0.0);
        card.setCornerRadius(CARD_CORNER_RADIUS);
        card.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(CARD_FILL_ALPHA));
        card.setContentViewMargins(NSSize::new(0.0, 0.0));
        card.setTranslatesAutoresizingMaskIntoConstraints(false);
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setSpacing(0.0);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        let count = rows.len();
        for (index, row) in rows.into_iter().enumerate() {
            let view = self.settings_row(&row);
            list.addArrangedSubview(&view);
            view.widthAnchor()
                .constraintEqualToAnchor(&list.widthAnchor())
                .setActive(true);
            // 行の間に区切り線（左右は行の余白だけ空ける）
            if index + 1 < count {
                let separator = NSBox::new(mtm);
                separator.setBoxType(NSBoxType::Separator);
                list.addArrangedSubview(&separator);
                separator
                    .widthAnchor()
                    .constraintEqualToAnchor_constant(
                        &list.widthAnchor(),
                        -ROW_HORIZONTAL_INSET * 2.0,
                    )
                    .setActive(true);
            }
        }
        let inner = card.contentView().expect("NSBox has a content view");
        inner.addSubview(&list);
        section.addArrangedSubview(&card);
        for constraint in [
            list.leadingAnchor()
                .constraintEqualToAnchor(&inner.leadingAnchor()),
            list.trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
            list.bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
            card.widthAnchor()
                .constraintEqualToAnchor(&section.widthAnchor()),
        ] {
            constraint.setActive(true);
        }
        Retained::into_super(section)
    }

    /// 枠の中の 1 行（左に名前と説明、右に操作）
    fn settings_row(&self, row: &Row) -> Retained<NSView> {
        let mtm = self.mtm();
        let title = NSTextField::labelWithString(&NSString::from_str(&row.title), mtm);
        let labels = NSStackView::new(mtm);
        labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        labels.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        labels.setSpacing(2.0);
        labels.addArrangedSubview(&title);
        if let Some(text) = &row.description {
            let description = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
            // 折り返す幅を決めておく（決めないと、折り返した後の高さが正しく出ない）
            let width = CARD_WIDTH
                - ROW_HORIZONTAL_INSET * 2.0
                - ROW_SPACING
                - row.control.fittingSize().width;
            description.setPreferredMaxLayoutWidth(width);
            description.setFont(Some(&NSFont::systemFontOfSize(ROW_DESCRIPTION_FONT_SIZE)));
            description.setTextColor(Some(&NSColor::secondaryLabelColor()));
            description.setContentCompressionResistancePriority_forOrientation(
                250.0,
                NSLayoutConstraintOrientation::Horizontal,
            );
            labels.addArrangedSubview(&description);
        }
        labels.setContentCompressionResistancePriority_forOrientation(
            250.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        // 行の高さは中身（折り返した説明）に合わせて伸ばし、上下左右に余白を空ける
        let line = NSView::new(mtm);
        line.setTranslatesAutoresizingMaskIntoConstraints(false);
        labels.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.control
            .setTranslatesAutoresizingMaskIntoConstraints(false);
        line.addSubview(&labels);
        line.addSubview(&row.control);
        for constraint in [
            line.heightAnchor()
                .constraintGreaterThanOrEqualToConstant(ROW_MIN_HEIGHT),
            labels
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&line.leadingAnchor(), ROW_HORIZONTAL_INSET),
            labels
                .topAnchor()
                .constraintGreaterThanOrEqualToAnchor_constant(
                    &line.topAnchor(),
                    ROW_VERTICAL_INSET,
                ),
            labels
                .bottomAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &line.bottomAnchor(),
                    -ROW_VERTICAL_INSET,
                ),
            labels
                .centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
            labels
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &row.control.leadingAnchor(),
                    -ROW_SPACING,
                ),
            row.control
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&line.trailingAnchor(), -ROW_HORIZONTAL_INSET),
            row.control
                .centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        line
    }

    /// 入れる・切るのスイッチ
    pub(super) fn settings_switch(&self, on: bool, action: Sel) -> Retained<NSView> {
        let switch = NSSwitch::new(self.mtm());
        switch.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        switch.set_target_action(self, action);
        Retained::into_super(Retained::into_super(switch))
    }

    /// 枠の中のボタン
    pub(super) fn settings_button(&self, title: &str, action: Sel) -> Retained<NSView> {
        let button = button(self.mtm(), title, self, action);
        Retained::into_super(Retained::into_super(button))
    }

    /// 項目を並べたポップアップ（`selected` の位置を選んでおく）
    pub(super) fn settings_popup(
        &self,
        items: &[(&str, isize)],
        selected: usize,
        action: Sel,
    ) -> Retained<NSView> {
        let popup = NSPopUpButton::new(self.mtm());
        for (title, tag) in items {
            popup.addItemWithTitle(&NSString::from_str(title));
            if let Some(item) = popup.lastItem() {
                item.setTag(*tag);
            }
        }
        popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        popup.set_target_action(self, action);
        popup
            .widthAnchor()
            .constraintEqualToConstant(POPUP_WIDTH)
            .setActive(true);
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }

    fn search_engine_popup(&self) -> Retained<NSView> {
        let current = search_engine();
        let items: Vec<(&str, isize)> = noctis_core::SearchEngine::ALL
            .iter()
            .map(|engine| (engine.name(), 0))
            .collect();
        let selected = noctis_core::SearchEngine::ALL
            .iter()
            .position(|engine| *engine == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(searchEngineChanged:))
    }

    fn translation_popup(&self) -> Retained<NSView> {
        let current = translation_engine();
        let items: Vec<(&str, isize)> = TranslationEngine::ALL
            .iter()
            .map(|engine| (engine.title(), 0))
            .collect();
        let selected = TranslationEngine::ALL
            .iter()
            .position(|engine| *engine == current)
            .unwrap_or(0);
        self.settings_popup(&items, selected, sel!(translationEngineChanged:))
    }

    fn theme_popup(&self) -> Retained<NSView> {
        let current = Theme::load();
        let items: Vec<(&str, isize)> = Theme::ALL
            .iter()
            .map(|theme| (theme.title(), theme.tag()))
            .collect();
        let selected = Theme::ALL.iter().position(|t| *t == current).unwrap_or(0);
        self.settings_popup(&items, selected, sel!(themeChanged:))
    }
}
