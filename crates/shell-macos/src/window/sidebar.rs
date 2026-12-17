// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 垂直タブのサイドバーとタブの行。

use crate::cocoa::{TargetAction, button};
use crate::ui::is_same_object;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityRadioButtonRole, NSAccessibilitySplitterRole,
    NSAccessibilityTabButtonSubrole, NSCursor,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSImage,
    NSImageScaling, NSImageSymbolConfiguration, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSResponder, NSScrollView, NSStackView,
    NSTextAlignment, NSTextField, NSTitlePosition, NSTrackingArea, NSTrackingAreaOptions,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectView,
};
use objc2_foundation::NSNumber;
use objc2_foundation::{
    NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSUserDefaults,
};

use crate::ui::{self, FlippedView, secondary_symbol_button, symbol_image};
use crate::webkit::{is_muted, is_playing_audio, tab_label};
use crate::window::address_bar::ADDRESS_BAR_FILL_ALPHA;

/// 表示中のタブの行の塗りの濃さ（ダークのテーマ。ライトはアドレスバーと同じ ADDRESS_BAR_FILL_ALPHA）
pub(crate) const ACTIVE_ROW_DARK_FILL_ALPHA: f64 = 0.18;
use crate::window::{WindowController, controller_for_view};

/// 垂直タブのサイドバーの幅の既定値
pub(crate) const SIDEBAR_WIDTH: f64 = 240.0;

/// ファビコンだけを表示するときのサイドバーの幅
pub(crate) const SIDEBAR_COMPACT_WIDTH: f64 = 52.0;

/// ドラッグで変えられる、文字を出すときの幅の下限と上限
pub(crate) const SIDEBAR_MIN_WIDTH: f64 = 160.0;
pub(crate) const SIDEBAR_MAX_WIDTH: f64 = 480.0;

/// ドラッグでこれより細くしたら、ファビコンだけの表示にする
pub(crate) const SIDEBAR_COMPACT_THRESHOLD: f64 = 110.0;

/// サイドバーの右端の、幅を変えるためにつかめる部分の幅（境目をはさんで左右に半分ずつ）
pub(crate) const SIDEBAR_DIVIDER_WIDTH: f64 = 6.0;

/// サイドバーの内側の余白
pub(crate) const SIDEBAR_PADDING: f64 = 8.0;

/// 「新しいタブ」ボタンの左端（タブの行のファビコンと位置をそろえる）
pub(crate) const NEW_TAB_LEADING: f64 = SIDEBAR_PADDING + 10.0;

/// サイドバーのタブ 1 行の高さ
pub(crate) const TAB_ROW_HEIGHT: f64 = 32.0;

/// タブの行の角の丸み
pub(crate) const TAB_ROW_CORNER_RADIUS: f64 = 8.0;

/// タブの行の左端からファビコンまでの余白
pub(super) const TAB_ICON_LEADING: f64 = 10.0;

/// ファビコンの表示サイズ
pub(crate) const FAVICON_SIZE: f64 = 16.0;

/// タブの行の閉じるボタン（とピン）の記号の大きさ（pt）
pub(crate) const TAB_CLOSE_SYMBOL_SIZE: f64 = 10.0;

/// 細い表示で、カーソルが乗ったタブのファビコンの左上に出す閉じるボタンの大きさと、× の大きさ
const COMPACT_CLOSE_SIZE: f64 = 14.0;
const COMPACT_CLOSE_SYMBOL_SIZE: f64 = 7.0;

define_class!(
    /// サイドバーのタブ 1 行。押すとそのタブに切り替え、上下にドラッグすると並べ替える。
    /// 閉じるボタン以外の場所（ファビコン・タイトル）の操作はこの行で受け取る。
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTabRowView"]
    pub(crate) struct TabRowView;

    impl TabRowView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: 親クラスの hitTest: を同じ引数で呼ぶ（戻り値はビューまたは nil）
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            match hit {
                Some(hit) if hit.isKindOfClass(NSButton::class()) => Some(hit),
                Some(_) => Some(Retained::into_super(Retained::into_super(self.retain()))),
                None => None,
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.begin_tab_drag(self, event);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.continue_tab_drag(event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.end_tab_drag();
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.set_tab_row_hovered(self, true);
            }
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.set_tab_row_hovered(self, false);
            }
        }

        /// VoiceOver などの「押す」操作。クリックと同じく、そのタブに切り替える
        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            controller_for_view(self).is_some_and(|app| app.activate_tab_row(self))
        }
    }
);

/// サイドバーのタブ 1 行（背景・ファビコン・タイトル・閉じるボタン）。
/// 行は tabs と同じ順に並べ、押された行の位置からタブを引く。閉じるボタンは tag にタブの ID を入れる。
pub(crate) struct TabRow {
    pub(crate) background: Retained<TabRowView>,
    pub(crate) icon: Retained<NSImageView>,
    pub(crate) title: Retained<NSTextField>,
    /// 音が鳴っている（またはミュートした）タブのスピーカー。押すとミュートを切り替える
    pub(crate) audio: Retained<NSButton>,
    pub(crate) close: Retained<NSButton>,
    /// 細い表示で、カーソルが乗ったときにファビコンの左上に出す閉じるボタン（丸い台の上の ×）
    pub(crate) compact_close: Retained<NSBox>,
    compact_close_button: Retained<NSButton>,
    /// エージェントやターミナルが動いているときに、閉じるボタンの位置に出す点滅する黄色い丸
    pub(crate) busy: Retained<NSBox>,
    /// ファビコンの左の余白（フォルダに入れたタブは字下げする）
    pub(crate) indent: Retained<objc2_app_kit::NSLayoutConstraint>,
}

/// タブの行の中身を横に並べる制約を付け、ファビコンの左の余白の制約を返す
fn layout_tab_row_horizontally(
    content: &NSView,
    icon: &NSView,
    title: &NSView,
    audio: &NSView,
    close: &NSView,
) -> Retained<objc2_app_kit::NSLayoutConstraint> {
    // 幅が狭くなる（ファビコンだけの表示）とタイトルと閉じるボタンは右にはみ出して隠れる。
    // ファビコンは行の左端から一定の位置なので、細い表示ではちょうど中央に来る
    let indent = icon
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&content.leadingAnchor(), TAB_ICON_LEADING);
    let layout = [
        indent.clone(),
        title
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&icon.trailingAnchor(), 8.0),
        title
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&audio.leadingAnchor(), -4.0),
        audio
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&close.leadingAnchor(), -4.0),
    ];
    for constraint in layout {
        constraint.setActive(true);
    }
    let close_trailing = close
        .trailingAnchor()
        .constraintEqualToAnchor_constant(&content.trailingAnchor(), -8.0);
    close_trailing.setPriority(500.0);
    close_trailing.setActive(true);
    indent
}

/// ファビコンがないときのアイコン。
pub(crate) fn default_favicon() -> Retained<NSImage> {
    symbol_image("globe", "Web ページ").expect("SF Symbol exists")
}

/// タブの行を縦に並べる一覧と、それを載せるスクロールビュー（タブが多いときはスクロールする）。
/// 一覧はスクロールビューの中身（上端を原点にするビュー）に置き、上から詰める
fn make_tab_list(
    mtm: MainThreadMarker,
) -> (
    Retained<NSScrollView>,
    Retained<FlippedView>,
    Retained<NSStackView>,
) {
    let tab_list = NSStackView::new(mtm);
    tab_list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    tab_list.setAlignment(NSLayoutAttribute::Leading);
    tab_list.setSpacing(2.0);
    tab_list.setTranslatesAutoresizingMaskIntoConstraints(false);

    // SAFETY: FlippedView は NSView の子クラスで、init で使える状態になる
    let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document.addSubview(&tab_list);
    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDocumentView(Some(&document));
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    (scroll, document, tab_list)
}

impl WindowController {
    /// 垂直タブのサイドバーを作る（上に「新しいタブ」、その下にタブの一覧）。
    pub(crate) fn make_sidebar(&self) -> (Retained<NSVisualEffectView>, Retained<NSStackView>) {
        let mtm = self.mtm();
        // ツールバーと同じぼかしにして、ツールバーとひと続きに見せる
        let sidebar = ui::chrome_backdrop(mtm);
        sidebar.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        // 細くするアニメーションの途中で、はみ出した文字がページの上に描かれないようにする
        sidebar.setClipsToBounds(true);

        // 「新しいタブ」（＋ のアイコンと文字。アイコンはタブの行のファビコンと同じ位置）
        let new_tab_icon = secondary_symbol_button(mtm, "plus", "新しいタブ", self, sel!(newTab:));
        new_tab_icon.setToolTip(Some(&NSString::from_str("新しいタブ")));
        sidebar.addSubview(&new_tab_icon);
        let new_tab = button(mtm, "新しいタブ", self, sel!(newTab:));
        new_tab.setBordered(false);
        new_tab.setAlignment(NSTextAlignment::Left);
        new_tab.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        new_tab.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        new_tab.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&new_tab);

        let (scroll, document, tab_list) = make_tab_list(mtm);
        let _ = self.ivars().tab_list_document.set(document.clone());
        sidebar.addSubview(&scroll);

        // 下部のウィジェット（タブの一覧の下端を、その上端に付ける）
        let widgets = self.make_sidebar_widgets(&sidebar, SIDEBAR_PADDING);
        let clip = scroll.contentView();
        let constraints = [
            new_tab
                .topAnchor()
                .constraintEqualToAnchor_constant(&sidebar.topAnchor(), SIDEBAR_PADDING),
            new_tab_icon
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), NEW_TAB_LEADING),
            new_tab_icon
                .centerYAnchor()
                .constraintEqualToAnchor(&new_tab.centerYAnchor()),
            new_tab_icon
                .widthAnchor()
                .constraintEqualToConstant(FAVICON_SIZE),
            new_tab
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&new_tab_icon.trailingAnchor(), 8.0),
            new_tab
                .heightAnchor()
                .constraintEqualToConstant(TAB_ROW_HEIGHT),
            scroll
                .topAnchor()
                .constraintEqualToAnchor_constant(&new_tab.bottomAnchor(), 4.0),
            scroll
                .leadingAnchor()
                .constraintEqualToAnchor(&sidebar.leadingAnchor()),
            scroll
                .trailingAnchor()
                .constraintEqualToAnchor(&sidebar.trailingAnchor()),
            scroll
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&widgets.topAnchor(), -SIDEBAR_PADDING),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .widthAnchor()
                .constraintEqualToAnchor(&clip.widthAnchor()),
            tab_list
                .topAnchor()
                .constraintEqualToAnchor(&document.topAnchor()),
            tab_list
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&document.leadingAnchor(), SIDEBAR_PADDING),
            tab_list
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&document.trailingAnchor(), -SIDEBAR_PADDING),
            document
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&tab_list.bottomAnchor(), SIDEBAR_PADDING),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        let new_tab_trailing = new_tab
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -SIDEBAR_PADDING);
        new_tab_trailing.setPriority(500.0);
        new_tab_trailing.setActive(true);
        let _ = self.ivars().sidebar_new_tab_title.set(new_tab);
        (sidebar, tab_list)
    }

    /// サイドバーのタブ 1 行を作る。
    pub(crate) fn make_tab_row(&self, tab_list: &NSStackView) -> TabRow {
        let mtm = self.mtm();
        // SAFETY: TabRowView は NSBox の子クラスで、init で使える状態になる
        let background: Retained<TabRowView> = unsafe { msg_send![TabRowView::alloc(mtm), init] };
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(TAB_ROW_CORNER_RADIUS);
        background.setContentViewMargins(NSSize::new(0.0, 0.0));
        background.setTranslatesAutoresizingMaskIntoConstraints(false);

        let icon = NSImageView::imageViewWithImage(&default_favicon(), mtm);
        icon.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);

        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);

        let close = self.make_tab_close_button();

        let audio = secondary_symbol_button(
            mtm,
            "speaker.wave.2.fill",
            "タブの音を消す",
            self,
            sel!(toggleTabMute:),
        );
        audio.setHidden(true);

        // VoiceOver では、行全体を 1 つのタブ（タブのボタン）として扱う。
        // 名前はタイトル（refresh_tab_list で入れる）なので、文字を隠すコンパクト表示でも読み上げて操作できる。
        // ファビコンとタイトルは行の名前と重なるので、個別には読ませない
        background.setAccessibilityElement(true);
        // SAFETY: AppKit が定義する、変わらない定数を読むだけ
        let (role, subrole) = unsafe {
            (
                NSAccessibilityRadioButtonRole,
                NSAccessibilityTabButtonSubrole,
            )
        };
        background.setAccessibilityRole(Some(role));
        background.setAccessibilitySubrole(Some(subrole));
        icon.setAccessibilityElement(false);
        title.setAccessibilityElement(false);

        let content = background.contentView().expect("NSBox has a content view");
        content.addSubview(&icon);
        content.addSubview(&title);
        content.addSubview(&audio);
        content.addSubview(&close);
        tab_list.addArrangedSubview(&background);
        let common = [
            background
                .heightAnchor()
                .constraintEqualToConstant(TAB_ROW_HEIGHT),
            background
                .widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            close
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            close.widthAnchor().constraintEqualToConstant(16.0),
            audio
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            audio.widthAnchor().constraintEqualToConstant(18.0),
        ];
        for constraint in common {
            constraint.setActive(true);
        }
        let indent = layout_tab_row_horizontally(&content, &icon, &title, &audio, &close);
        let (compact_close, compact_close_button) = self.make_compact_close(&content, &icon);
        let busy = super::tab_activity::make_busy_dot(&content, &close);
        // カーソルが乗ったら閉じるボタンを出す（行の大きさが変わっても追う）
        // SAFETY: 持ち主は行のビュー（追跡の範囲は行が持つので、行より長く生きない）。userInfo は使わない
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&background),
                None,
            )
        };
        background.addTrackingArea(&tracking);
        TabRow {
            background,
            icon,
            title,
            audio,
            close,
            compact_close,
            compact_close_button,
            busy,
            indent,
        }
    }

    /// タブの行の閉じるボタン（小さめの ×。カーソルが乗ったときだけ出す）
    fn make_tab_close_button(&self) -> Retained<NSButton> {
        let close = secondary_symbol_button(
            self.mtm(),
            "xmark",
            "タブを閉じる",
            self,
            sel!(closeTabRow:),
        );
        close.setToolTip(Some(&NSString::from_str("タブを閉じる")));
        close.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                TAB_CLOSE_SYMBOL_SIZE,
                // SAFETY: AppKit が定義する変更されない定数を読むだけ
                unsafe { objc2_app_kit::NSFontWeightRegular },
            ),
        ));
        close
    }

    /// 細い表示の閉じるボタン。ファビコンの左上の角に中心を置く丸い台の上に × を載せる
    fn make_compact_close(
        &self,
        content: &NSView,
        icon: &NSView,
    ) -> (Retained<NSBox>, Retained<NSButton>) {
        let mtm = self.mtm();
        let badge = NSBox::new(mtm);
        badge.setBoxType(NSBoxType::Custom);
        badge.setTitlePosition(NSTitlePosition::NoTitle);
        badge.setBorderWidth(0.5);
        badge.setBorderColor(&NSColor::separatorColor());
        badge.setFillColor(&NSColor::windowBackgroundColor());
        badge.setCornerRadius(COMPACT_CLOSE_SIZE / 2.0);
        badge.setContentViewMargins(NSSize::new(0.0, 0.0));
        badge.setTranslatesAutoresizingMaskIntoConstraints(false);
        badge.setHidden(true);
        let button = ui::symbol_button(mtm, "xmark", "タブを閉じる", self, sel!(closeTabRow:));
        let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
            COMPACT_CLOSE_SYMBOL_SIZE,
            // SAFETY: AppKit が定義する変更されない定数を読むだけ
            unsafe { objc2_app_kit::NSFontWeightBold },
        );
        button.setSymbolConfiguration(Some(&configuration));
        button.setContentTintColor(Some(&NSColor::labelColor()));
        button.setToolTip(Some(&NSString::from_str("タブを閉じる")));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = badge.contentView().expect("NSBox has a content view");
        inner.addSubview(&button);
        content.addSubview(&badge);
        for constraint in [
            badge
                .widthAnchor()
                .constraintEqualToConstant(COMPACT_CLOSE_SIZE),
            badge
                .heightAnchor()
                .constraintEqualToConstant(COMPACT_CLOSE_SIZE),
            badge
                .centerXAnchor()
                .constraintEqualToAnchor(&icon.leadingAnchor()),
            badge
                .centerYAnchor()
                .constraintEqualToAnchor(&icon.topAnchor()),
            button
                .leadingAnchor()
                .constraintEqualToAnchor(&inner.leadingAnchor()),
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
        (badge, button)
    }

    /// タブの行にカーソルが乗った / 離れた。その行の閉じるボタンを出し入れする
    pub(crate) fn set_tab_row_hovered(&self, row: &TabRowView, hovered: bool) {
        let rows = self.ivars().tab_rows.borrow();
        let tabs = self.ivars().tabs.borrow();
        let Some((tab, row)) = tabs
            .iter()
            .zip(rows.iter())
            .find(|(_, r)| std::ptr::eq(&raw const *r.background, row))
        else {
            return;
        };
        let current = &self.ivars().hovered_tab;
        if hovered {
            current.set(Some(tab.id));
        } else if current.get() == Some(tab.id) {
            current.set(None);
        }
        self.refresh_row_close(tab, row);
    }

    /// 閉じるボタンを出すか。カーソルが乗ったタブだけに出す（ピン留めは代わりのピンを常に出す）。
    /// エージェントやターミナルが動いているタブは、カーソルが乗っていなければ代わりに黄色い丸を出す。
    /// 細い表示では、カーソルが乗ったタブのファビコンの左上に出す
    pub(crate) fn refresh_row_close(&self, tab: &super::Tab, row: &TabRow) {
        let hovered = self.ivars().hovered_tab.get() == Some(tab.id);
        let compact = self.ivars().sidebar_compact.get();
        let busy = !hovered && super::tab_activity::tab_busy(tab);
        row.close.setHidden(!(hovered || (tab.pinned && !busy)));
        super::tab_activity::show_busy_dot(&row.busy, busy);
        row.compact_close
            .setHidden(!(compact && hovered && !tab.pinned));
    }

    /// サイドバーのタブの一覧を、タブの並び・タイトル・表示中のタブに合わせて更新する。
    pub(crate) fn refresh_tab_list(&self) {
        let Some(tab_list) = self.ivars().tab_list.get() else {
            return;
        };
        self.layout_content();
        let tabs = self.ivars().tabs.borrow();
        let mut rows = self.ivars().tab_rows.borrow_mut();
        while rows.len() < tabs.len() {
            let row = self.make_tab_row(tab_list);
            rows.push(row);
        }
        for row in rows.drain(tabs.len()..) {
            tab_list.removeArrangedSubview(&row.background);
            row.background.removeFromSuperview();
        }
        let active = self.ivars().active_tab.get();
        let compact = self.ivars().sidebar_compact.get();
        // 細い表示では文字を消す（アニメーション中はフェードする）
        let text_alpha = if compact { 0.0 } else { 1.0 };
        if let Some(new_tab) = self.ivars().sidebar_new_tab_title.get() {
            new_tab.setAlphaValue(text_alpha);
        }
        // スペースの見出しとタブの行を、スペースの順に並べる
        drop(rows);
        drop(tabs);
        self.arrange_tab_list(tab_list);
        self.set_space_header_text_alpha(text_alpha);
        let tabs = self.ivars().tabs.borrow();
        let rows = self.ivars().tab_rows.borrow();
        let split = self.ivars().split.get();
        for (tab, row) in tabs.iter().zip(rows.iter()) {
            let label = match &tab.pending {
                Some(pending) if !pending.title.is_empty() => pending.title.clone(),
                Some(pending) => pending.url.clone(),
                None => tab_label(&tab.web_view),
            };
            // 同じサイトのまとめに入ったタブは、見出しの名前の部分を省く
            let label = self.stacked_label(tab.id, label);
            let stacked = self.site_stack_name(tab.id).is_some();
            let label = NSString::from_str(&label);
            let is_active = active == Some(tab.id);
            row.title.setStringValue(&label);
            row.background.setToolTip(Some(&label));
            row.background.setAccessibilityLabel(Some(&label));
            row.background.setAccessibilitySelected(is_active);
            // タブのボタンの値は、選ばれていれば 1
            let selected = NSNumber::new_bool(is_active);
            // SAFETY: タブのボタン（ラジオボタンの役割）の値は NSNumber
            unsafe { row.background.setAccessibilityValue(Some(&selected)) };
            row.close.setTag(tab.id.tag());
            row.compact_close_button.setTag(tab.id.tag());
            match &tab.favicon {
                Some(image) => row.icon.setImage(Some(image)),
                None => row.icon.setImage(Some(&default_favicon())),
            }
            row.title.setAlphaValue(text_alpha);
            row.close.setAlphaValue(text_alpha);
            // フォルダに入れたタブは字下げする（細い表示では字下げしない）
            row.indent.setConstant(if stacked && !compact {
                TAB_ICON_LEADING + super::tab_groups::FOLDER_INDENT
            } else {
                row_indent(&tabs, tab, split, compact)
            });
            // 音が鳴っているか、ミュートしたタブだけにスピーカーを出す
            let muted = is_muted(&tab.web_view);
            let playing = tab.pending.is_none() && is_playing_audio(&tab.web_view);
            row.audio.setHidden(!(muted || playing));
            row.audio.setAlphaValue(text_alpha);
            row.audio.setTag(tab.id.tag());
            let (symbol, label) = if muted {
                ("speaker.slash.fill", "タブの音を出す")
            } else {
                ("speaker.wave.2.fill", "タブの音を消す")
            };
            row.audio.setImage(symbol_image(symbol, label).as_deref());
            row.audio.setToolTip(Some(&NSString::from_str(label)));
            // 閉じるボタンは表示中のタブだけに出す。ピン留めしたタブは、代わりにピンを出す（押すと外す）
            if tab.pinned {
                row.close
                    .setImage(symbol_image("pin.fill", "ピン留めを外す").as_deref());
                row.close
                    .setToolTip(Some(&NSString::from_str("ピン留めを外す")));
                row.close.set_target_action(self, sel!(unpinTabRow:));
            } else {
                row.close
                    .setImage(symbol_image("xmark", "タブを閉じる").as_deref());
                row.close
                    .setToolTip(Some(&NSString::from_str("タブを閉じる")));
                row.close.set_target_action(self, sel!(closeTabRow:));
            }
            self.refresh_row_close(tab, row);
            // 右クリックで、並べて表示などを選べる
            // SAFETY: 行のビューが右クリックで出すメニューを入れるだけ（行が持つ）
            unsafe { row.background.setMenu(Some(&self.tab_context_menu(tab.id))) };
            // 表示中のタブを塗る
            let fill = if is_active {
                crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ACTIVE_ROW_DARK_FILL_ALPHA)
            } else {
                NSColor::clearColor()
            };
            row.background.setFillColor(&fill);
        }
        drop(rows);
        drop(tabs);
        // Split View のもう一方のタブの URL を、アドレスバーの右（左）のカプセルに出す
        self.refresh_split_address();
    }

    /// サイドバーのタブの行 `row` のタブに切り替える。行が見つからなければ false
    pub(crate) fn activate_tab_row(&self, row: &TabRowView) -> bool {
        let index = self
            .ivars()
            .tab_rows
            .borrow()
            .iter()
            .position(|r| is_same_object(&*r.background, row));
        if let Some(index) = index {
            self.activate_tab_at(index);
        }
        index.is_some()
    }
}

define_class!(
    /// サイドバーの右端。左右にドラッグして幅を変える（細くしすぎるとファビコンだけの表示になる）
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSidebarDivider"]
    pub(crate) struct SidebarDivider;

    impl SidebarDivider {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::columnResizeCursor());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_sidebar(x);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_sidebar(x);
                app.save_sidebar_width();
            }
        }
    }
);

impl SidebarDivider {
    /// ドラッグしているウィンドウと、カーソルの左端からの位置
    fn drag_target(&self, event: &NSEvent) -> Option<(Retained<WindowController>, f64)> {
        let root = self.window()?.contentView()?;
        let point = root.convertPoint_fromView(event.locationInWindow(), None);
        Some((controller_for_view(self)?, point.x))
    }
}

/// サイドバーの右端の、幅を変えるためにつかむ部分を作る（位置は layout_content が決める）
pub(crate) fn make_sidebar_divider(mtm: MainThreadMarker) -> Retained<NSView> {
    // SAFETY: SidebarDivider は NSView の子クラスで、init で使える状態になる
    let divider: Retained<SidebarDivider> = unsafe { msg_send![SidebarDivider::alloc(mtm), init] };
    divider.setAccessibilityElement(true);
    // SAFETY: AppKit が定義する定数を読むだけ
    divider.setAccessibilityRole(Some(unsafe { NSAccessibilitySplitterRole }));
    divider.setAccessibilityLabel(Some(&NSString::from_str("サイドバーの幅")));
    Retained::into_super(divider)
}

impl WindowController {
    /// ドラッグ中のサイドバーの幅を、カーソルの位置 `x` に合わせる。
    /// SIDEBAR_COMPACT_THRESHOLD より細くしたらファビコンだけの表示にし、切り替わるときはアニメーションする
    pub(crate) fn resize_sidebar(&self, x: f64) {
        let ivars = self.ivars();
        let compact = x < SIDEBAR_COMPACT_THRESHOLD;
        if !compact {
            ivars
                .sidebar_width
                .set(x.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH));
        }
        if compact == ivars.sidebar_compact.get() {
            self.layout_content();
        } else {
            ivars.sidebar_compact.set(compact);
            self.animate_sidebar();
        }
    }

    /// ドラッグし終えた。次に開くウィンドウのために幅を保存する（ファビコンだけなら SIDEBAR_COMPACT_WIDTH）
    pub(crate) fn save_sidebar_width(&self) {
        let ivars = self.ivars();
        let width = if ivars.sidebar_compact.get() {
            SIDEBAR_COMPACT_WIDTH
        } else {
            ivars.sidebar_width.get()
        };
        NSUserDefaults::standardUserDefaults().setDouble_forKey(
            width,
            &NSString::from_str(crate::window::settings::DEFAULTS_SIDEBAR_WIDTH),
        );
    }
}

/// タブの行のファビコンの左の余白。フォルダに入れたタブは字下げする。Split View の 2 つのタブは、
/// 左のタブの置き場所（フォルダ）に合わせて字下げする（細い表示では字下げしない）
fn row_indent(
    tabs: &[super::Tab],
    tab: &super::Tab,
    split: Option<(super::TabId, super::TabId)>,
    compact: bool,
) -> f64 {
    if compact {
        return TAB_ICON_LEADING;
    }
    let split_right = split.is_some_and(|(_, right)| right == tab.id);
    let lead = split
        .filter(|_| split_right)
        .and_then(|(left, _)| tabs.iter().find(|t| t.id == left))
        .unwrap_or(tab);
    let folder = if lead.folder.is_some() && !lead.pinned {
        super::tab_groups::FOLDER_INDENT
    } else {
        0.0
    };
    TAB_ICON_LEADING + folder
}
