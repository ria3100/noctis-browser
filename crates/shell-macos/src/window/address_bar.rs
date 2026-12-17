// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! アドレスバー（入力・候補・鍵の表示）。

use crate::cocoa::select_all_text;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSBox, NSBoxType, NSButton, NSColor, NSControl, NSEvent, NSEventType,
    NSFocusRingType, NSFont, NSLineBreakMode, NSResponder, NSStackView, NSTextField, NSTextView,
    NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSPoint, NSString};
use url::Url;

use crate::ui::{is_same_object, secondary_symbol_button, symbol_image};
use crate::webkit::load;
use crate::window::WindowController;
use crate::{library, security, suggestions};

define_class!(
    /// アドレスバーの中身を並べるビュー。文字欄の上下の空いたところを押しても、
    /// 文字欄を押したことにする（カプセル全体を押せる範囲にする）。
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAddressBarContent"]
    struct AddressBarContent;

    impl AddressBarContent {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: NSView の同名のメソッドを呼ぶだけ
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            match hit {
                Some(view) if is_same_object(&*view, self) => self
                    .subviews()
                    .to_vec()
                    .into_iter()
                    .find(|subview| subview.isKindOfClass(NSTextField::class())),
                other => other,
            }
        }
    }
);

define_class!(
    /// アドレスバーの文字欄。編集していないときにクリックしたら、全体を選ぶ
    /// （すぐに打ち直せるように。ドラッグして一部を選んだときは、その選択のままにする）
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAddressField"]
    struct AddressField;

    impl AddressField {
        /// クリックで入力の対象になったら、そのクリックの終わりに全体を選ぶ印を付ける
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: NSTextField の同名のメソッドを呼ぶだけ
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            let by_click = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .is_some_and(|e| e.r#type() == NSEventType::LeftMouseDown);
            SELECT_ALL_ON_CLICK.set(became && by_click);
            became
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            // SAFETY: NSTextField の同名のメソッドを呼ぶだけ（編集を始め、マウスを離すまで追う）
            let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            let caret_only = self
                .currentEditor()
                .is_some_and(|e| e.selectedRange().length == 0);
            if SELECT_ALL_ON_CLICK.replace(false)
                && caret_only
                && let Some(editor) = self.currentEditor()
            {
                // 編集中の文字だけを選ぶ（selectText は編集を終えて始め直すので、決定の操作が送られ、
                // ページを読み込み直してしまう）
                // SAFETY: sender は使われず、nil でよい
                unsafe { editor.selectAll(None) };
            }
        }
    }
);

thread_local! {
    /// アドレスバーがクリックで入力の対象になったところ（そのクリックの終わりに全体を選ぶ）
    static SELECT_ALL_ON_CLICK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl AddressBarContent {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSView の init を呼ぶだけ
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

pub(crate) const ADDRESS_BAR_MIN_WIDTH: f64 = 240.0;

pub(crate) const ADDRESS_BAR_MAX_WIDTH: f64 = 640.0;

/// 高さ。ツールバー（40pt）の上下に 8pt ずつ余白を残す。ツールバーが項目に許す高さ（約 23pt）より高いので、
/// toolbar.rs で入れ物に入れてはみ出させる
pub(crate) const ADDRESS_BAR_HEIGHT: f64 = 24.0;

/// 角の丸み（サイドバーのタブの行とそろえる）
pub(crate) const ADDRESS_BAR_CORNER_RADIUS: f64 = super::sidebar::TAB_ROW_CORNER_RADIUS;

/// アドレスバーの文字の大きさ（Safari のアドレスバーと同じ）
pub(crate) const ADDRESS_BAR_FONT_SIZE: f64 = 13.0;

/// アドレスバー背景の濃さ（文字色に対する不透明度）
pub(crate) const ADDRESS_BAR_FILL_ALPHA: f64 = 0.1;

/// ダークのテーマでのアドレスバーの背景の濃さ（サイドバーの表示中のタブの行と同じ）
const ADDRESS_BAR_DARK_FILL_ALPHA: f64 = 0.18;

/// アドレスバーの左右の内側の余白
pub(crate) const ADDRESS_BAR_PADDING: f64 = 10.0;

/// プライベートウィンドウのアドレスバーの背景（紫）の濃さ
pub(crate) const PRIVATE_ADDRESS_BAR_ALPHA: f64 = 0.35;

/// アドレスバーの右端から星（ブックマーク）までの間隔
pub(crate) const BOOKMARK_BUTTON_INSET: f64 = 6.0;

/// アドレスバーの右端に並べるボタン（翻訳・広告ブロック・星）の間隔
const TRAILING_BUTTON_SPACING: f64 = 6.0;

/// パスワードアプリを開くボタンのアイコン（パスワードの欄があるページでだけ出す）
const PASSWORD_SYMBOL: &str = "key";

/// 翻訳のボタンのアイコン（訳してあるときは、アクセントカラーで塗る）
const TRANSLATE_SYMBOL: &str = "translate";

/// 広告ブロックのボタンのアイコン（ブロックしている / このサイトでは止めている）
const BLOCKER_ON_SYMBOL: &str = "shield.lefthalf.filled";
const BLOCKER_OFF_SYMBOL: &str = "shield.slash";

impl WindowController {
    /// アドレスバーを作る（ツールバーの左右中央に置く。幅は空きに合わせて最小〜最大の間で伸縮）。
    /// 見た目は Zen ブラウザに合わせ、枠なしの文字欄を半透明の角丸の背景（NSBox）に載せる
    /// アドレスバーの文字欄（枠と背景のない 1 行の入力欄）
    fn make_address_field(&self) -> Retained<NSTextField> {
        // SAFETY: NSTextField のクラスメソッドを、子クラスに対して呼ぶだけ（子クラスのインスタンスが返る）
        let address_bar: Retained<AddressField> = unsafe {
            msg_send![AddressField::class(), textFieldWithString: &*NSString::from_str("")]
        };
        let address_bar = Retained::into_super(address_bar);
        address_bar.setBezeled(false);
        address_bar.setDrawsBackground(false);
        address_bar.setFocusRingType(NSFocusRingType::None);
        address_bar.setUsesSingleLineMode(true);
        address_bar.setFont(Some(&NSFont::systemFontOfSize(ADDRESS_BAR_FONT_SIZE)));
        // ダークのテーマでは白にする（標準の文字の色は灰色に寄って見える）
        address_bar.setTextColor(Some(&crate::ui::appearance_color(
            NSColor::labelColor(),
            NSColor::whiteColor(),
        )));
        address_bar.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        address_bar
            .setPlaceholderString(Some(&NSString::from_str("検索または Web サイト名を入力")));
        address_bar.setTranslatesAutoresizingMaskIntoConstraints(false);
        // SAFETY: self はウィンドウが閉じるまで生きている（target と delegate は弱参照）
        unsafe {
            address_bar.setTarget(Some(self));
            address_bar.setAction(Some(sel!(addressEntered:)));
            // 入力中の候補（controlTextDidChange: など）を受け取る
            address_bar.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        address_bar
    }

    /// アドレスバーの右端に並べるボタン（翻訳・広告ブロック・星）と、それを並べた NSStackView
    fn make_trailing_buttons(&self) -> (Retained<NSStackView>, [Retained<NSButton>; 5]) {
        let mtm = self.mtm();
        let password_button = secondary_symbol_button(
            mtm,
            PASSWORD_SYMBOL,
            "パスワードアプリを開く",
            self,
            sel!(openPasswordsApp:),
        );
        password_button.setToolTip(Some(&NSString::from_str("パスワードアプリを開く")));
        let reader_button = secondary_symbol_button(
            mtm,
            super::reader::READER_SYMBOL,
            "リーダーモード",
            self,
            sel!(toggleReader:),
        );
        let translate_button =
            secondary_symbol_button(mtm, TRANSLATE_SYMBOL, "翻訳", self, sel!(translatePage:));
        let blocker_button = secondary_symbol_button(
            mtm,
            BLOCKER_ON_SYMBOL,
            "広告ブロック",
            self,
            sel!(toggleSiteContentBlocking:),
        );
        let bookmark_button = secondary_symbol_button(
            mtm,
            "star",
            "ブックマークに追加",
            self,
            sel!(toggleBookmark:),
        );
        let trailing = NSStackView::stackViewWithViews(
            &NSArray::from_slice(&[
                password_button.as_super().as_super(),
                reader_button.as_super().as_super(),
                translate_button.as_super().as_super(),
                blocker_button.as_super().as_super(),
                bookmark_button.as_super().as_super(),
            ]),
            mtm,
        );
        trailing.setSpacing(TRAILING_BUTTON_SPACING);
        trailing.setTranslatesAutoresizingMaskIntoConstraints(false);
        for button in [
            &password_button,
            &reader_button,
            &translate_button,
            &blocker_button,
            &bookmark_button,
        ] {
            button.setHidden(true);
        }
        (
            trailing,
            [
                password_button,
                reader_button,
                translate_button,
                blocker_button,
                bookmark_button,
            ],
        )
    }

    /// アドレスバー（Split View のもう一方のカプセルも）の板を整える。角を丸め、テーマに合わせて塗る
    /// （プライベートウィンドウは紫）
    pub(super) fn style_address_plate(&self, plate: &NSBox) {
        plate.setBoxType(NSBoxType::Custom);
        plate.setTitlePosition(NSTitlePosition::NoTitle);
        plate.setBorderWidth(0.0);
        plate.setCornerRadius(ADDRESS_BAR_CORNER_RADIUS);
        plate.setContentViewMargins(objc2_foundation::NSSize::new(0.0, 0.0));
        let fill = if self.is_private() {
            NSColor::systemPurpleColor().colorWithAlphaComponent(PRIVATE_ADDRESS_BAR_ALPHA)
        } else {
            crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ADDRESS_BAR_DARK_FILL_ALPHA)
        };
        plate.setFillColor(&fill);
        plate.setTranslatesAutoresizingMaskIntoConstraints(false);
    }

    /// アドレスバーの板
    fn make_address_plate(&self) -> Retained<NSBox> {
        let plate = NSBox::new(self.mtm());
        self.style_address_plate(&plate);
        plate
    }

    pub(super) fn make_address_bar(&self) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        let address_bar = self.make_address_field();

        // サイドバーのタブの行と同じく、角を丸めた板を塗る（Liquid Glass は使わない）
        let address_box = self.make_address_plate();
        // プライベートウィンドウは、ダーク表示と紫がかったアドレスバーで見分けられるようにする
        if self.is_private() {
            address_bar.setPlaceholderString(Some(&NSString::from_str(
                "プライベートブラウズ — 検索または Web サイト名を入力",
            )));
        }
        let content = AddressBarContent::new(mtm);
        address_box.setContentView(Some(&content));
        content.addSubview(&address_bar);
        // 左端の鍵（接続の安全性。押すと説明と証明書を出す）
        let security_button = secondary_symbol_button(
            mtm,
            "lock.fill",
            "安全な接続",
            self,
            sel!(showSecurityInfo:),
        );
        security_button.setHidden(true);
        content.addSubview(&security_button);
        security_button
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), BOOKMARK_BUTTON_INSET)
            .setActive(true);
        security_button
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        // 右端に鍵（パスワード）・翻訳・広告ブロック・星（ブックマーク）を並べる（隠したボタンは詰める）
        let (
            trailing,
            [
                password_button,
                reader_button,
                translate_button,
                blocker_button,
                bookmark_button,
            ],
        ) = self.make_trailing_buttons();
        content.addSubview(&trailing);
        trailing
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -BOOKMARK_BUTTON_INSET)
            .setActive(true);
        trailing
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        // 鍵を出すときと出さないときで、文字欄の左端を切り替える（refresh_security_button）
        let leading_plain = address_bar
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), ADDRESS_BAR_PADDING);
        leading_plain.setActive(true);
        let leading_with_icon = address_bar
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&security_button.trailingAnchor(), 4.0);
        address_bar
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&trailing.leadingAnchor(), -4.0)
            .setActive(true);
        address_bar
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        address_box
            .heightAnchor()
            .constraintEqualToConstant(ADDRESS_BAR_HEIGHT)
            .setActive(true);
        // 幅の決まりは入れ物に付ける（Split View のときは、入れ物の中を左右に分ける）
        let holder = self.make_address_holder(&address_box);
        let _ = ivars.address_holder.set(holder);
        let _ = ivars.address_box.set(address_box);
        let _ = ivars.bookmark_button.set(bookmark_button);
        let _ = ivars.translate_button.set(translate_button);
        let _ = ivars.reader_button.set(reader_button);
        let _ = ivars.password_button.set(password_button);
        let _ = ivars.blocker_button.set(blocker_button);
        let _ = ivars
            .security_button
            .set((security_button, leading_plain, leading_with_icon));
        let _ = ivars.address_bar.set(address_bar);
    }

    pub(crate) fn select_address_bar(&self) {
        if let Some(field) = self.ivars().address_bar.get() {
            select_all_text(field);
        }
    }

    pub(crate) fn is_address_bar(&self, control: &NSControl) -> bool {
        self.ivars()
            .address_bar
            .get()
            .is_some_and(|a| is_same_object(&**a, control))
    }

    /// アドレスバーの入力中のキー操作。↑↓ で候補を選び、esc で候補を閉じる。処理したら true
    pub(crate) fn address_bar_command(&self, text_view: &NSTextView, command: Sel) -> bool {
        let Some(popup) = self.ivars().suggestions.get().filter(|p| p.is_visible()) else {
            return false;
        };
        let delta = if command == sel!(moveDown:) {
            1
        } else if command == sel!(moveUp:) {
            -1
        } else if command == sel!(cancelOperation:) {
            // 選ぶ前の入力に戻して候補を閉じる
            text_view.setString(&NSString::from_str(&popup.typed()));
            self.hide_suggestions();
            return true;
        } else {
            return false;
        };
        if let Some(text) = popup.move_selection(delta) {
            text_view.setString(&NSString::from_str(&text));
        }
        true
    }

    /// アドレスバーの入力に合う候補（ブックマークと履歴）を出す
    pub(crate) fn update_suggestions(&self) {
        let (Some(window), Some(address_bar), Some(anchor)) = (
            self.ivars().window.get(),
            self.ivars().address_bar.get(),
            self.ivars().address_box.get(),
        ) else {
            return;
        };
        let typed = address_bar.currentEditor().map_or_else(
            || address_bar.stringValue().to_string(),
            |editor| editor.string().to_string(),
        );
        let items = if typed.trim().is_empty() {
            Vec::new()
        } else {
            library::with_storage(&self.library_space(), |s| {
                s.suggestions(&typed, suggestions::LIMIT)
            })
            .and_then(Result::ok)
            .unwrap_or_default()
        };
        let popup = self
            .ivars()
            .suggestions
            .get_or_init(|| suggestions::SuggestionsPopup::new(self.mtm()));
        popup.show(window, anchor, &typed, items);
    }

    pub(crate) fn hide_suggestions(&self) {
        if let Some(popup) = self.ivars().suggestions.get() {
            popup.hide();
        }
    }

    /// 候補をクリックした。表示中のタブで開く
    pub(crate) fn suggestion_clicked(&self, index: usize) {
        let url = self
            .ivars()
            .suggestions
            .get()
            .and_then(|p| p.url_at(index))
            .and_then(|u| Url::parse(&u).ok());
        self.hide_suggestions();
        let Some(url) = url else {
            return;
        };
        if self.active_web_view().is_none() {
            self.open_blank_tab();
        }
        if let Some(web_view) = self.active_web_view() {
            if let Some(address_bar) = self.ivars().address_bar.get() {
                address_bar.setStringValue(&NSString::from_str(url.as_str()));
            }
            load(&web_view, &url);
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
        }
    }

    /// アドレスバーの鍵を、表示中のページの接続の安全性に合わせる
    pub(crate) fn refresh_security_button(&self) {
        let Some((button, leading_plain, leading_with_icon)) = self.ivars().security_button.get()
        else {
            return;
        };
        // 設定を開いている間は、ページの鍵を出さない
        let symbol = self
            .active_web_view()
            .filter(|_| !self.settings_visible())
            .and_then(|web_view| security::symbol(security::state(&web_view)));
        if let Some((name, label)) = symbol {
            button.setImage(symbol_image(name, label).as_deref());
            button.setToolTip(Some(&NSString::from_str(label)));
            button.setHidden(false);
            leading_plain.setActive(false);
            leading_with_icon.setActive(true);
        } else {
            button.setHidden(true);
            leading_with_icon.setActive(false);
            leading_plain.setActive(true);
        }
    }
}

impl WindowController {
    /// アドレスバーの翻訳のボタンを、表示中のタブの翻訳の状態に合わせる（Web のページでなければ隠す）
    pub(crate) fn refresh_translate_button(&self) {
        let Some(button) = self.ivars().translate_button.get() else {
            return;
        };
        button.setHidden(self.active_host().is_none() || self.settings_visible());
        let (tint, tip) = match self.active_translation() {
            super::translation::Translation::Original => {
                (NSColor::secondaryLabelColor(), "ページを翻訳")
            }
            super::translation::Translation::Translating(_) => (
                NSColor::controlAccentColor(),
                "翻訳しています（押すと原文に戻す）",
            ),
            super::translation::Translation::Translated => {
                (NSColor::controlAccentColor(), "原文を表示")
            }
        };
        button.setContentTintColor(Some(&tint));
        button.setToolTip(Some(&NSString::from_str(tip)));
        self.refresh_reader_button();
    }

    /// アドレスバーの広告ブロックのボタンを、表示中のページに合わせる（使えないときは隠す）
    pub(crate) fn refresh_blocker_button(&self) {
        let Some(button) = self.ivars().blocker_button.get() else {
            return;
        };
        let host = self.active_host();
        let usable =
            crate::content_blocker::enabled() && host.is_some() && !self.settings_visible();
        button.setHidden(!usable);
        let Some(host) = host.filter(|_| usable) else {
            return;
        };
        let domain = crate::content_blocker::site_domain(&host);
        let (symbol, tip) =
            if crate::content_blocker::is_exception(self.current_space().as_deref(), &host) {
                (
                    BLOCKER_OFF_SYMBOL,
                    format!("{domain} ではブロックしていません（押すとブロックする）"),
                )
            } else {
                (
                    BLOCKER_ON_SYMBOL,
                    format!("{domain} で広告とトラッカーをブロックしています（押すと止める）"),
                )
            };
        button.setImage(symbol_image(symbol, "広告ブロック").as_deref());
        button.setToolTip(Some(&NSString::from_str(&tip)));
    }
}
