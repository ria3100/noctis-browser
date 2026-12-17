// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定。別のウィンドウにせず、本体のウィンドウの上に重ねて出す。
//!
//! 開くと、ツールバーの下に重ね、サイドバーの位置に設定の分類（一般・外観・タブ・プライバシー・拡張機能・サイトの許可）、
//! ページの板の位置にその分類の設定を出す。分類の列の右上の × か Esc で閉じて、タブの表示に戻る。
//! 開いている間、アドレスバーには `noctis://settings/<分類>` を出す。アドレスバーにこの URL を入れても開ける。
//! 設定は見出しの下の角丸の枠にまとめ、1 行ずつ「名前（と説明）」を左、操作を右に置く。
//! 入れる・切るはスイッチ、選ぶものはポップアップ、消去などはボタン。
//! 「サイトの許可」は表なので、枠ではなく一覧（`site_permissions_window.rs`）をそのまま出す。

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSLayoutConstraintOrientation, NSPopUpButton, NSResponder,
    NSScrollView, NSStackView, NSSwitch, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectView, NSWindow,
};
use objc2_foundation::{NSEdgeInsets, NSObject, NSSize, NSString};

use super::WindowController;
use super::address_bar::ADDRESS_BAR_FILL_ALPHA;
use super::layout::{PAGE_CORNER_RADIUS, PAGE_MARGIN};
use super::settings::{Theme, TranslationEngine, search_engine, translation_engine};
use super::sidebar::{ACTIVE_ROW_DARK_FILL_ALPHA, SIDEBAR_WIDTH, TAB_ROW_CORNER_RADIUS};
use crate::cocoa::{TargetAction, button};
use crate::ui::{FlippedView, secondary_symbol_button, symbol_image};
use objc2_app_kit::NSLayoutConstraint;

/// 分類の列の左右の余白（幅は開くときのサイドバーの幅に合わせる）
const NAV_INSET: f64 = 10.0;

/// 閉じるボタンの右の余白
const NAV_CLOSE_TRAILING: f64 = 14.0;

/// 「設定」の題名の上端・左の余白と文字の大きさ
const NAV_TITLE_TOP: f64 = 14.0;
const NAV_TITLE_LEADING: f64 = 18.0;
const NAV_TITLE_FONT_SIZE: f64 = 17.0;

/// 分類の一覧の上端
const NAV_TOP: f64 = 50.0;

/// 設定の URL の頭（後ろに分類の名前を付ける）
const SETTINGS_URL_PREFIX: &str = "noctis://settings";

/// 分類の 1 行の高さ、行どうしの間
const NAV_ROW_HEIGHT: f64 = 30.0;
const NAV_ROW_SPACING: f64 = 2.0;

/// 右側の上下左右の余白
const PANE_INSET: f64 = 28.0;
const PANE_TOP: f64 = 24.0;

/// 分類の題名の文字の大きさ、見出しの文字の大きさ、見出しと枠の間、枠どうしの間
const PANE_TITLE_FONT_SIZE: f64 = 20.0;
const SECTION_TITLE_FONT_SIZE: f64 = 13.0;
const SECTION_TITLE_GAP: f64 = 6.0;
const SECTION_SPACING: f64 = 22.0;

/// 「サイトの許可」の一覧の上端（題名の下）
const PERMISSIONS_TOP: f64 = 64.0;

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

/// 枠の最小の幅（枠は右側の板の幅いっぱいに広げる。板が狭くてもこれより縮めない）
const CARD_MIN_WIDTH: f64 = 480.0;

/// 設定の分類
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pane {
    General,
    Appearance,
    Tabs,
    Agent,
    Privacy,
    Extensions,
    SitePermissions,
}

impl Pane {
    const ALL: [Self; 7] = [
        Self::General,
        Self::Appearance,
        Self::Tabs,
        Self::Agent,
        Self::Privacy,
        Self::Extensions,
        Self::SitePermissions,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::General => "一般",
            Self::Appearance => "外観",
            Self::Tabs => "タブ",
            Self::Agent => "エージェント",
            Self::Privacy => "プライバシー",
            Self::Extensions => "拡張機能",
            Self::SitePermissions => "サイトの許可",
        }
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::General => "gearshape",
            Self::Appearance => "paintpalette",
            Self::Tabs => "square.on.square",
            Self::Agent => "sparkles",
            Self::Privacy => "hand.raised",
            Self::Extensions => "puzzlepiece.extension",
            Self::SitePermissions => "checkmark.shield",
        }
    }

    /// URL の中の分類の名前（`noctis://settings/<slug>`）
    fn slug(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Tabs => "tabs",
            Self::Agent => "agent",
            Self::Privacy => "privacy",
            Self::Extensions => "extensions",
            Self::SitePermissions => "site-permissions",
        }
    }

    fn url(self) -> String {
        format!("{SETTINGS_URL_PREFIX}/{}", self.slug())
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

/// アドレスバーの入力が設定の URL なら、開く分類を返す（`noctis://settings` だけや、知らない分類は一般）。
/// 設定の URL でなければ None
pub(crate) fn parse_settings_url(input: &str) -> Option<Pane> {
    let input = input.trim();
    let rest = input
        .get(..SETTINGS_URL_PREFIX.len())
        .filter(|head| head.eq_ignore_ascii_case(SETTINGS_URL_PREFIX))
        .map(|_| &input[SETTINGS_URL_PREFIX.len()..])?;
    let slug = match rest.strip_prefix('/') {
        Some(slug) => slug.trim_end_matches('/'),
        None if rest.is_empty() => "",
        None => return None,
    };
    Some(
        Pane::ALL
            .into_iter()
            .find(|pane| pane.slug().eq_ignore_ascii_case(slug))
            .unwrap_or(Pane::General),
    )
}

define_class!(
    /// 設定を出すときにウィンドウの中身の上に重ねるビュー（下のタブやページへのクリックを止め、Esc で閉じる）
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSettingsOverlay"]
    pub(crate) struct SettingsOverlay;

    unsafe impl NSObjectProtocol for SettingsOverlay {}

    impl SettingsOverlay {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel_operation(&self, _sender: Option<&AnyObject>) {
            if let Some(controller) = super::controller_for_view(self) {
                controller.close_settings();
            }
        }
    }
);

/// 設定の部品（選んだ分類で右側を作り直すのに使う）
pub(crate) struct SettingsUi {
    overlay: Retained<SettingsOverlay>,
    /// 重ねたビューの背面（ウィンドウがアクティブかで透け具合を変える）
    backdrop: Retained<NSVisualEffectView>,
    /// 分類の列の幅（開くときにサイドバーの幅に合わせる）
    nav_width: Retained<NSLayoutConstraint>,
    /// 分類の行（背景と、中のボタン）。Pane::ALL と同じ順
    nav: Vec<(Retained<NSBox>, Retained<NSButton>)>,
    /// 右側の板の中身
    plate: Retained<NSView>,
    /// 右側のスクロール（「サイトの許可」のときは隠す）
    scroll: Retained<NSScrollView>,
    /// 右側のスクロールの中身
    document: Retained<FlippedView>,
    /// 「サイトの許可」の題名と一覧（初めて選んだときに作る）
    permissions: RefCell<
        Option<(
            Retained<NSView>,
            crate::site_permissions_window::SitePermissionsPage,
        )>,
    >,
    /// 選んでいる分類
    pane: Cell<Pane>,
    /// いまの枠の幅（右側の板の幅から決める）
    card_width: Cell<f64>,
    /// 行の説明と、その行の操作の幅（枠の幅が変わったら折り返す幅を直す）
    descriptions: RefCell<Vec<(Retained<NSTextField>, f64)>>,
}

/// 枠の中の 1 行
pub(super) struct Row {
    pub(super) title: String,
    pub(super) description: Option<String>,
    pub(super) control: Retained<NSView>,
}

/// 行の説明を折り返す幅（枠の幅から、行の左右の余白・名前と操作の間・操作の幅を引く）
fn description_width(card_width: f64, control_width: f64) -> f64 {
    card_width - ROW_HORIZONTAL_INSET * 2.0 - ROW_SPACING - control_width
}

/// ビューを親の四辺に付ける（`insets` は上・左・下・右の余白）
fn pin(view: &NSView, parent: &NSView, insets: (f64, f64, f64, f64)) {
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        view.topAnchor()
            .constraintEqualToAnchor_constant(&parent.topAnchor(), insets.0),
        view.leadingAnchor()
            .constraintEqualToAnchor_constant(&parent.leadingAnchor(), insets.1),
        view.bottomAnchor()
            .constraintEqualToAnchor_constant(&parent.bottomAnchor(), -insets.2),
        view.trailingAnchor()
            .constraintEqualToAnchor_constant(&parent.trailingAnchor(), -insets.3),
    ] {
        constraint.setActive(true);
    }
}

impl WindowController {
    /// 設定を重ねるビューを作る（初めて開くときに 1 回）
    fn make_settings_ui(&self) -> SettingsUi {
        let mtm = self.mtm();
        // SAFETY: SettingsOverlay は NSView の子クラスで、init で使える状態になる
        let overlay: Retained<SettingsOverlay> =
            unsafe { msg_send![SettingsOverlay::alloc(mtm), init] };
        // 背面はツールバーやサイドバーと同じぼかし
        let backdrop = crate::ui::chrome_backdrop(mtm);
        overlay.addSubview(&backdrop);
        pin(&backdrop, &overlay, (0.0, 0.0, 0.0, 0.0));

        // 左: 閉じるボタン・「設定」・分類
        let nav_column = NSView::new(mtm);
        nav_column.setTranslatesAutoresizingMaskIntoConstraints(false);
        overlay.addSubview(&nav_column);
        self.make_settings_nav_header(&nav_column);
        let nav = self.make_settings_nav(&nav_column);

        // 右: ページの板と同じ角丸の板
        let plate_box = NSBox::new(mtm);
        plate_box.setBoxType(NSBoxType::Custom);
        plate_box.setTitlePosition(NSTitlePosition::NoTitle);
        plate_box.setBorderWidth(0.0);
        plate_box.setCornerRadius(PAGE_CORNER_RADIUS);
        plate_box.setFillColor(&NSColor::windowBackgroundColor());
        plate_box.setContentViewMargins(NSSize::new(0.0, 0.0));
        plate_box.setTranslatesAutoresizingMaskIntoConstraints(false);
        overlay.addSubview(&plate_box);
        let plate = plate_box.contentView().expect("NSBox has a content view");

        let scroll = NSScrollView::new(mtm);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        // SAFETY: FlippedView は NSView の子クラスで、init で使える状態になる
        let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        scroll.setDocumentView(Some(&document));
        plate.addSubview(&scroll);
        pin(&scroll, &plate, (0.0, 0.0, 0.0, 0.0));
        let clip = scroll.contentView();
        let nav_width = nav_column
            .widthAnchor()
            .constraintEqualToConstant(SIDEBAR_WIDTH);
        nav_width.setActive(true);
        for constraint in [
            nav_column
                .leadingAnchor()
                .constraintEqualToAnchor(&overlay.leadingAnchor()),
            nav_column
                .topAnchor()
                .constraintEqualToAnchor(&overlay.topAnchor()),
            nav_column
                .bottomAnchor()
                .constraintEqualToAnchor(&overlay.bottomAnchor()),
            plate_box
                .leadingAnchor()
                .constraintEqualToAnchor(&nav_column.trailingAnchor()),
            // 上端はページの板と同じく、ツールバーにくっつける
            plate_box
                .topAnchor()
                .constraintEqualToAnchor(&overlay.topAnchor()),
            plate_box
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&overlay.bottomAnchor(), -PAGE_MARGIN),
            plate_box
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&overlay.trailingAnchor(), -PAGE_MARGIN),
            // 中身は枠の幅に決め、右側の中央に置く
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
        SettingsUi {
            overlay,
            backdrop,
            nav_width,
            nav,
            plate,
            scroll,
            document,
            permissions: RefCell::new(None),
            pane: Cell::new(Pane::General),
            card_width: Cell::new(CARD_MIN_WIDTH),
            descriptions: RefCell::new(Vec::new()),
        }
    }

    /// 分類の列の上端（「設定」の題名と、右上の閉じるボタン）
    fn make_settings_nav_header(&self, column: &NSView) {
        let mtm = self.mtm();
        let close =
            secondary_symbol_button(mtm, "xmark", "設定を閉じる", self, sel!(closeSettings:));
        close.setToolTip(Some(&NSString::from_str("設定を閉じる（Esc）")));
        column.addSubview(&close);
        let title = NSTextField::labelWithString(&NSString::from_str("設定"), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(NAV_TITLE_FONT_SIZE)));
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        column.addSubview(&title);
        for constraint in [
            close
                .centerYAnchor()
                .constraintEqualToAnchor(&title.centerYAnchor()),
            close
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&column.trailingAnchor(), -NAV_CLOSE_TRAILING),
            title
                .topAnchor()
                .constraintEqualToAnchor_constant(&column.topAnchor(), NAV_TITLE_TOP),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&column.leadingAnchor(), NAV_TITLE_LEADING),
        ] {
            constraint.setActive(true);
        }
    }

    /// 分類の行（「サイトの許可」の前に区切り線）
    fn make_settings_nav(&self, column: &NSView) -> Vec<(Retained<NSBox>, Retained<NSButton>)> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(NAV_ROW_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        column.addSubview(&stack);
        for constraint in [
            stack
                .topAnchor()
                .constraintEqualToAnchor_constant(&column.topAnchor(), NAV_TOP),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&column.leadingAnchor(), NAV_INSET),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&column.trailingAnchor(), -NAV_INSET),
        ] {
            constraint.setActive(true);
        }
        let mut rows = Vec::new();
        for pane in Pane::ALL {
            if pane == Pane::SitePermissions {
                let separator = NSBox::new(mtm);
                separator.setBoxType(NSBoxType::Separator);
                stack.addArrangedSubview(&separator);
                separator
                    .widthAnchor()
                    .constraintEqualToAnchor(&stack.widthAnchor())
                    .setActive(true);
            }
            let (row, button) = self.make_nav_row(pane.title(), pane.symbol());
            button.setTag(pane.tag());
            stack.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor(&stack.widthAnchor())
                .setActive(true);
            rows.push((row, button));
        }
        rows
    }

    /// 分類の 1 行（選んでいるときにサイドバーの表示中のタブと同じく塗る背景と、アイコンと名前のボタン）
    fn make_nav_row(&self, title: &str, symbol: &str) -> (Retained<NSBox>, Retained<NSButton>) {
        let mtm = self.mtm();
        let row = NSBox::new(mtm);
        row.setBoxType(NSBoxType::Custom);
        row.setTitlePosition(NSTitlePosition::NoTitle);
        row.setBorderWidth(0.0);
        row.setCornerRadius(TAB_ROW_CORNER_RADIUS);
        row.setFillColor(&NSColor::clearColor());
        row.setContentViewMargins(NSSize::new(0.0, 0.0));
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        let button = button(mtm, title, self, sel!(settingsPaneSelected:));
        button.setBordered(false);
        button.setImage(symbol_image(symbol, title).as_deref());
        button.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageLeading);
        button.setAlignment(objc2_app_kit::NSTextAlignment::Left);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = row.contentView().expect("NSBox has a content view");
        inner.addSubview(&button);
        for constraint in [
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
        ] {
            constraint.setActive(true);
        }
        (row, button)
    }

    /// 設定を開いて「エージェント」を選ぶ（エージェントのカラムの歯車）
    pub(crate) fn open_agent_settings(&self) {
        self.open_settings(Some(Pane::Agent));
    }

    /// 設定を開いているか
    pub(crate) fn settings_visible(&self) -> bool {
        self.ivars().settings_visible.get()
    }

    /// 設定を開く（ツールバーの下に重ねる）。`pane` を選ぶ（None なら前に選んでいたもの）
    pub(crate) fn open_settings(&self, pane: Option<Pane>) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let ui = ivars.settings_ui.get_or_init(|| self.make_settings_ui());
        if !ivars.settings_visible.get() {
            ivars.settings_visible.set(true);
            // 分類の列はサイドバーと同じ幅（コンパクトや隠しているときも、名前が読める幅）
            ui.nav_width
                .setConstant(ivars.sidebar_width.get().max(SIDEBAR_WIDTH));
            // いちばん上に重ねる
            root.addSubview(&ui.overlay);
            self.layout_content();
            self.refresh_chrome_backdrop_for_settings();
            window.makeFirstResponder(Some(&*ui.overlay));
        }
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        self.show_settings_pane(pane.unwrap_or_else(|| ui.pane.get()));
    }

    /// 設定を閉じて、タブの表示に戻る
    pub(crate) fn close_settings(&self) {
        let ivars = self.ivars();
        if !ivars.settings_visible.get() {
            return;
        }
        ivars.settings_visible.set(false);
        if let Some(ui) = ivars.settings_ui.get() {
            ui.overlay.removeFromSuperview();
        }
        self.layout_content();
        self.refresh_active_tab_info(super::tabs::AddressText::Replace);
        if let Some(window) = ivars.window.get() {
            match self.active_web_view() {
                Some(web_view) => window.makeFirstResponder(Some(&web_view)),
                None => window.makeFirstResponder(None),
            };
        }
    }

    /// 重ねたビューを、ツールバーの下いっぱいに置く（`height` はツールバーの下の高さ）
    pub(super) fn layout_settings_overlay(&self, width: f64, height: f64) {
        if !self.settings_visible() {
            return;
        }
        if let Some(ui) = self.ivars().settings_ui.get() {
            ui.overlay.setFrame(objc2_foundation::NSRect::new(
                objc2_foundation::NSPoint::new(0.0, 0.0),
                NSSize::new(width, height),
            ));
            let card_width = Self::settings_card_width(ui);
            if (card_width - ui.card_width.get()).abs() >= 1.0 {
                ui.card_width.set(card_width);
                for (description, control_width) in ui.descriptions.borrow().iter() {
                    description
                        .setPreferredMaxLayoutWidth(description_width(card_width, *control_width));
                }
            }
        }
    }

    /// 右側の板の幅から決めた枠の幅
    fn settings_card_width(ui: &SettingsUi) -> f64 {
        ui.overlay.layoutSubtreeIfNeeded();
        (ui.plate.bounds().size.width - PANE_INSET * 2.0).max(CARD_MIN_WIDTH)
    }

    /// 設定を開いている間の、アドレスバーとウィンドウタイトル
    pub(super) fn show_settings_address(&self) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        let pane = ui.pane.get();
        if let Some(address_bar) = self.ivars().address_bar.get() {
            address_bar.setStringValue(&NSString::from_str(&pane.url()));
        }
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(&format!("設定 - {}", pane.title())));
        }
    }

    /// 重ねたビューの背面を、ウィンドウがアクティブかどうかに合わせる
    pub(crate) fn refresh_chrome_backdrop_for_settings(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if let Some(ui) = self.ivars().settings_ui.get() {
            let active = window.isKeyWindow() || window.isMainWindow();
            crate::ui::set_chrome_backdrop_active(&ui.backdrop, active);
        }
    }

    /// 設定を開いて、拡張機能を選ぶ
    pub(crate) fn show_extension_settings(&self) {
        self.open_settings(Some(Pane::Extensions));
    }

    /// 拡張機能を表示しているなら、作り直す（拡張を入れた・外した・切り替えたとき）
    pub(crate) fn refresh_extension_settings(&self) {
        self.refresh_settings_pane(Pane::Extensions);
    }

    /// 設定を開いて `pane` を表示しているなら、作り直す（スクロールの位置は保つ）
    pub(crate) fn refresh_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        if !self.settings_visible() || ui.pane.get() != pane {
            return;
        }
        let origin = ui.scroll.contentView().bounds().origin;
        self.show_settings_pane(pane);
        ui.document.layoutSubtreeIfNeeded();
        ui.scroll.contentView().scrollToPoint(origin);
        ui.scroll.reflectScrolledClipView(&ui.scroll.contentView());
    }

    /// 設定からシートやパネルを出す先（設定を開いている本体のウィンドウ）
    pub(crate) fn settings_window(&self) -> Option<Retained<NSWindow>> {
        if self.settings_visible() {
            self.ivars().window.get().cloned()
        } else {
            None
        }
    }

    /// 分類の行を押した
    pub(crate) fn select_settings_pane(&self, tag: isize) {
        if let Some(pane) = Pane::from_tag(tag) {
            self.show_settings_pane(pane);
        }
    }

    /// 分類を選び、分類の行を塗り分けて、右側をその分類の設定にする
    fn show_settings_pane(&self, pane: Pane) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        ui.pane.set(pane);
        self.show_settings_address();
        for ((row, button), candidate) in ui.nav.iter().zip(Pane::ALL) {
            let selected = candidate == pane;
            let (fill, tint) = if selected {
                (
                    crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ACTIVE_ROW_DARK_FILL_ALPHA),
                    NSColor::labelColor(),
                )
            } else {
                (NSColor::clearColor(), NSColor::secondaryLabelColor())
            };
            row.setFillColor(&fill);
            button.setContentTintColor(Some(&tint));
        }
        let permissions = pane == Pane::SitePermissions;
        ui.scroll.setHidden(permissions);
        if permissions {
            self.show_site_permissions_pane(ui);
            return;
        }
        if let Some((holder, _)) = ui.permissions.borrow().as_ref() {
            holder.setHidden(true);
        }
        for view in &ui.document.subviews() {
            view.removeFromSuperview();
        }
        ui.descriptions.borrow_mut().clear();
        ui.card_width.set(Self::settings_card_width(ui));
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

    /// 右側に「サイトの許可」の題名と一覧を出す（初めてなら作る）。表示中のタブのスペースを出す
    fn show_site_permissions_pane(&self, ui: &SettingsUi) {
        let space = self.library_space();
        let mut permissions = ui.permissions.borrow_mut();
        if let Some((holder, page)) = permissions.as_ref() {
            holder.setHidden(false);
            page.show_space(&space);
            return;
        }
        let mtm = self.mtm();
        let holder = NSView::new(mtm);
        ui.plate.addSubview(&holder);
        pin(&holder, &ui.plate, (0.0, 0.0, 0.0, 0.0));
        let title =
            NSTextField::labelWithString(&NSString::from_str(Pane::SitePermissions.title()), mtm);
        title.setFont(Some(&NSFont::boldSystemFontOfSize(PANE_TITLE_FONT_SIZE)));
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        holder.addSubview(&title);
        let list = NSView::new(mtm);
        holder.addSubview(&list);
        pin(
            &list,
            &holder,
            (PERMISSIONS_TOP, PANE_INSET, PANE_INSET, PANE_INSET),
        );
        for constraint in [
            title
                .topAnchor()
                .constraintEqualToAnchor_constant(&holder.topAnchor(), PANE_TOP),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&holder.leadingAnchor(), PANE_INSET),
        ] {
            constraint.setActive(true);
        }
        // 一覧の中は自動の伸縮で並べるので、置き場所の大きさが決まってから入れる
        ui.overlay.layoutSubtreeIfNeeded();
        let page = crate::site_permissions_window::make_page(mtm, &space);
        page.view.setFrame(list.bounds());
        page.view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        list.addSubview(&page.view);
        *permissions = Some((holder, page));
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

    /// 「外観」の見出しと行（テーマ・サイドバーのウィジェット・時計）
    fn appearance_sections(&self) -> Vec<(Option<String>, Vec<Row>)> {
        vec![
            (
                None,
                vec![Row {
                    title: "テーマ".into(),
                    description: Some("プライベートウィンドウは常にダークです".into()),
                    control: self.theme_popup(),
                }],
            ),
            (
                Some("サイドバーのウィジェット".into()),
                self.widget_settings_rows(),
            ),
            (Some("時計".into()), self.clock_settings_rows()),
        ]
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
            Pane::Appearance => self.appearance_sections(),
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
                (None, self.site_stack_rows()),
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
            Pane::Agent => self.agent_settings_sections(),
            // 表は show_site_permissions_pane で出す
            Pane::SitePermissions => Vec::new(),
            Pane::Privacy => vec![
                (
                    None,
                    vec![Row {
                        title: "広告とトラッカーをブロック".into(),
                        description: Some(
                            "広告・トラッカーを止め、Cookie の同意バナーを隠します（EasyList・EasyPrivacy・EasyList Cookie・AdGuard Japanese の一覧を使い、4 日ごとに取得し直します）。サイトごとの切り替えは、アドレスバーの盾のボタンでできます".into(),
                        ),
                        control: self.settings_switch(
                            crate::content_blocker::enabled(),
                            sel!(contentBlockingChanged:),
                        ),
                    },
                    self.cookie_consent_row()],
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
            let control_width = row.control.fittingSize().width;
            let card_width = self
                .ivars()
                .settings_ui
                .get()
                .map_or(CARD_MIN_WIDTH, |ui| ui.card_width.get());
            description.setPreferredMaxLayoutWidth(description_width(card_width, control_width));
            if let Some(ui) = self.ivars().settings_ui.get() {
                ui.descriptions
                    .borrow_mut()
                    .push((description.clone(), control_width));
            }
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

#[cfg(test)]
mod tests {
    use super::{Pane, parse_settings_url};

    #[test]
    fn parses_settings_urls() {
        assert_eq!(parse_settings_url("noctis://settings"), Some(Pane::General));
        assert_eq!(
            parse_settings_url("noctis://settings/"),
            Some(Pane::General)
        );
        assert_eq!(
            parse_settings_url(" NOCTIS://settings/Privacy/ "),
            Some(Pane::Privacy)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/site-permissions"),
            Some(Pane::SitePermissions)
        );
        assert_eq!(
            parse_settings_url("noctis://settings/unknown"),
            Some(Pane::General)
        );
        assert_eq!(parse_settings_url("noctis://settingsx"), None);
        assert_eq!(parse_settings_url("https://example.com"), None);
        assert_eq!(parse_settings_url("設定"), None);
    }
}
