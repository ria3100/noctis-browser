// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーの下部のウィジェット（エージェント・ダウンロード・メディア・時計）。
//!
//! 角丸のカードを縦に並べ、タブの一覧の下に置く。時計のほかは、中身があるときだけ出す
//! （エージェントやターミナルが動いている・確認を待っている、ダウンロード中か終わって間もない、音を出しているタブがある）。
//! どれを出すかと並び順は、設定の「外観」とウィジェットの右クリックのメニューで変えられる。
//! 時計は、行ごとの書式・文字の大きさ・太さと、字体・そろえ方を変えられる。
//! アイコンだけのコンパクト表示と、サイドバーを隠しているときは出さない。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSFontDescriptorSystemDesignMonospaced, NSFontDescriptorSystemDesignRounded,
    NSFontDescriptorSystemDesignSerif, NSFontWeight, NSFontWeightBold, NSFontWeightLight,
    NSFontWeightMedium, NSFontWeightRegular, NSImage, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSMenu, NSPopUpButton, NSStackView, NSSwitch,
    NSTextAlignment, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
    NSWorkspace,
};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSEdgeInsets, NSLocale, NSSize, NSString, NSTimer, NSURL,
    NSUserDefaults,
};
use serde_json::{Value, json};

use super::settings_window::{Pane, Row};
use super::{TabId, WindowController};
use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::ui::{secondary_symbol_button, symbol_image};
use crate::webkit::{is_muted, is_playing_audio, set_muted, tab_label};

/// カードどうしの間と、タブの一覧との間
const WIDGET_SPACING: f64 = 8.0;

/// カードの角の丸みと、塗り（文字色に対する不透明度）
const WIDGET_CORNER_RADIUS: f64 = 10.0;
const WIDGET_FILL_ALPHA: f64 = 0.06;

/// カードの中の余白と、行どうしの間
const WIDGET_INSET: f64 = 10.0;
const WIDGET_ROW_SPACING: f64 = 6.0;

/// カードの見出し・行の名前・行の説明の文字の大きさ
const WIDGET_HEADER_FONT_SIZE: f64 = 11.0;
const WIDGET_TITLE_FONT_SIZE: f64 = 12.0;
const WIDGET_DETAIL_FONT_SIZE: f64 = 10.0;

/// 行のアイコンの大きさと、アイコンと名前の間
const WIDGET_ICON_SIZE: f64 = 16.0;
const WIDGET_ICON_GAP: f64 = 8.0;

/// 1 つのカードに並べる行の最大の数
const WIDGET_MAX_ROWS: usize = 4;

/// 中身を確かめ直す間隔（秒。時計とダウンロードの進み具合もこの間隔で更新する）
const REFRESH_INTERVAL: f64 = 1.0;

/// 行のボタンの tag（カードの番号 × これ + 行の番号）
const ROW_TAG_STRIDE: isize = 1000;

/// 時計の行の数
const CLOCK_LINES: usize = 3;

/// 時計の行どうしの間
const CLOCK_LINE_SPACING: f64 = 2.0;

/// 設定の、時計の書式の欄の幅
const CLOCK_FORMAT_FIELD_WIDTH: f64 = 150.0;

/// 設定で選べる時計の文字の大きさ
const CLOCK_FONT_SIZES: [f64; 14] = [
    9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 28.0, 32.0, 40.0,
];

/// 時計の書式の地域（曜日や月の名前を日本語にする）
const CLOCK_LOCALE: &str = "ja_JP";

/// 並び順と出すかどうか（NSUserDefaults のキー。値は「agents,-media,…」。頭に - が付いたものは出さない）
const DEFAULTS_WIDGETS: &str = "SidebarWidgets";

/// 時計の見た目（NSUserDefaults のキー。値は JSON）
const DEFAULTS_CLOCK: &str = "SidebarClock";

/// ウィジェットから再生し直すときに、ページで動かすスクリプト（止めた途中の音声・動画か、最初のものを再生する）
const PLAY_SCRIPT: &str = "(() => { const media = [...document.querySelectorAll('video, audio')]; \
     const target = media.find((m) => m.paused && m.currentTime > 0) || media[0]; \
     if (target) { target.play().catch(() => {}); } })();";

/// ウィジェットの種類
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WidgetKind {
    Agents,
    Downloads,
    Media,
    Clock,
}

impl WidgetKind {
    const ALL: [Self; 4] = [Self::Agents, Self::Downloads, Self::Media, Self::Clock];

    fn key(self) -> &'static str {
        match self {
            Self::Agents => "agents",
            Self::Downloads => "downloads",
            Self::Media => "media",
            Self::Clock => "clock",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Agents => "エージェント",
            Self::Downloads => "ダウンロード",
            Self::Media => "メディア",
            Self::Clock => "時計",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Agents => "エージェントやターミナルが動いている・確認を待っているときに出します",
            Self::Downloads => "ダウンロード中と、終わってから 5 分のあいだ出します",
            Self::Media => "音を出しているタブがあるときに出します",
            Self::Clock => "いつも出します",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    pub(crate) fn tag(self) -> isize {
        isize::try_from(self.index()).unwrap_or(0)
    }

    pub(crate) fn from_tag(tag: isize) -> Option<Self> {
        usize::try_from(tag)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
    }
}

/// 保存した文字列から並び順と出すかどうかを読む（知らないものは捨て、足りないものは出す設定で後ろに足す）
fn parse_layout(saved: Option<&str>) -> Vec<(WidgetKind, bool)> {
    let mut layout: Vec<(WidgetKind, bool)> = Vec::new();
    for item in saved.unwrap_or_default().split(',') {
        let item = item.trim();
        let (key, on) = match item.strip_prefix('-') {
            Some(key) => (key, false),
            None => (item, true),
        };
        if let Some(kind) = WidgetKind::ALL.into_iter().find(|k| k.key() == key)
            && !layout.iter().any(|(k, _)| *k == kind)
        {
            layout.push((kind, on));
        }
    }
    for kind in WidgetKind::ALL {
        if !layout.iter().any(|(k, _)| *k == kind) {
            layout.push((kind, true));
        }
    }
    layout
}

fn format_layout(layout: &[(WidgetKind, bool)]) -> String {
    layout
        .iter()
        .map(|(kind, on)| {
            if *on {
                kind.key().to_owned()
            } else {
                format!("-{}", kind.key())
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// `kind` を 1 つ上（`up`）か下へ動かす（端なら何もしない）
fn move_in_layout(layout: &mut [(WidgetKind, bool)], kind: WidgetKind, up: bool) {
    let Some(index) = layout.iter().position(|(k, _)| *k == kind) else {
        return;
    };
    let other = if up {
        index.checked_sub(1)
    } else {
        Some(index + 1).filter(|i| *i < layout.len())
    };
    if let Some(other) = other {
        layout.swap(index, other);
    }
}

thread_local! {
    /// 読んだ並び順（毎秒読み直さないため。変えたら入れ直す）
    static LAYOUT: RefCell<Option<Vec<(WidgetKind, bool)>>> = const { RefCell::new(None) };
    /// 読んだ時計の見た目と、変えた回数（ウィンドウごとの時計が作り直すかを決める）
    static CLOCK: RefCell<Option<ClockStyle>> = const { RefCell::new(None) };
    static CLOCK_VERSION: Cell<u64> = const { Cell::new(0) };
    /// 中身を確かめ直すタイマー（最初にウィジェットを作ったときに始める）
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
}

/// 並び順と、それぞれを出すか
pub(crate) fn widget_layout() -> Vec<(WidgetKind, bool)> {
    LAYOUT.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                let saved = NSUserDefaults::standardUserDefaults()
                    .stringForKey(&NSString::from_str(DEFAULTS_WIDGETS))
                    .map(|s| s.to_string());
                parse_layout(saved.as_deref())
            })
            .clone()
    })
}

fn save_layout(layout: Vec<(WidgetKind, bool)>) {
    // SAFETY: NSString を値として保存するだけ
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&format_layout(&layout))),
            &NSString::from_str(DEFAULTS_WIDGETS),
        );
    }
    LAYOUT.with(|cell| *cell.borrow_mut() = Some(layout));
    widgets_changed();
}

pub(crate) fn set_widget_enabled(kind: WidgetKind, on: bool) {
    let mut layout = widget_layout();
    if let Some(entry) = layout.iter_mut().find(|(k, _)| *k == kind) {
        entry.1 = on;
    }
    save_layout(layout);
}

pub(crate) fn toggle_widget(kind: WidgetKind) {
    let on = widget_layout().iter().any(|(k, on)| *k == kind && *on);
    set_widget_enabled(kind, !on);
}

pub(crate) fn move_widget(kind: WidgetKind, up: bool) {
    let mut layout = widget_layout();
    move_in_layout(&mut layout, kind, up);
    save_layout(layout);
}

/// 並び順か時計の見た目を変えた。すべてのウィンドウのウィジェットと、開いている設定の「外観」を合わせる
fn widgets_changed() {
    for controller in super::all_controllers() {
        controller.arrange_sidebar_widgets();
        controller.refresh_sidebar_widgets();
        controller.refresh_settings_pane(Pane::Appearance);
    }
}

/// 時計の文字の太さ
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClockWeight {
    Light,
    Regular,
    Medium,
    Bold,
}

impl ClockWeight {
    const ALL: [Self; 4] = [Self::Light, Self::Regular, Self::Medium, Self::Bold];

    fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Regular => "regular",
            Self::Medium => "medium",
            Self::Bold => "bold",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Light => "細い",
            Self::Regular => "標準",
            Self::Medium => "中太",
            Self::Bold => "太い",
        }
    }

    fn font_weight(self) -> NSFontWeight {
        // SAFETY: AppKit が定める定数を読むだけ
        unsafe {
            match self {
                Self::Light => NSFontWeightLight,
                Self::Regular => NSFontWeightRegular,
                Self::Medium => NSFontWeightMedium,
                Self::Bold => NSFontWeightBold,
            }
        }
    }
}

/// 時計の字体
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClockDesign {
    Default,
    Rounded,
    Monospaced,
    Serif,
}

impl ClockDesign {
    const ALL: [Self; 4] = [Self::Default, Self::Rounded, Self::Monospaced, Self::Serif];

    fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Rounded => "rounded",
            Self::Monospaced => "monospaced",
            Self::Serif => "serif",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Default => "標準",
            Self::Rounded => "丸み",
            Self::Monospaced => "等幅",
            Self::Serif => "セリフ",
        }
    }
}

/// 時計のそろえ方
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ClockAlignment {
    Leading,
    Center,
}

impl ClockAlignment {
    const ALL: [Self; 2] = [Self::Leading, Self::Center];

    fn key(self) -> &'static str {
        match self {
            Self::Leading => "leading",
            Self::Center => "center",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Leading => "左",
            Self::Center => "中央",
        }
    }
}

/// 時計の 1 行（書式が空なら出さない）
#[derive(Clone, PartialEq, Debug)]
struct ClockLine {
    /// 日付の書式（NSDateFormatter の dateFormat。例: H:mm、M月d日 (E)）
    format: String,
    size: f64,
    weight: ClockWeight,
}

/// 時計の見た目
#[derive(Clone, PartialEq, Debug)]
struct ClockStyle {
    lines: [ClockLine; CLOCK_LINES],
    design: ClockDesign,
    alignment: ClockAlignment,
}

impl Default for ClockStyle {
    fn default() -> Self {
        Self {
            lines: [
                ClockLine {
                    format: "H:mm".into(),
                    size: 22.0,
                    weight: ClockWeight::Medium,
                },
                ClockLine {
                    format: "M月d日 EEEE".into(),
                    size: 11.0,
                    weight: ClockWeight::Regular,
                },
                ClockLine {
                    format: String::new(),
                    size: 11.0,
                    weight: ClockWeight::Regular,
                },
            ],
            design: ClockDesign::Default,
            alignment: ClockAlignment::Leading,
        }
    }
}

impl ClockStyle {
    /// 保存した JSON から読む（読めない値は既定にする）
    fn from_json(value: &Value) -> Self {
        let mut style = Self::default();
        let key_of = |v: &Value, name: &str| v.get(name).and_then(Value::as_str).map(str::to_owned);
        if let Some(design) = key_of(value, "design")
            && let Some(found) = ClockDesign::ALL.into_iter().find(|d| d.key() == design)
        {
            style.design = found;
        }
        if let Some(alignment) = key_of(value, "alignment")
            && let Some(found) = ClockAlignment::ALL
                .into_iter()
                .find(|a| a.key() == alignment)
        {
            style.alignment = found;
        }
        if let Some(lines) = value.get("lines").and_then(Value::as_array) {
            for (line, saved) in style.lines.iter_mut().zip(lines) {
                if let Some(format) = key_of(saved, "format") {
                    line.format = format;
                }
                if let Some(size) = saved.get("size").and_then(Value::as_f64) {
                    line.size = size.clamp(CLOCK_FONT_SIZES[0], CLOCK_FONT_SIZES[13]);
                }
                if let Some(weight) = key_of(saved, "weight")
                    && let Some(found) = ClockWeight::ALL.into_iter().find(|w| w.key() == weight)
                {
                    line.weight = found;
                }
            }
        }
        style
    }

    fn to_json(&self) -> Value {
        json!({
            "design": self.design.key(),
            "alignment": self.alignment.key(),
            "lines": self.lines.iter().map(|line| json!({
                "format": line.format,
                "size": line.size,
                "weight": line.weight.key(),
            })).collect::<Vec<_>>(),
        })
    }

    /// 行の字体（字体を選んでいれば、その字体のシステムフォント）
    fn font(&self, line: &ClockLine) -> Retained<NSFont> {
        let base = NSFont::systemFontOfSize_weight(line.size, line.weight.font_weight());
        // SAFETY: AppKit が定める定数を読むだけ
        let design = unsafe {
            match self.design {
                ClockDesign::Default => return base,
                ClockDesign::Rounded => NSFontDescriptorSystemDesignRounded,
                ClockDesign::Monospaced => NSFontDescriptorSystemDesignMonospaced,
                ClockDesign::Serif => NSFontDescriptorSystemDesignSerif,
            }
        };
        base.fontDescriptor()
            .fontDescriptorWithDesign(design)
            .and_then(|descriptor| NSFont::fontWithDescriptor_size(&descriptor, line.size))
            .unwrap_or(base)
    }
}

fn clock_style() -> ClockStyle {
    CLOCK.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                NSUserDefaults::standardUserDefaults()
                    .stringForKey(&NSString::from_str(DEFAULTS_CLOCK))
                    .and_then(|s| serde_json::from_str::<Value>(&s.to_string()).ok())
                    .map_or_default(|v| ClockStyle::from_json(&v))
            })
            .clone()
    })
}

/// 時計の見た目を変えて保存する
fn update_clock(change: impl FnOnce(&mut ClockStyle)) {
    let mut style = clock_style();
    change(&mut style);
    // SAFETY: NSString を値として保存するだけ
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&style.to_json().to_string())),
            &NSString::from_str(DEFAULTS_CLOCK),
        );
    }
    CLOCK.with(|cell| *cell.borrow_mut() = Some(style));
    CLOCK_VERSION.with(|v| v.set(v.get() + 1));
    widgets_changed();
}

pub(crate) fn set_clock_format(line: isize, format: &str) {
    if let Some(line) = usize::try_from(line).ok().filter(|l| *l < CLOCK_LINES) {
        update_clock(|style| format.trim().clone_into(&mut style.lines[line].format));
    }
}

pub(crate) fn set_clock_size(line: isize, index: isize) {
    let size = usize::try_from(index)
        .ok()
        .and_then(|i| CLOCK_FONT_SIZES.get(i).copied());
    if let (Some(line), Some(size)) = (
        usize::try_from(line).ok().filter(|l| *l < CLOCK_LINES),
        size,
    ) {
        update_clock(|style| style.lines[line].size = size);
    }
}

pub(crate) fn set_clock_weight(line: isize, index: isize) {
    let weight = usize::try_from(index)
        .ok()
        .and_then(|i| ClockWeight::ALL.get(i).copied());
    if let (Some(line), Some(weight)) = (
        usize::try_from(line).ok().filter(|l| *l < CLOCK_LINES),
        weight,
    ) {
        update_clock(|style| style.lines[line].weight = weight);
    }
}

pub(crate) fn set_clock_design(index: isize) {
    if let Some(design) = usize::try_from(index)
        .ok()
        .and_then(|i| ClockDesign::ALL.get(i).copied())
    {
        update_clock(|style| style.design = design);
    }
}

pub(crate) fn set_clock_alignment(index: isize) {
    if let Some(alignment) = usize::try_from(index)
        .ok()
        .and_then(|i| ClockAlignment::ALL.get(i).copied())
    {
        update_clock(|style| style.alignment = alignment);
    }
}

/// 行を押したときに移る先
#[derive(Clone, PartialEq, Debug)]
enum RowTarget {
    /// タブに切り替える
    Tab(TabId),
    /// タブに切り替えて、エージェントのカラムを開く（確認を待っているとき）
    TabChat(TabId),
    /// スペースのタブに切り替えて、そのスペースの `index` 番目のターミナルを出す
    SpaceTerminal { space: String, index: usize },
    /// 終わったダウンロードを開く
    OpenFile(PathBuf),
    /// ダウンロードの一覧を出す
    Downloads,
}

/// 行の説明の色
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tone {
    Normal,
    /// 確認を待っているなど、目を向けてほしいもの
    Attention,
}

/// カードの 1 行の中身
struct Entry {
    icon: Option<Retained<NSImage>>,
    title: String,
    detail: String,
    tone: Tone,
    target: RowTarget,
    /// メディアのタブなら、そのタブ（再生・一時停止と消音のボタンを出す）と、再生中か・消音しているか
    media: Option<(TabId, bool, bool)>,
}

impl Entry {
    /// 作り直すかを決めるための要約
    fn signature(&self) -> String {
        format!(
            "{}\u{1}{}\u{1}{:?}\u{1}{:?}\u{1}{:?}",
            self.title, self.detail, self.tone, self.target, self.media
        )
    }
}

/// 1 枚のカード
struct Card {
    kind: WidgetKind,
    view: Retained<NSBox>,
    list: Retained<NSStackView>,
    /// いま並べている中身の要約（同じなら作り直さない）
    signature: RefCell<String>,
    /// 行を押したときに移る先（行の番号の順）
    targets: RefCell<Vec<RowTarget>>,
}

/// ウィンドウのサイドバーのウィジェット
pub(crate) struct SidebarWidgets {
    stack: Retained<NSStackView>,
    /// WidgetKind::ALL と同じ順
    cards: Vec<Card>,
    /// 時計の行（文字と書式）と、作ったときの見た目の版
    clock: RefCell<Vec<(Retained<NSTextField>, Retained<NSDateFormatter>)>>,
    clock_version: Cell<Option<u64>>,
    /// ウィジェットで一時停止したタブ（再生のボタンで戻せるよう、音が止まっても出しておく）
    paused: RefCell<Vec<TabId>>,
}

/// 中身を確かめ直すタイマーを始める（1 回だけ）
fn start_timer() {
    TIMER.with(|cell| {
        if cell.borrow().is_some() {
            return;
        }
        let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
            for controller in super::all_controllers() {
                controller.refresh_sidebar_widgets();
            }
        });
        // SAFETY: ブロックはメインスレッドのランループで呼ばれ、タイマーは終了まで持つ
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(REFRESH_INTERVAL, true, &block)
        };
        *cell.borrow_mut() = Some(timer);
    });
}

/// 小さい文字のラベル（1 行。はみ出したら末尾を省く）
fn small_label(
    mtm: MainThreadMarker,
    text: &str,
    font: &NSFont,
    color: &NSColor,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(font));
    label.setTextColor(Some(color));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}

impl WindowController {
    /// サイドバーの下部にウィジェットを並べる入れ物を作って `sidebar` に置く（返すのは入れ物。タブの一覧の下端を付ける）
    pub(super) fn make_sidebar_widgets(&self, sidebar: &NSView, padding: f64) -> Retained<NSView> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(WIDGET_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&stack);
        for constraint in [
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), padding),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -padding),
            stack
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&sidebar.bottomAnchor(), -padding),
        ] {
            constraint.setActive(true);
        }
        let cards = WidgetKind::ALL
            .into_iter()
            .map(|kind| self.make_widget_card(kind))
            .collect();
        let widgets = SidebarWidgets {
            stack: stack.clone(),
            cards,
            clock: RefCell::new(Vec::new()),
            clock_version: Cell::new(None),
            paused: RefCell::new(Vec::new()),
        };
        let _ = self.ivars().sidebar_widgets.set(widgets);
        self.arrange_sidebar_widgets();
        start_timer();
        Retained::into_super(stack)
    }

    fn make_widget_card(&self, kind: WidgetKind) -> Card {
        let mtm = self.mtm();
        let view = NSBox::new(mtm);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setCornerRadius(WIDGET_CORNER_RADIUS);
        view.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(WIDGET_FILL_ALPHA));
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.setHidden(true);
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(NSLayoutAttribute::Leading);
        list.setSpacing(WIDGET_ROW_SPACING);
        list.setEdgeInsets(NSEdgeInsets {
            top: WIDGET_INSET,
            left: WIDGET_INSET,
            bottom: WIDGET_INSET,
            right: WIDGET_INSET,
        });
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = view.contentView().expect("NSBox has a content view");
        inner.addSubview(&list);
        for constraint in [
            list.topAnchor().constraintEqualToAnchor(&inner.topAnchor()),
            list.leadingAnchor()
                .constraintEqualToAnchor(&inner.leadingAnchor()),
            list.trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            list.bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        Card {
            kind,
            view,
            list,
            signature: RefCell::new(String::new()),
            targets: RefCell::new(Vec::new()),
        }
    }

    /// カードを設定の並び順に並べ直し、右クリックのメニューを作り直す
    pub(crate) fn arrange_sidebar_widgets(&self) {
        let Some(widgets) = self.ivars().sidebar_widgets.get() else {
            return;
        };
        for view in &widgets.stack.arrangedSubviews() {
            widgets.stack.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let layout = widget_layout();
        for (kind, _) in &layout {
            let card = &widgets.cards[kind.index()];
            widgets.stack.addArrangedSubview(&card.view);
            card.view
                .widthAnchor()
                .constraintEqualToAnchor(&widgets.stack.widthAnchor())
                .setActive(true);
        }
        let menu = NSMenu::new(self.mtm());
        for (kind, on) in &layout {
            let item = menu_item(
                self.mtm(),
                kind.title(),
                Some(sel!(sidebarWidgetMenuToggled:)),
                "",
            );
            // SAFETY: target は弱参照。self はウィンドウが閉じるまで生きている
            unsafe { item.setTarget(Some(self)) };
            item.setTag(kind.tag());
            item.setState(if *on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
        }
        menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(self.mtm()));
        let settings = menu_item(
            self.mtm(),
            "ウィジェットを設定…",
            Some(sel!(showWidgetSettings:)),
            "",
        );
        // SAFETY: target は弱参照。self はウィンドウが閉じるまで生きている
        unsafe { settings.setTarget(Some(self)) };
        menu.addItem(&settings);
        // SAFETY: メニューはビューが持つ（強参照）。項目の target の self はウィンドウが閉じるまで生きている
        unsafe { widgets.stack.setMenu(Some(&menu)) };
    }

    /// カードの中身を、いまの様子に合わせる（中身がないものと、コンパクト表示のときは隠す）
    pub(crate) fn refresh_sidebar_widgets(&self) {
        let ivars = self.ivars();
        let Some(widgets) = ivars.sidebar_widgets.get() else {
            return;
        };
        let collapsed = ivars.sidebar_compact.get() || ivars.sidebar_hidden.get();
        for (kind, on) in widget_layout() {
            let card = &widgets.cards[kind.index()];
            let visible = !collapsed && on && self.fill_widget_card(widgets, card);
            if card.view.isHidden() == visible {
                card.view.setHidden(!visible);
            }
        }
    }

    /// カードに中身を入れる。出す中身があれば true
    fn fill_widget_card(&self, widgets: &SidebarWidgets, card: &Card) -> bool {
        let entries = match card.kind {
            WidgetKind::Clock => {
                self.fill_clock(widgets, card);
                return true;
            }
            WidgetKind::Agents => self.agent_entries(),
            WidgetKind::Downloads => self.download_entries(),
            WidgetKind::Media => self.media_entries(widgets),
        };
        let signature = entries
            .iter()
            .map(Entry::signature)
            .collect::<Vec<_>>()
            .join("\u{2}");
        if *card.signature.borrow() != signature {
            self.rebuild_widget_card(card, &entries);
            *card.signature.borrow_mut() = signature;
        }
        !entries.is_empty()
    }

    /// 見出しと行を並べ直す
    fn rebuild_widget_card(&self, card: &Card, entries: &[Entry]) {
        let mtm = self.mtm();
        for view in &card.list.arrangedSubviews() {
            card.list.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let header = small_label(
            mtm,
            card.kind.title(),
            &NSFont::boldSystemFontOfSize(WIDGET_HEADER_FONT_SIZE),
            &NSColor::secondaryLabelColor(),
        );
        card.list.addArrangedSubview(&header);
        let mut targets = Vec::new();
        for (index, entry) in entries.iter().take(WIDGET_MAX_ROWS).enumerate() {
            let tag = card.kind.tag() * ROW_TAG_STRIDE + isize::try_from(index).unwrap_or(0);
            let row = self.make_widget_row(entry, tag);
            card.list.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor_constant(&card.list.widthAnchor(), -WIDGET_INSET * 2.0)
                .setActive(true);
            targets.push(entry.target.clone());
        }
        if entries.len() > WIDGET_MAX_ROWS {
            let more = small_label(
                mtm,
                &format!("ほか {} 件", entries.len() - WIDGET_MAX_ROWS),
                &NSFont::systemFontOfSize(WIDGET_DETAIL_FONT_SIZE),
                &NSColor::tertiaryLabelColor(),
            );
            card.list.addArrangedSubview(&more);
        }
        *card.targets.borrow_mut() = targets;
    }

    /// カードの 1 行（アイコン・名前・説明。押すと移る。メディアなら右に再生と消音のボタン）
    fn make_widget_row(&self, entry: &Entry, tag: isize) -> Retained<NSView> {
        let mtm = self.mtm();
        let row = NSView::new(mtm);
        row.setTranslatesAutoresizingMaskIntoConstraints(false);
        let icon = NSImageView::new(mtm);
        icon.setImage(entry.icon.as_deref());
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(&icon);
        let labels = NSStackView::new(mtm);
        labels.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        labels.setAlignment(NSLayoutAttribute::Leading);
        labels.setSpacing(0.0);
        labels.setTranslatesAutoresizingMaskIntoConstraints(false);
        labels.addArrangedSubview(&small_label(
            mtm,
            &entry.title,
            &NSFont::systemFontOfSize(WIDGET_TITLE_FONT_SIZE),
            &NSColor::labelColor(),
        ));
        let detail_color = match entry.tone {
            Tone::Normal => NSColor::secondaryLabelColor(),
            Tone::Attention => NSColor::systemOrangeColor(),
        };
        labels.addArrangedSubview(&small_label(
            mtm,
            &entry.detail,
            &NSFont::systemFontOfSize(WIDGET_DETAIL_FONT_SIZE),
            &detail_color,
        ));
        row.addSubview(&labels);
        // 行全体を押せるようにする透明のボタン（右のボタンはこの上に置く）
        let hit = NSButton::new(mtm);
        hit.setBordered(false);
        hit.setTitle(&NSString::from_str(""));
        hit.setTag(tag);
        hit.set_target_action(self, sel!(sidebarWidgetRowClicked:));
        hit.setToolTip(Some(&NSString::from_str(&entry.title)));
        hit.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(&hit);
        let buttons = self.media_buttons(entry);
        row.addSubview(&buttons);
        for constraint in [
            icon.leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
            icon.widthAnchor()
                .constraintEqualToConstant(WIDGET_ICON_SIZE),
            icon.heightAnchor()
                .constraintEqualToConstant(WIDGET_ICON_SIZE),
            labels
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), WIDGET_ICON_GAP),
            labels.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
            labels
                .bottomAnchor()
                .constraintEqualToAnchor(&row.bottomAnchor()),
            labels
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&buttons.leadingAnchor(), -4.0),
            buttons
                .trailingAnchor()
                .constraintEqualToAnchor(&row.trailingAnchor()),
            buttons
                .centerYAnchor()
                .constraintEqualToAnchor(&row.centerYAnchor()),
            hit.leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            hit.trailingAnchor()
                .constraintEqualToAnchor(&row.trailingAnchor()),
            hit.topAnchor().constraintEqualToAnchor(&row.topAnchor()),
            hit.bottomAnchor()
                .constraintEqualToAnchor(&row.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        row
    }

    /// メディアの行の右の、再生・一時停止と消音のボタン（メディアでなければ空）
    fn media_buttons(&self, entry: &Entry) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let buttons = NSStackView::new(mtm);
        buttons.setSpacing(2.0);
        buttons.setTranslatesAutoresizingMaskIntoConstraints(false);
        if let Some((tab, playing, muted)) = entry.media {
            let (symbol, label) = if playing {
                ("pause.fill", "一時停止")
            } else {
                ("play.fill", "再生")
            };
            buttons.addArrangedSubview(&self.widget_button(
                symbol,
                label,
                tab.tag(),
                sel!(sidebarMediaPlayPause:),
            ));
            let (symbol, label) = if muted {
                ("speaker.slash.fill", "タブの音を出す")
            } else {
                ("speaker.wave.2.fill", "タブの音を消す")
            };
            buttons.addArrangedSubview(&self.widget_button(
                symbol,
                label,
                tab.tag(),
                sel!(sidebarMediaMute:),
            ));
        }
        buttons
    }

    fn widget_button(
        &self,
        symbol: &str,
        label: &str,
        tag: isize,
        action: Sel,
    ) -> Retained<NSButton> {
        let button = secondary_symbol_button(self.mtm(), symbol, label, self, action);
        button.setToolTip(Some(&NSString::from_str(label)));
        button.setTag(tag);
        button
    }

    /// 時計の行を、いまの時刻にする（見た目を変えていたら作り直す）
    fn fill_clock(&self, widgets: &SidebarWidgets, card: &Card) {
        let version = CLOCK_VERSION.with(Cell::get);
        if widgets.clock_version.get() != Some(version) {
            widgets.clock_version.set(Some(version));
            self.rebuild_clock(widgets, card);
        }
        let now = NSDate::now();
        for (label, formatter) in widgets.clock.borrow().iter() {
            let text = formatter.stringFromDate(&now);
            if label.stringValue() != text {
                label.setStringValue(&text);
            }
        }
    }

    fn rebuild_clock(&self, widgets: &SidebarWidgets, card: &Card) {
        let mtm = self.mtm();
        let style = clock_style();
        for view in &card.list.arrangedSubviews() {
            card.list.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let center = style.alignment == ClockAlignment::Center;
        card.list.setAlignment(if center {
            NSLayoutAttribute::CenterX
        } else {
            NSLayoutAttribute::Leading
        });
        card.list.setSpacing(CLOCK_LINE_SPACING);
        let locale = NSLocale::localeWithLocaleIdentifier(&NSString::from_str(CLOCK_LOCALE));
        let mut lines = Vec::new();
        for line in style.lines.iter().filter(|l| !l.format.is_empty()) {
            let formatter = NSDateFormatter::new();
            formatter.setLocale(Some(&locale));
            formatter.setDateFormat(Some(&NSString::from_str(&line.format)));
            let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
            label.setFont(Some(&style.font(line)));
            label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            label.setAlignment(if center {
                NSTextAlignment::Center
            } else {
                NSTextAlignment::Left
            });
            label.setContentCompressionResistancePriority_forOrientation(
                250.0,
                NSLayoutConstraintOrientation::Horizontal,
            );
            card.list.addArrangedSubview(&label);
            label
                .widthAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &card.list.widthAnchor(),
                    -WIDGET_INSET * 2.0,
                )
                .setActive(true);
            lines.push((label, formatter));
        }
        *widgets.clock.borrow_mut() = lines;
    }

    /// 動いているエージェント・ターミナルと、確認を待っているタブ
    fn agent_entries(&self) -> Vec<Entry> {
        let ivars = self.ivars();
        let mut entries = Vec::new();
        for tab in ivars.tabs.borrow().iter() {
            let session = tab
                .chat_session
                .as_deref()
                .and_then(crate::agent::session_for_key);
            let (detail, tone, target) = if session.is_some_and(crate::agent::has_pending_approval)
            {
                (
                    "操作の確認を待っています",
                    Tone::Attention,
                    RowTarget::TabChat(tab.id),
                )
            } else if tab.agent_operated {
                (
                    "エージェントが操作しています",
                    Tone::Normal,
                    RowTarget::Tab(tab.id),
                )
            } else if session.is_some_and(crate::agent::is_busy) {
                (
                    "エージェントが返答しています",
                    Tone::Normal,
                    RowTarget::TabChat(tab.id),
                )
            } else if tab.terminal.as_ref().is_some_and(|view| view.is_working()) {
                (
                    "ターミナルで動いています",
                    Tone::Normal,
                    RowTarget::Tab(tab.id),
                )
            } else {
                continue;
            };
            entries.push(Entry {
                icon: Some(
                    tab.favicon
                        .clone()
                        .unwrap_or_else(super::sidebar::default_favicon),
                ),
                title: tab_title(tab),
                detail: detail.to_owned(),
                tone,
                target,
                media: None,
            });
        }
        let mut spaces: Vec<(String, usize)> = Vec::new();
        for (space, entry) in ivars.space_terminals.borrow().iter() {
            for (index, view) in entry.views.iter().enumerate() {
                if view.is_working() {
                    spaces.push((space.clone(), index));
                }
            }
        }
        spaces.sort();
        for (space, index) in spaces {
            let name = crate::space::get(&space).map_or_else(String::new, |s| s.name);
            entries.push(Entry {
                icon: symbol_image("terminal", "ターミナル"),
                title: format!("{name} のターミナル {}", index + 1),
                detail: "ターミナルで動いています".to_owned(),
                tone: Tone::Normal,
                target: RowTarget::SpaceTerminal { space, index },
                media: None,
            });
        }
        entries
    }

    /// 進行中のダウンロードと、少し前に終わったもの
    fn download_entries(&self) -> Vec<Entry> {
        let workspace = NSWorkspace::sharedWorkspace();
        crate::downloads::manager(self.mtm())
            .summaries()
            .into_iter()
            .map(|item| {
                let (detail, target, icon) = match &item.finished {
                    Some(path) => (
                        "完了（押すと開く）".to_owned(),
                        RowTarget::OpenFile(path.clone()),
                        workspace.iconForFile(&NSString::from_str(&path.to_string_lossy())),
                    ),
                    None => (
                        item.fraction.map_or_else(
                            || "ダウンロードしています".to_owned(),
                            |f| format!("{}%", (f * 100.0).floor()),
                        ),
                        RowTarget::Downloads,
                        // 保存先が決まるまでは書類のアイコン
                        workspace.iconForFile(&NSString::from_str("/")),
                    ),
                };
                Entry {
                    icon: Some(icon),
                    title: item.name,
                    detail,
                    tone: Tone::Normal,
                    target,
                    media: None,
                }
            })
            .collect()
    }

    /// 音を出しているタブと、ウィジェットで一時停止したタブ
    fn media_entries(&self, widgets: &SidebarWidgets) -> Vec<Entry> {
        let tabs = self.ivars().tabs.borrow();
        widgets
            .paused
            .borrow_mut()
            .retain(|id| tabs.iter().any(|t| t.id == *id && t.pending.is_none()));
        let paused = widgets.paused.borrow();
        tabs.iter()
            .filter_map(|tab| {
                let playing = tab.pending.is_none() && is_playing_audio(&tab.web_view);
                if !playing && !paused.contains(&tab.id) {
                    return None;
                }
                let muted = is_muted(&tab.web_view);
                let mut detail = if playing {
                    "再生中"
                } else {
                    "一時停止中"
                }
                .to_owned();
                if muted {
                    detail.push_str("・消音");
                }
                Some(Entry {
                    icon: Some(
                        tab.favicon
                            .clone()
                            .unwrap_or_else(super::sidebar::default_favicon),
                    ),
                    title: tab_title(tab),
                    detail,
                    tone: Tone::Normal,
                    target: RowTarget::Tab(tab.id),
                    media: Some((tab.id, playing, muted)),
                })
            })
            .collect()
    }

    /// ウィジェットの行を押した
    pub(crate) fn sidebar_widget_row_clicked(&self, tag: isize) {
        let Some(widgets) = self.ivars().sidebar_widgets.get() else {
            return;
        };
        let Some(card) =
            WidgetKind::from_tag(tag / ROW_TAG_STRIDE).map(|k| &widgets.cards[k.index()])
        else {
            return;
        };
        let target = usize::try_from(tag % ROW_TAG_STRIDE)
            .ok()
            .and_then(|i| card.targets.borrow().get(i).cloned());
        match target {
            Some(RowTarget::Tab(id)) => self.activate_tab(id),
            Some(RowTarget::TabChat(id)) => {
                self.activate_tab(id);
                self.show_chat();
            }
            Some(RowTarget::SpaceTerminal { space, index }) => {
                self.show_space_terminal_of(&space, index);
            }
            Some(RowTarget::OpenFile(path)) => {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
            Some(RowTarget::Downloads) => crate::downloads::manager(self.mtm()).show_window(),
            None => {}
        }
    }

    /// スペースのタブに切り替えて（表示中のタブがそのスペースなら、そのまま）、`index` 番目のターミナルを出す
    fn show_space_terminal_of(&self, space: &str, index: usize) {
        let tab = {
            let tabs = self.ivars().tabs.borrow();
            let in_space =
                |t: &&super::Tab| t.space.clone().unwrap_or_else(crate::space::first_id) == space;
            let active = self.ivars().active_tab.get();
            tabs.iter()
                .filter(in_space)
                .find(|t| Some(t.id) == active)
                .or_else(|| tabs.iter().find(in_space))
                .map(|t| t.id)
        };
        if let Some(id) = tab {
            self.activate_tab(id);
            self.select_terminal(Some(index));
        }
    }

    /// メディアの行の再生・一時停止
    pub(crate) fn sidebar_media_play_pause(&self, tag: isize) {
        let Some(id) = TabId::from_tag(tag) else {
            return;
        };
        let Some(web_view) = self.tab_web_view(id) else {
            return;
        };
        if let Some(widgets) = self.ivars().sidebar_widgets.get() {
            let mut paused = widgets.paused.borrow_mut();
            if !paused.contains(&id) {
                paused.push(id);
            }
        }
        if is_playing_audio(&web_view) {
            web_view.pause_all_media();
        } else {
            web_view.evaluate_script(PLAY_SCRIPT, None);
        }
    }

    /// メディアの行の消音
    pub(crate) fn sidebar_media_mute(&self, tag: isize) {
        let Some(web_view) = TabId::from_tag(tag).and_then(|id| self.tab_web_view(id)) else {
            return;
        };
        set_muted(&web_view, !is_muted(&web_view));
        self.refresh_tab_list();
        self.refresh_sidebar_widgets();
    }

    fn tab_web_view(&self, id: TabId) -> Option<Retained<objc2_web_kit::WKWebView>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.web_view.clone())
    }

    /// 設定の「外観」の、ウィジェットの行（出すかのスイッチと、並べ替えのボタン）
    pub(super) fn widget_settings_rows(&self) -> Vec<Row> {
        let mtm = self.mtm();
        let layout = widget_layout();
        let last = layout.len().saturating_sub(1);
        layout
            .iter()
            .enumerate()
            .map(|(index, (kind, on))| {
                let controls = NSStackView::new(mtm);
                controls.setSpacing(6.0);
                let up = self.widget_button(
                    "chevron.up",
                    "上へ",
                    kind.tag(),
                    sel!(sidebarWidgetMoveUp:),
                );
                up.setEnabled(index > 0);
                let down = self.widget_button(
                    "chevron.down",
                    "下へ",
                    kind.tag(),
                    sel!(sidebarWidgetMoveDown:),
                );
                down.setEnabled(index < last);
                let switch = NSSwitch::new(mtm);
                switch.setState(if *on {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                switch.setTag(kind.tag());
                switch.set_target_action(self, sel!(sidebarWidgetSwitched:));
                controls.addArrangedSubview(&up);
                controls.addArrangedSubview(&down);
                controls.addArrangedSubview(&switch);
                Row {
                    title: kind.title().into(),
                    description: Some(kind.description().into()),
                    control: Retained::into_super(controls),
                }
            })
            .collect()
    }

    /// 設定の「外観」の、時計の行（字体・そろえ方と、行ごとの書式・大きさ・太さ）
    pub(super) fn clock_settings_rows(&self) -> Vec<Row> {
        let style = clock_style();
        let design = ClockDesign::ALL
            .iter()
            .position(|d| *d == style.design)
            .unwrap_or(0);
        let alignment = ClockAlignment::ALL
            .iter()
            .position(|a| *a == style.alignment)
            .unwrap_or(0);
        let mut rows = vec![
            Row {
                title: "字体".into(),
                description: None,
                control: self.widget_popup(
                    &ClockDesign::ALL.map(ClockDesign::title),
                    design,
                    0,
                    sel!(clockDesignChanged:),
                ),
            },
            Row {
                title: "そろえ方".into(),
                description: None,
                control: self.widget_popup(
                    &ClockAlignment::ALL.map(ClockAlignment::title),
                    alignment,
                    0,
                    sel!(clockAlignmentChanged:),
                ),
            },
        ];
        for (index, line) in style.lines.iter().enumerate() {
            rows.push(Row {
                title: format!("{} 行目", index + 1),
                description: (index == 0).then(|| {
                    "書式の例: H:mm（時刻）、M月d日 (E)、yyyy/MM/dd、EEEE（曜日）。空にした行は出しません".into()
                }),
                control: self.clock_line_controls(index, line),
            });
        }
        rows
    }

    /// 時計の 1 行の、書式の欄と大きさ・太さのポップアップ
    fn clock_line_controls(&self, index: usize, line: &ClockLine) -> Retained<NSView> {
        let mtm = self.mtm();
        let line_tag = isize::try_from(index).unwrap_or(0);
        let controls = NSStackView::new(mtm);
        controls.setSpacing(6.0);
        let field = NSTextField::textFieldWithString(&NSString::from_str(&line.format), mtm);
        field.setPlaceholderString(Some(&NSString::from_str("書式（空なら出さない）")));
        field.setTag(line_tag);
        field.set_target_action(self, sel!(clockFormatChanged:));
        // 欄から離れたときも反映する
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        field
            .widthAnchor()
            .constraintEqualToConstant(CLOCK_FORMAT_FIELD_WIDTH)
            .setActive(true);
        let sizes: Vec<String> = CLOCK_FONT_SIZES
            .iter()
            .map(|size| format!("{size} pt"))
            .collect();
        let size_titles: Vec<&str> = sizes.iter().map(String::as_str).collect();
        let size_index = CLOCK_FONT_SIZES
            .iter()
            .position(|s| (*s - line.size).abs() < 0.5)
            .unwrap_or(0);
        let weight_index = ClockWeight::ALL
            .iter()
            .position(|w| *w == line.weight)
            .unwrap_or(0);
        controls.addArrangedSubview(&field);
        controls.addArrangedSubview(&self.widget_popup(
            &size_titles,
            size_index,
            line_tag,
            sel!(clockSizeChanged:),
        ));
        controls.addArrangedSubview(&self.widget_popup(
            &ClockWeight::ALL.map(ClockWeight::title),
            weight_index,
            line_tag,
            sel!(clockWeightChanged:),
        ));
        Retained::into_super(controls)
    }

    /// 項目を並べたポップアップ（項目の tag は並びの番号、ポップアップの tag は `tag`）
    fn widget_popup(
        &self,
        titles: &[&str],
        selected: usize,
        tag: isize,
        action: Sel,
    ) -> Retained<NSView> {
        let popup = NSPopUpButton::new(self.mtm());
        for (index, title) in titles.iter().enumerate() {
            popup.addItemWithTitle(&NSString::from_str(title));
            if let Some(item) = popup.lastItem() {
                item.setTag(isize::try_from(index).unwrap_or(0));
            }
        }
        popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        popup.setTag(tag);
        popup.set_target_action(self, action);
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }
}

/// タブの名前（読み込んでいないタブは保存した題名）
fn tab_title(tab: &super::Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.title.clone(),
        None => tab_label(&tab.web_view),
    }
}

#[cfg(test)]
mod tests {
    use super::{WidgetKind, format_layout, move_in_layout, parse_layout};

    #[test]
    fn parses_and_formats_layout() {
        let all_on: Vec<_> = WidgetKind::ALL.iter().map(|k| (*k, true)).collect();
        assert_eq!(parse_layout(None), all_on);
        let layout = parse_layout(Some("clock,-media,unknown,clock"));
        assert_eq!(
            layout,
            vec![
                (WidgetKind::Clock, true),
                (WidgetKind::Media, false),
                (WidgetKind::Agents, true),
                (WidgetKind::Downloads, true),
            ]
        );
        assert_eq!(format_layout(&layout), "clock,-media,agents,downloads");
    }

    #[test]
    fn moves_within_bounds() {
        let mut layout = parse_layout(None);
        move_in_layout(&mut layout, WidgetKind::Agents, true);
        assert_eq!(layout[0].0, WidgetKind::Agents);
        move_in_layout(&mut layout, WidgetKind::Agents, false);
        assert_eq!(layout[1].0, WidgetKind::Agents);
        move_in_layout(&mut layout, WidgetKind::Clock, false);
        assert_eq!(layout[3].0, WidgetKind::Clock);
    }
}
