// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ブラウザのウィンドウ 1 つ分（タブ・ツールバー・サイドバー・下部ターミナル）。

mod address_bar;
pub(crate) mod agent_client_settings;
mod agent_prompt_settings;
mod bookmarks;
mod browser_import;
mod chat_column;
mod context_menu;
mod cookie_consent;
pub(crate) mod extension_bridge;
mod extension_settings;
mod extension_toolbar;
pub(crate) mod favicon;
mod find;
mod inline_explain;
mod layout;
mod new_tab_page;
mod page_web_view;
mod palette;
pub(crate) mod passwords;
mod peek;
mod reader;
mod recipe_settings;
mod recipes;
mod registry;
pub(crate) mod responsive;
mod settings;
mod settings_window;
mod sidebar;
mod sidebar_widgets;
mod site_stacks;
pub(crate) mod space_terminal;
mod spaces;
mod split;
mod split_address;
mod split_sidebar;
mod tab_activity;
mod tab_drag;
pub(crate) mod tab_groups;
pub(crate) mod tab_sleep;
mod tabs;
mod terminal_notify;
mod terminal_strip;
mod toolbar;
mod toolbar_button;
mod translation;

pub(crate) use layout::PAGE_CORNER_RADIUS;
pub(crate) use new_tab_page::shortcuts_changed;
pub(crate) use recipes::{
    fill_recipe_menu, open_agent_session, start_scheduler as start_recipe_scheduler,
};
pub(crate) use terminal_notify::{open_notified_terminal, terminal_command_finished};

/// 広告とトラッカーの規則が変わった。すべてのウィンドウのタブに入れ直す
pub(crate) fn refresh_content_blocking() {
    for controller in all_controllers() {
        for tab in controller.ivars().tabs.borrow().iter() {
            crate::content_blocker::install(&tab.web_view, tab.space.as_deref());
        }
        controller.refresh_blocker_button();
    }
}

/// `domain`（先頭の www. を除いたもの）のページを開いているタブを、すべてのウィンドウで読み込み直す
pub(crate) fn reload_tabs_on_domain(domain: &str) {
    for controller in all_controllers() {
        for tab in controller.ivars().tabs.borrow().iter() {
            let host = tab
                .web_view
                .url()
                .and_then(|url| url.host())
                .map(|h| h.to_string());
            if host.is_some_and(|h| crate::content_blocker::site_domain(&h) == domain) {
                tab.web_view.reload_page();
            }
        }
    }
}

/// Web 拡張機能を入れた・外した・切り替えた・読み込めた。ツールバーのボタンと設定を作り直す。
/// 設定のスイッチの action の中からも呼ばれるので、送り手のビューを消さないよう後で作り直す
pub(crate) fn extensions_changed() {
    let block = block2::RcBlock::new(|| {
        for controller in all_controllers() {
            controller.refresh_extension_buttons();
            controller.refresh_extension_settings();
        }
    });
    // SAFETY: メインキューはブロックをメインスレッドで動かす（呼ぶのもメインスレッド）
    unsafe { objc2_foundation::NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}
pub(crate) use registry::{
    all_controllers, controller_for_view, controller_for_window, front_controller, register,
};
pub(crate) use settings::{Theme, search_engine};
pub(crate) use tabs::{Activation, AddressText, AgentTab};
pub(crate) use toolbar::toolbar_symbol;
pub(crate) use toolbar_button::ToolbarButton;

use crate::cocoa::{
    NavigationActionExt, NavigationResponseExt, WebViewExt, keep_when_closed, select_all_text,
};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;

use block2::RcBlock;
use noctis_core::find::Direction;
use noctis_core::tabs::Neighbor;
use noctis_core::zoom;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication,
    NSAutoresizingMaskOptions, NSBackingStoreType, NSBox, NSButton, NSControl,
    NSControlTextEditingDelegate, NSEvent, NSEventModifierFlags, NSImage, NSLayoutConstraint,
    NSMenu, NSMenuDelegate, NSMenuItem, NSModalResponse, NSModalResponseAbort, NSModalResponseOK,
    NSResponder, NSSavePanel, NSSearchFieldDelegate, NSStackView, NSTextField, NSTextFieldDelegate,
    NSTextView, NSToolbar, NSToolbarDelegate, NSToolbarItem, NSToolbarItemValidation, NSView,
    NSVisualEffectView, NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
    NSWindowToolbarStyle,
};
use objc2_foundation::{
    NSArray, NSError, NSKeyValueObservingOptions, NSNotification, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    NSURL, NSURLSession, NSUserDefaults,
};
use objc2_web_kit::{
    WKDownload, WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKPermissionDecision,
    WKSecurityOrigin, WKUIDelegate, WKWebExtensionTabChangedProperties, WKWebView,
    WKWebViewConfiguration, WKWindowFeatures,
};
use url::Url;

use crate::app::{open_browser_window, save_all_sessions};
use crate::pdf::write_pdf;
use crate::site_permissions::{self, Permission};
use crate::ui::{self, FlippedView, is_same_object};
use crate::webkit::{blocked_port_of, responds_to, show_blocked_port_page};
use crate::webkit::{
    is_attachment, is_muted, link_new_tab_disposition, load, permission_decision,
    private_configuration, set_muted, show_inspector,
};
use crate::window::find::FindMode;
use crate::window::layout::{DEFAULTS_TERMINAL_HEIGHT, TERMINAL_DEFAULT_HEIGHT};
use crate::window::settings::{
    DEFAULTS_SIDEBAR_COMPACT_LEGACY, DEFAULTS_SIDEBAR_HIDDEN, DEFAULTS_SIDEBAR_WIDTH,
};
use crate::window::sidebar::{
    SIDEBAR_COMPACT_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SIDEBAR_WIDTH, TabRow,
};
use crate::window::tab_drag::TabDrag;
use crate::window::tabs::snapshot_tab;
use crate::window::toolbar::{
    ITEM_BACK, ITEM_FORWARD, ITEM_RELOAD, MORE_MENU_GAP, toolbar_identifiers,
};
use crate::{
    downloads, find_bar, library, link_status, menu, notifications, prompts, security, session,
    site_data, space, suggestions, terminal,
};

/// 最後に動かした・大きさを変えたウィンドウの位置と大きさ（NSUserDefaults のキー）。
/// 保存したウィンドウがないとき（初めての起動や、すべて閉じてから開いたとき）に使う
const DEFAULTS_WINDOW_FRAME: &str = "BrowserWindowFrame";

pub(crate) const INITIAL_WIDTH: f64 = 1200.0;

pub(crate) const INITIAL_HEIGHT: f64 = 800.0;

/// KVO で監視する WKWebView のプロパティ
pub(crate) const OBSERVED_KEYS: [&str; 7] = [
    "title",
    "URL",
    "canGoBack",
    "canGoForward",
    "loading",
    "hasOnlySecureContent",
    // 音が鳴っているか（非公開のプロパティ。タブの行のスピーカーに使う）
    "_isPlayingAudio",
];

/// タブの ID（アプリの中で一意。閉じたタブの ID は使い回さない）
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TabId(u64);

thread_local! {
    /// 最後に渡したタブの ID（すべてのウィンドウで共有する。エージェントがタブを指すのに使う）
    static LAST_TAB_ID: Cell<u64> = const { Cell::new(0) };
}

impl TabId {
    /// 新しいタブの ID
    fn allocate() -> Self {
        Self(LAST_TAB_ID.with(|last| {
            last.set(last.get() + 1);
            last.get()
        }))
    }

    /// 値そのもの（エージェントの対応表に使う）
    pub(crate) fn raw(self) -> u64 {
        self.0
    }

    /// ボタンの tag に入れる値
    pub(crate) fn tag(self) -> isize {
        isize::try_from(self.0).expect("タブの ID は isize に収まる")
    }

    /// ボタンの tag から戻す（タブの ID でない値なら None）
    pub(crate) fn from_tag(tag: isize) -> Option<Self> {
        u64::try_from(tag).ok().map(Self)
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "ピン留め・パスワードの欄・開いているカラムなど、互いに関係しないタブの状態"
)]
pub(crate) struct Tab {
    id: TabId,
    web_view: Retained<WKWebView>,
    /// ページのファビコン（読み込めていなければ None）
    favicon: Option<Retained<NSImage>>,
    /// いちばん新しく取りに行ったファビコンの URL（古い取得の結果で上書きしないため）
    favicon_href: Option<String>,
    /// 前回から復元したまま、まだ読み込んでいないページ（初めて表示するときに読み込む）
    pending: Option<session::SavedTab>,
    /// ページの翻訳の状態
    translation: translation::Translation,
    /// タブのスペースの ID（プライベートウィンドウのタブは None）
    space: Option<String>,
    /// AI エージェントが操作中か（表示中でなくても隠さず、表示中のタブの下に重ねる）
    agent_operated: bool,
    /// レスポンシブデザインモードの状態（入っていなければ None）
    responsive: Option<responsive::Emulation>,
    /// ピン留めしたタブか（スペースの先頭に並べる）
    pinned: bool,
    /// 入れているフォルダの ID（スペースの中のフォルダ）
    folder: Option<String>,
    /// 最後に表示していた時刻（使っていないタブをスリープするときに見る）
    last_active: std::time::Instant,
    /// 読み込んだページにパスワードの欄があったか（アドレスバーに鍵のボタンを出す）
    has_password_field: bool,
    /// このタブでエージェントのカラムと下部ターミナルを開いているか（タブごとに持つ）
    chat_open: bool,
    terminal_open: bool,
    /// このタブの会話（エージェントのセッションの保存用の ID。まだ話していなければ None）
    chat_session: Option<String>,
    /// このタブのターミナル（初めて開いたときに作る。タブを閉じるとシェルを終了する）
    terminal: Option<Retained<terminal::TerminalView>>,
}

/// ウィンドウの種類
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WindowKind {
    #[default]
    Normal,
    /// プライベートウィンドウ（Cookie などを保存せず、履歴にもタブの保存にも残さない）
    Private,
}

#[derive(Default)]
pub(crate) struct Ivars {
    kind: WindowKind,
    window: OnceCell<Retained<NSWindow>>,
    address_bar: OnceCell<Retained<NSTextField>>,
    /// アドレスバーの背景（ツールバーにはこれを置く）
    address_box: OnceCell<Retained<NSBox>>,
    /// アドレスバーの入れ物（ツールバーの項目の中身。Split View のときは左右に分ける）
    address_holder: OnceCell<split_address::AddressHolder>,
    /// ツールバーの左のボタン（サイドバー・戻る・進む・再読み込み）。Split View のアドレスバーが重ならないように使う
    navigation_stack: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    /// アドレスバーの右端の星（ブックマークに追加 / 削除）
    bookmark_button: OnceCell<Retained<NSButton>>,
    /// アドレスバーの左端の鍵と、文字欄の左端の制約（鍵なし / 鍵あり）
    security_button: OnceCell<(
        Retained<NSButton>,
        Retained<NSLayoutConstraint>,
        Retained<NSLayoutConstraint>,
    )>,
    /// 読み込み中のエラーページ（履歴に残さないために見分ける）
    error_pages: RefCell<Vec<Retained<WKNavigation>>>,
    /// アドレスバーの入力中に出す候補（初めて使うときに作る）
    suggestions: OnceCell<suggestions::SuggestionsPopup>,
    toolbar: OnceCell<Retained<NSToolbar>>,
    /// ツールバーの背面に敷く、ウィンドウの後ろ（デスクトップ）を透かすぼかし
    toolbar_backdrop: OnceCell<Retained<NSVisualEffectView>>,
    /// 垂直タブのサイドバー（ツールバーの下、ウィンドウの左端）
    sidebar: OnceCell<Retained<NSVisualEffectView>>,
    /// サイドバーのタブの行を縦に並べるビュー
    tab_list: OnceCell<Retained<NSStackView>>,
    /// tab_list を載せるスクロールビューの中身（ドラッグ中の行の写しもここに置く）
    tab_list_document: OnceCell<Retained<FlippedView>>,
    /// サイドバー上端の「新しいタブ」の文字（ファビコンだけの表示では消す）
    sidebar_new_tab_title: OnceCell<Retained<NSButton>>,
    /// サイドバーのタブの行（tabs と同じ順。足りない分は作り、余った分は外す）
    tab_rows: RefCell<Vec<TabRow>>,
    /// サイドバーでドラッグ中のタブ
    tab_drag: RefCell<Option<TabDrag>>,
    /// サイドバーでカーソルが乗っているタブの行（閉じるボタンを出す）
    hovered_tab: Cell<Option<TabId>>,
    sidebar_hidden: Cell<bool>,
    /// サイドバーをファビコンだけの細い表示にしているか（右端のドラッグで切り替わる）
    sidebar_compact: Cell<bool>,
    /// 文字を出すときのサイドバーの幅（右端のドラッグで変わる）
    sidebar_width: Cell<f64>,
    /// サイドバーの右端の、幅を変えるためにつかむ部分
    sidebar_divider: OnceCell<Retained<NSView>>,
    /// 右側のチャットのカラム（初めて開くときに作る）
    chat_panel: OnceCell<Retained<crate::chat::ChatPanel>>,
    /// 新しいタブのページ（何も読み込んでいないタブの上に重ねる。初めて要るときに作る）
    new_tab_page: OnceCell<Retained<new_tab_page::NewTabPage>>,
    /// レスポンシブデザインモードの端末を選ぶバー（初めて入るときに作る）
    responsive_bar: OnceCell<responsive::Bar>,
    /// コマンドパレット（初めて開くときに作る）
    palette: OnceCell<Retained<palette::Palette>>,
    /// ツールバーの広告ブロックのボタン
    /// アドレスバーの中の、広告ブロックと翻訳のボタン
    blocker_button: OnceCell<Retained<NSButton>>,
    translate_button: OnceCell<Retained<NSButton>>,
    /// アドレスバーのリーダーモードのボタン
    reader_button: OnceCell<Retained<NSButton>>,
    /// アドレスバーの鍵のボタン（パスワードアプリを開く）
    password_button: OnceCell<Retained<NSButton>>,
    /// ツールバーの拡張機能のボタンを並べる入れ物と、パズルのボタン
    extensions_stack: OnceCell<Retained<NSStackView>>,
    extensions_button: OnceCell<Retained<NSButton>>,
    /// 拡張機能のボタンの項目（拡張が 1 つもなければ隠す）
    extensions_item: OnceCell<Retained<NSToolbarItem>>,
    /// ツールバーに出している拡張のボタン（拡張の ID と組で）
    extension_buttons: RefCell<Vec<(String, Retained<NSButton>)>>,
    /// 拡張のボタン・メニューの項目の tag が指す拡張の ID（表示中のスペースで有効な拡張の順）
    extension_ids: RefCell<Vec<String>>,
    /// ツールバーのチャットのボタン
    chat_button: OnceCell<Retained<toolbar_button::ToolbarButton>>,
    /// 左右に並べている 2 つのタブ（左・右）
    split: Cell<Option<(TabId, TabId)>>,
    /// サイドバーで Split View の 2 つのタブの行の後ろに敷く、背景と枠
    split_group: OnceCell<Retained<NSBox>>,
    /// split_group を 2 つの行に合わせる制約（組が変わったら作り直す）
    split_group_constraints: RefCell<Vec<Retained<NSLayoutConstraint>>>,
    /// 新しいタブのページを出しているタブ（Split View では、表示中でない側のこともある）
    new_tab_page_tab: Cell<Option<TabId>>,
    /// 並べたタブの境目（ドラッグで幅を変える）
    split_divider: OnceCell<Retained<NSView>>,
    /// 並べたタブの、左の幅の割合（0〜1）
    split_ratio: Cell<f64>,
    /// 並べたタブの境目の操作の状態
    split_drag: Cell<split::SplitDrag>,
    /// リンクのプレビュー（開いていなければ None）
    peek: RefCell<Option<peek::Peek>>,
    /// カーソルの下のリンク（右クリックの「リンクをプレビュー」で使う）
    hovered_link: RefCell<Option<String>>,
    /// 選んだ文字のそばに出している解説（ポップオーバーと、選んだ文章）
    inline_explanation: RefCell<Option<(Retained<objc2_app_kit::NSPopover>, String)>>,
    /// サイドバーのフォルダの見出し
    folder_headers: RefCell<Vec<tab_groups::FolderHeader>>,
    /// サイドバーで同じサイトのタブをまとめた状態（見出し・たたんでいるもの）
    site_stacks: RefCell<site_stacks::SiteStacks>,
    /// チャットのカラムの左端の、幅を変えるためにつかむ部分
    chat_divider: OnceCell<Retained<NSView>>,
    chat_visible: Cell<bool>,
    chat_width: Cell<f64>,
    /// サイドバーの下部のウィジェット
    sidebar_widgets: OnceCell<sidebar_widgets::SidebarWidgets>,
    /// 設定を開いているか（ウィンドウの中に重ねて出す）
    settings_visible: Cell<bool>,
    /// 設定の部品（分類の行と右側の中身）
    settings_ui: OnceCell<settings_window::SettingsUi>,
    /// 「…」メニューのズームの倍率表示
    zoom_label: OnceCell<Retained<NSTextField>>,
    /// ファビコンを取得するセッション（完了処理はメインスレッドで動く）
    favicon_session: OnceCell<Retained<NSURLSession>>,
    /// WKWebView を並べる領域（サイドバーの右。上端はツールバーの下に潜る）
    container: OnceCell<Retained<NSView>>,
    /// ページの板のまわり（サイドバーの右、ツールバーの下）に敷く、ツールバーと同じぼかし
    frame_backdrop: OnceCell<Retained<NSVisualEffectView>>,
    /// プライベートウィンドウのタブで共有する設定（通常のウィンドウはスペースごとの設定を使う）
    configuration: OnceCell<Retained<WKWebViewConfiguration>>,
    /// タブ（表示順）
    tabs: RefCell<Vec<Tab>>,
    active_tab: Cell<Option<TabId>>,
    /// 閉じたタブ（新しいものが末尾）と閉じたときの位置。⌘⇧T で開き直す
    closed_tabs: RefCell<Vec<(usize, session::SavedTab)>>,
    /// 表示中のシート（ページからのダイアログなど）。閉じるまで保持する
    sheets: RefCell<Vec<Retained<NSWindow>>>,
    /// 下部ターミナルの枠（初めて開くときに作る）
    terminal_panel: OnceCell<Retained<NSView>>,
    /// 下部ターミナルの枠に出しているターミナル（panel_tab のもの。タブごとのターミナルは Tab が持つ）
    terminal_view: RefCell<Option<Retained<terminal::TerminalView>>>,
    terminal_visible: Cell<bool>,
    terminal_height: Cell<f64>,
    /// 下部ターミナルの上端の、タブのターミナルとスペースのターミナルを切り替える帯
    terminal_strip: OnceCell<Retained<objc2_app_kit::NSStackView>>,
    /// スペースのターミナル（スペースの ID ごと）
    space_terminals: RefCell<std::collections::HashMap<String, space_terminal::SpaceTerminals>>,
    /// ページ内検索のバー
    find_bar: OnceCell<find_bar::FindBar>,
    /// カーソルを乗せたリンクの URL（ページの左下）
    link_status: OnceCell<link_status::LinkStatus>,
    /// サイドバーでたたんでいるスペースの ID
    collapsed_spaces: RefCell<std::collections::HashSet<String>>,
    /// サイドバーのスペースの見出し（スペースの並びの順）
    space_headers: RefCell<Vec<spaces::SpaceHeader>>,
    /// サイドバーの一覧の末尾の「スペースを追加」
    add_space_row: OnceCell<spaces::AddSpaceRow>,
    /// ページの翻訳を始めた回数（途中でページが変わった翻訳の続きを捨てるのに使う）
    translation_generation: Cell<u64>,
    /// 何件目の一致を選んでいるか（1 から）と、一致の数
    find_index: Cell<usize>,
    find_count: Cell<usize>,
    /// 検索する文字が変わるたびに増やす番号（古い文字の検索の続きを捨てるため）
    find_generation: Cell<u64>,
    /// 禁止されているポートのエラーページを読み込み中の Web ビュー
    /// （エラーページの読み込みも同じ URL なので、これだけは通す）
    blocked_port_pages: RefCell<Vec<Retained<WKWebView>>>,
}

define_class!(
    /// ⌘ 付きのキーを、ページより先にメニューのショートカットに照合するウィンドウ。
    ///
    /// AppKit の既定ではキーウィンドウのビュー（WKWebView）が先に受け取るため、
    /// ページがキーを処理済みにすると ⌘T や ⌘W が効かなくなる（Safari ではページより
    /// ブラウザのショートカットが優先される）。
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindow"]
    pub(crate) struct BrowserWindow;

    impl BrowserWindow {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let handled_by_menu = event.modifierFlags().contains(NSEventModifierFlags::Command)
                && NSApplication::sharedApplication(self.mtm())
                    .mainMenu()
                    .is_some_and(|menu| menu.performKeyEquivalent(event));
            // SAFETY: 親クラス NSWindow の performKeyEquivalent: を同じ引数で呼ぶ（戻り値は BOOL）
            handled_by_menu || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        /// ユーザーがページをクリック・入力したら、そのタブを操作中の AI エージェントを止める
        /// （WebKit に届く前に知らせ、エージェント用の設定を外してから渡す）
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            self.notify_user_interaction(event);
            // SAFETY: 親クラス NSWindow の sendEvent: を同じ引数で呼ぶ
            unsafe {
                let _: () = msg_send![super(self), sendEvent: event];
            }
        }
    }
);

impl BrowserWindow {
    fn notify_user_interaction(&self, event: &NSEvent) {
        use objc2_app_kit::NSEventType;
        let target: Option<Retained<NSView>> = match event.r#type() {
            NSEventType::LeftMouseDown
            | NSEventType::RightMouseDown
            | NSEventType::OtherMouseDown => self
                .contentView()
                .and_then(|content| content.hitTest(event.locationInWindow())),
            NSEventType::KeyDown
                if !event
                    .modifierFlags()
                    .contains(NSEventModifierFlags::Command) =>
            {
                self.firstResponder()
                    .and_then(|responder| responder.downcast::<NSView>().ok())
            }
            _ => None,
        };
        let Some(mut view) = target else { return };
        // クリックした部品から親をたどって、ページ（WKWebView）を探す
        let web_view = loop {
            if let Ok(web_view) = view.clone().downcast::<WKWebView>() {
                break web_view;
            }
            // SAFETY: 親のビューを読むだけ
            match unsafe { view.superview() } {
                Some(parent) => view = parent,
                None => return,
            }
        };
        if let Some(controller) = controller_for_window(self)
            && let Some(tab) = controller.tab_of(&web_view)
        {
            crate::agent::user_interacted(tab.raw());
        }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindowController"]
    #[ivars = Ivars]
    pub(crate) struct WindowController;

    unsafe impl NSObjectProtocol for WindowController {}

    unsafe impl NSWindowDelegate for WindowController {
        /// 大きさを変え終えた（ドラッグを離した）。位置と大きさを保存する
        #[unsafe(method(windowDidEndLiveResize:))]
        fn window_did_end_live_resize(&self, _notification: &NSNotification) {
            self.remember_frame();
        }

        /// 大きさが変わった（ドラッグ中は終わってから保存する。拡大ボタンなどはここで保存する）
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            if self.ivars().window.get().is_some_and(|w| !w.inLiveResize()) {
                self.remember_frame();
            }
        }

        #[unsafe(method(windowDidMove:))]
        fn window_did_move(&self, _notification: &NSNotification) {
            self.remember_frame();
        }

        /// ウィンドウを閉じた。タブを片付けて、保存するタブから外す
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.window_closed();
        }

        /// 前面のウィンドウになった・外れた（ツールバーとサイドバーの背面の濃さを切り替える）
        #[unsafe(method(windowDidBecomeMain:))]
        fn window_did_become_main(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
        }

        #[unsafe(method(windowDidResignMain:))]
        fn window_did_resign_main(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
            Self::notify_extension_window(&self.retain(), extension_bridge::WindowEvent::Focused);
        }

        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.refresh_chrome_backdrop();
        }
    }

    unsafe impl NSToolbarDelegate for WindowController {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn toolbar_item(
            &self,
            _toolbar: &NSToolbar,
            identifier: &NSString,
            _will_be_inserted: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.make_toolbar_item(identifier)
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn toolbar_default_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_identifiers(!self.is_private())
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_identifiers(!self.is_private())
        }
    }

    unsafe impl NSMenuDelegate for WindowController {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            if menu::is_bookmarks_menu(menu) {
                self.rebuild_bookmarks_menu(menu);
            } else {
                self.refresh_zoom_label();
            }
        }
    }

    unsafe impl NSControlTextEditingDelegate for WindowController {
        /// アドレスバーに入力した。候補を出し直す
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, notification: &NSNotification) {
            if let Some(control) = notification
                .object()
                .and_then(|o| o.downcast::<NSControl>().ok())
                && self.is_address_bar(&control)
            {
                self.update_suggestions();
            }
        }

        /// アドレスバーからフォーカスが外れた。候補を閉じる
        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, notification: &NSNotification) {
            if let Some(control) = notification
                .object()
                .and_then(|o| o.downcast::<NSControl>().ok())
                && self.is_address_bar(&control)
            {
                self.hide_suggestions();
            }
        }

        /// ページ内検索の入力欄で、Enter（⇧ 付きなら前へ）と esc を受け取る。
        /// アドレスバーでは ↑↓ で候補を選び、esc で候補を閉じる
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_do_command(
            &self,
            control: &NSControl,
            text_view: &NSTextView,
            command: Sel,
        ) -> bool {
            if self.is_address_bar(control) {
                self.address_bar_command(text_view, command)
            } else if command == sel!(insertNewline:) {
                let shift = NSApplication::sharedApplication(self.mtm())
                    .currentEvent()
                    .is_some_and(|e| e.modifierFlags().contains(NSEventModifierFlags::Shift));
                self.find(
                    if shift { Direction::Backward } else { Direction::Forward },
                    FindMode::Next,
                );
                true
            } else if command == sel!(cancelOperation:) {
                self.close_find_bar();
                true
            } else {
                false
            }
        }
    }

    unsafe impl NSTextFieldDelegate for WindowController {}
    unsafe impl NSSearchFieldDelegate for WindowController {}

    unsafe impl NSToolbarItemValidation for WindowController {
        /// ボタンを置いていない項目（アドレスバー）は常に有効。
        /// ボタンの有効・無効は toolbar_button_state で決める（ButtonToolbarItem が問い合わせる）
        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, _item: &NSToolbarItem) -> bool {
            true
        }
    }

    unsafe impl WKNavigationDelegate for WindowController {
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.show_error_page(web_view, error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.show_error_page(web_view, error);
        }

        /// リンクの download 属性など、ページがダウンロードを求めたら保存する
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy_for_navigation_action(
            &self,
            web_view: &WKWebView,
            navigation_action: &WKNavigationAction,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // 証明書エラーのページの「それでも表示する」
            let is_proceed = navigation_action.request_url()
                .and_then(|url| url.scheme())
                .is_some_and(|scheme| scheme.to_string() == security::PROCEED_SCHEME);
            if is_proceed {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                security::proceed(web_view, navigation_action);
                return;
            }
            // ⇧ クリックしたリンクは、プレビューで開く
            if crate::webkit::is_peek_click(navigation_action)
                && let Some(url) = navigation_action.request_url()
            {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                self.show_peek(&url);
                return;
            }
            // ⌘ クリック・中クリックしたリンクは新しいタブで開く（⇧ も押していれば前面に出す）
            if let Some(activation) = link_new_tab_disposition(navigation_action) {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                let request = navigation_action.url_request();
                let space = self.space_of(web_view);
                let configuration = self.configuration_for(space.as_deref());
                let web_view = self.insert_tab_after_active(space, &configuration, activation);
                web_view.load_request(&request);
                return;
            }
            // WebKit は禁止されているポートへの読み込みを、失敗を知らせずに止めるので、
            // 開く前に見分けてエラーページを出す（サブフレームは WebKit に任せる）
            if let Some((url, port)) = blocked_port_of(navigation_action) {
                let mut pages = self.ivars().blocked_port_pages.borrow_mut();
                if let Some(index) = pages.iter().position(|w| is_same_object(&**w, web_view)) {
                    // noctis が出すエラーページの読み込み
                    pages.swap_remove(index);
                    drop(pages);
                    decision_handler.call((WKNavigationActionPolicy::Allow,));
                } else {
                    pages.push(web_view.retain());
                    drop(pages);
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    self.remember_error_page(Some(show_blocked_port_page(web_view, &url, port)));
                }
                return;
            }
            let policy = if navigation_action.should_perform_download() {
                WKNavigationActionPolicy::Download
            } else {
                WKNavigationActionPolicy::Allow
            };
            decision_handler.call((policy,));
        }

        /// 表示できない種類のファイルや、添付ファイルとして送られてきたものは保存する
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_policy_for_navigation_response(
            &self,
            _web_view: &WKWebView,
            navigation_response: &WKNavigationResponse,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            let download = navigation_response.is_for_main_frame()
                && (!navigation_response.can_show_mime_type()
                    || is_attachment(&navigation_response.url_response()));
            let policy = if download {
                WKNavigationResponsePolicy::Download
            } else {
                WKNavigationResponsePolicy::Allow
            };
            decision_handler.call((policy,));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn navigation_action_did_become_download(
            &self,
            _web_view: &WKWebView,
            _navigation_action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            downloads::manager(self.mtm()).start(download);
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn navigation_response_did_become_download(
            &self,
            _web_view: &WKWebView,
            _navigation_response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            downloads::manager(self.mtm()).start(download);
        }

        /// ベーシック認証などでログインを求められた
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn did_receive_authentication_challenge(
            &self,
            _web_view: &WKWebView,
            challenge: &objc2_foundation::NSURLAuthenticationChallenge,
            completion_handler: &block2::DynBlock<
                dyn Fn(
                    objc2_foundation::NSURLSessionAuthChallengeDisposition,
                    *mut objc2_foundation::NSURLCredential,
                ),
            >,
        ) {
            // 証明書エラーで利用者が表示を選んだサイトは、その証明書のまま接続を続ける
            if let Some(credential) = security::server_trust_credential(challenge) {
                completion_handler.call((
                    objc2_foundation::NSURLSessionAuthChallengeDisposition::UseCredential,
                    Retained::as_ptr(&credential).cast_mut(),
                ));
                return;
            }
            self.present_authentication(challenge, completion_handler.copy());
        }

        /// 新しいページに移った。前のページの翻訳の状態と、覚えた訳文を消す
        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            if let Some(tab) = self.tab_of(web_view) {
                self.set_translation(tab, translation::Translation::Original);
                crate::agent::translate::forget_page(tab.raw());
                self.set_has_password_field(tab, false);
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            self.fetch_favicon(web_view);
            self.check_password_field(web_view);
            self.reject_cookie_consent(web_view);
            // エラーページは履歴に残さない
            let is_error_page = navigation.is_some_and(|navigation| {
                let mut pages = self.ivars().error_pages.borrow_mut();
                let found = pages.iter().position(|n| std::ptr::eq(&raw const **n, navigation));
                found.map(|i| pages.swap_remove(i)).is_some()
            });
            // エラーページとプライベートウィンドウは履歴に残さない
            if !is_error_page
                && self.is_recording_history()
                && let Some(url) = web_view.url().and_then(|u| u.absoluteString()) {
                let title = web_view.page_title().map_or_default(|t| t.to_string());
                let space = self.space_of(web_view).unwrap_or_else(space::first_id);
                library::record_visit(&space, &url.to_string(), &title);
            }
            save_all_sessions();
        }

        /// Web コンテンツのプロセスが落ちた。タブを残したまま再読み込みする。
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, web_view: &WKWebView) {
            web_view.reload_page();
        }
    }

    unsafe impl WKUIDelegate for WindowController {
        /// target=_blank や window.open。渡された設定で WKWebView を作り、新しいタブとして前面に開く。
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            navigation_action: &WKNavigationAction,
            _window_features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            // target="_blank" のリンクなど。⌘ クリック・中クリックなら後ろに開く。
            // 開いたページと同じスペースのタブにする（設定も開いたページのもの）
            let activation =
                link_new_tab_disposition(navigation_action).unwrap_or(Activation::Foreground);
            let space = self.space_of(web_view);
            Some(self.insert_tab_after_active(space, configuration, activation))
        }

        /// window.close()
        #[unsafe(method(webViewDidClose:))]
        fn web_view_did_close(&self, web_view: &WKWebView) {
            if let Some(tab) = self.tab_of(web_view) {
                self.close_tab_by_id(tab);
            }
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn run_alert(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            _frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn()>,
        ) {
            self.present_alert(message, completion_handler.copy());
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn run_confirm(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            _frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            self.present_confirm(message, completion_handler.copy());
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn run_text_input(
            &self,
            _web_view: &WKWebView,
            prompt: &NSString,
            default_text: Option<&NSString>,
            _frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn(*mut NSString)>,
        ) {
            self.present_text_input(prompt, default_text, completion_handler.copy());
        }

        /// getUserMedia などでカメラ・マイクを使おうとした
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn request_media_capture_permission(
            &self,
            web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &objc2_web_kit::WKFrameInfo,
            capture_type: WKMediaCaptureType,
            decision_handler: &block2::DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            let (what, permissions): (&str, &[Permission]) = match capture_type {
                WKMediaCaptureType::Camera => ("カメラ", &[Permission::Camera]),
                WKMediaCaptureType::Microphone => ("マイク", &[Permission::Microphone]),
                _ => ("カメラとマイク", &[Permission::Camera, Permission::Microphone]),
            };
            let done = decision_handler.copy();
            self.ask_site_permission(web_view, origin, what, permissions, move |granted| {
                done.call((permission_decision(granted),));
            });
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn run_open_panel(
            &self,
            _web_view: &WKWebView,
            parameters: &objc2_web_kit::WKOpenPanelParameters,
            _frame: &objc2_web_kit::WKFrameInfo,
            completion_handler: &block2::DynBlock<dyn Fn(*mut objc2_foundation::NSArray<NSURL>)>,
        ) {
            self.present_open_panel(parameters, completion_handler.copy());
        }
    }

    impl WindowController {
        /// WKWebView のタイトル・URL の変化（KVO）
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            let Some(object) = object else { return };
            if self.ivars().window.get().is_some_and(|w| {
                is_same_object(&**w, object)
            }) {
                // ツールバーの高さが変わった（全画面など）
                self.layout_content();
                return;
            }
            let tab = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| is_same_object(&*t.web_view, object))
                .map(|t| (t.id, t.web_view.clone()));
            if let Some((tab, web_view)) = tab {
                let changed = match key_path.map(std::string::ToString::to_string).as_deref() {
                    Some("title") => WKWebExtensionTabChangedProperties::Title,
                    Some("URL") => WKWebExtensionTabChangedProperties::URL,
                    Some("loading") => WKWebExtensionTabChangedProperties::Loading,
                    _ => WKWebExtensionTabChangedProperties::None,
                };
                if changed == WKWebExtensionTabChangedProperties::URL {
                    self.page_url_changed_for_reader(&web_view);
                }
                if changed != WKWebExtensionTabChangedProperties::None {
                    self.notify_extension_tab_changed(&web_view, changed);
                }
                // 読み込み後にタイトルが変わった（SPA など）。履歴のタイトルを更新する
                if key_path.is_some_and(|k| k.to_string() == "title")
                    && self.is_recording_history()
                    && let Some(url) = web_view.url().and_then(|u| u.absoluteString())
                    && let Some(title) = web_view.page_title()
                {
                    let space = self.space_of(&web_view).unwrap_or_else(space::first_id);
                    library::update_title(&space, &url.to_string(), &title.to_string());
                }
                if let Some(toolbar) = self.ivars().toolbar.get() {
                    toolbar.validateVisibleItems();
                }
                self.refresh_tab_list();
                if self.ivars().active_tab.get() == Some(tab) {
                    self.refresh_active_tab_info(AddressText::KeepWhileEditing);
                }
            }
        }

        /// 位置情報（navigator.geolocation）を使おうとした。WebKit の非公開の UI デリゲートメソッド
        /// （WKUIDelegatePrivate）で、実装しないと常に拒否される
        #[unsafe(method(_webView:requestGeolocationPermissionForFrame:decisionHandler:))]
        fn request_geolocation_permission(
            &self,
            web_view: &WKWebView,
            frame: &objc2_web_kit::WKFrameInfo,
            decision_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let frame = prompts::forwarding_target(frame, sel!(securityOrigin));
            // SAFETY: forwarding_target で securityOrigin に応答する実体（WKFrameInfo）を得てから呼ぶ
            let origin = unsafe { frame.securityOrigin() };
            let done = decision_handler.copy();
            self.ask_site_permission(web_view, &origin, "位置情報", &[Permission::Geolocation], move |granted| {
                done.call((objc2::runtime::Bool::new(granted),));
            });
        }

        /// ページが通知（Notification API）を出す許可を求めた。プライベートウィンドウと、
        /// .app から起動していない（通知を出せない）ときは尋ねずに拒否する
        #[unsafe(method(_webView:requestNotificationPermissionForSecurityOrigin:decisionHandler:))]
        fn request_notification_permission(
            &self,
            web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            decision_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let done = decision_handler.copy();
            let space = self.space_of(web_view);
            let Some(space) = space.filter(|_| notifications::available()) else {
                // プライベートウィンドウと、通知を出せないときは尋ねずに拒否する
                done.call((objc2::runtime::Bool::NO,));
                return;
            };
            let key = site_permissions::origin_key(origin);
            site_permissions::touch(&space, &key);
            if let Some(allowed) = site_permissions::get(&space, Permission::Notifications, &key) {
                done.call((objc2::runtime::Bool::new(allowed),));
                return;
            }
            self.present_notification_permission(origin, move |allowed| {
                notifications::set_permission(&space, &key, allowed);
                done.call((objc2::runtime::Bool::new(allowed),));
            });
        }

        /// カーソルの下のリンクが変わった（非公開のデリゲート）。リンクの URL をページの左下に出す
        #[unsafe(method(_webView:mouseDidMoveOverElement:withFlags:userInfo:))]
        fn mouse_did_move_over_element(
            &self,
            web_view: &WKWebView,
            element: Option<&AnyObject>,
            _flags: NSEventModifierFlags,
            _user_info: Option<&AnyObject>,
        ) {
            // 裏のタブのリンクは出さない
            if !self
                .active_web_view()
                .is_some_and(|active| is_same_object(&*active, web_view))
            {
                return;
            }
            let link = element
                .filter(|element| responds_to(*element, sel!(absoluteLinkURL)))
                .and_then(|element| {
                    // SAFETY: 確かめた非公開の getter（_WKHitTestResult の absoluteLinkURL）。
                    // NSURL か nil を返す。型は downcast で確かめる
                    let value: Option<Retained<AnyObject>> =
                        unsafe { msg_send![element, absoluteLinkURL] };
                    value?.downcast::<NSURL>().ok()
                })
                .and_then(|url| url.absoluteString());
            self.ivars().hovered_link.replace(link.as_ref().map(ToString::to_string));
            let url = link
                .map(|url| {
                    // %E3%81%82 のような部分は読める文字に戻して出す
                    url.stringByRemovingPercentEncoding()
                        .unwrap_or(url)
                        .to_string()
                });
            self.show_link_status(url.as_deref());
        }

        /// 右クリックメニューの「画像をダウンロード」「リンク先のファイルをダウンロード」（非公開のデリゲート）
        #[unsafe(method(_webView:contextMenuDidCreateDownload:))]
        fn context_menu_did_create_download(&self, _web_view: &WKWebView, download: &WKDownload) {
            downloads::manager(self.mtm()).start(download);
        }

        /// 右クリックメニューを出す前に、新しいタブ・ウィンドウで開く項目を noctis の動きに合わせる
        #[unsafe(method(_webView:getContextMenuFromProposedMenu:forElement:userInfo:completionHandler:))]
        fn get_context_menu(
            &self,
            _web_view: &WKWebView,
            menu: &NSMenu,
            element: &AnyObject,
            _user_info: Option<&AnyObject>,
            completion_handler: &block2::DynBlock<dyn Fn(*mut NSMenu)>,
        ) {
            self.adjust_context_menu(menu, element);
            completion_handler.call((std::ptr::from_ref::<NSMenu>(menu).cast_mut(),));
        }

        /// アドレスバーの鍵が押された
        #[unsafe(method(showSecurityInfo:))]
        fn show_security_info(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                self.present_security_info(&web_view);
            }
        }

        /// 右クリックメニューの「リンクを新しいタブで開く」など（representedObject に URL）
        #[unsafe(method(openURLInNewTab:))]
        fn open_url_in_new_tab(&self, sender: &NSMenuItem) {
            let Some(url) = sender.representedObject().and_then(|o| o.downcast::<NSURL>().ok()) else {
                return;
            };
            let space = self.current_space();
            let configuration = self.configuration_for(space.as_deref());
            let web_view =
                self.insert_tab_after_active(space, &configuration, Activation::Background);
            web_view.load_url(&url);
        }

        /// 右クリックメニューの「リンクを新規ウインドウで開く」（プライベートウィンドウからはプライベートで開く）
        #[unsafe(method(openURLInNewWindow:))]
        fn open_url_in_new_window(&self, sender: &NSMenuItem) {
            let url = sender
                .representedObject()
                .and_then(|o| o.downcast::<NSURL>().ok())
                .and_then(|url| url.absoluteString())
                .and_then(|url| Url::parse(&url.to_string()).ok());
            if let Some(url) = url {
                open_browser_window(self.mtm(), None, Some(url), self.ivars().kind);
            }
        }

        #[unsafe(method(addressEntered:))]
        fn address_entered(&self, sender: &NSTextField) {
            self.hide_suggestions();
            let input = sender.stringValue().to_string();
            if let Some(pane) = settings_window::parse_settings_url(&input) {
                self.open_settings(Some(pane));
                return;
            }
            // 設定を開いていれば閉じて、表示中のタブで開く
            self.close_settings();
            let Some(url) = noctis_core::resolve_location(&input, search_engine()) else {
                return;
            };
            if self.active_web_view().is_none() {
                self.open_blank_tab();
            }
            if let Some(web_view) = self.active_web_view() {
                sender.setStringValue(&NSString::from_str(url.as_str()));
                load(&web_view, &url);
                if let Some(window) = self.ivars().window.get() {
                    // この Enter キーの処理が終わってからページにフォーカスを移す。すぐに移すと、
                    // 同じ Enter がページの自動でフォーカスされた入力欄に届いてフォームを送信してしまう
                    // SAFETY: NSObject の `- performSelector:withObject:afterDelay:`（戻り値なし、遅延は NSTimeInterval = f64）。web_view は呼ぶまで run loop が保持する
                    unsafe {
                        let _: () = msg_send![
                            &**window,
                            performSelector: sel!(makeFirstResponder:),
                            withObject: &*web_view,
                            afterDelay: 0.0f64
                        ];
                    }
                }
            }
        }

        #[unsafe(method(newWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, WindowKind::Normal);
        }

        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, WindowKind::Private);
        }

        #[unsafe(method(newTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            // 履歴などのウィンドウが手前にあるときも、このウィンドウを前面に出して入力できるようにする
            if let Some(window) = self.ivars().window.get() {
                window.makeKeyAndOrderFront(None);
            }
            self.open_blank_tab();
            self.select_address_bar();
        }

        /// 表示中のページを、用紙の大きさで区切った PDF に書き出す（印刷の代わり）
        #[unsafe(method(exportPDF:))]
        fn export_pdf(&self, _sender: Option<&AnyObject>) {
            let (Some(window), Some(web_view)) =
                (self.ivars().window.get().cloned(), self.active_web_view())
            else {
                return;
            };
            let mtm = self.mtm();
            let panel = NSSavePanel::savePanel(mtm);
            #[expect(deprecated, reason = "置き換えの setAllowedContentTypes は UTType が必要になるため")]
            panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
                "pdf",
            )])));
            panel.setCanCreateDirectories(true);
            let title = web_view.page_title()
                .map(|t| t.to_string())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "ページ".to_owned());
            panel.setNameFieldStringValue(&NSString::from_str(&format!(
                "{}.pdf",
                noctis_core::page::file_stem(&title)
            )));
            let panel_for_handler = panel.clone();
            let window_for_handler = window.clone();
            let handler = RcBlock::new(move |response: NSModalResponse| {
                if response != NSModalResponseOK {
                    return;
                }
                if let Some(url) = panel_for_handler.URL() {
                    write_pdf(&web_view, &window_for_handler, &url);
                }
            });
            panel.beginSheetModalForWindow_completionHandler(&window, &handler);
        }

        #[unsafe(method(showHistory:))]
        fn show_history(&self, _sender: Option<&AnyObject>) {
            library::show_history(self.mtm(), &self.library_space());
        }

        /// 「noctis」>「サイトの許可…」。表示中のタブのスペースを出す
        #[unsafe(method(showSitePermissions:))]
        fn show_site_permissions(&self, _sender: Option<&AnyObject>) {
            self.open_settings(Some(settings_window::Pane::SitePermissions));
        }

        #[unsafe(method(showBookmarks:))]
        fn show_bookmarks(&self, _sender: Option<&AnyObject>) {
            library::show_bookmarks(self.mtm(), &self.library_space());
        }

        /// 表示中のページをブックマークに追加する（すでにあれば外す）
        #[unsafe(method(toggleBookmark:))]
        fn toggle_bookmark(&self, _sender: Option<&AnyObject>) {
            if let Some((url, title)) = self.current_page() {
                library::toggle_bookmark(&self.library_space(), &url, &title);
            }
        }

        /// 「ブックマーク」メニューの項目を選んだ（representedObject が URL）。表示中のタブで開く
        #[unsafe(method(openBookmark:))]
        fn open_bookmark(&self, sender: Option<&NSMenuItem>) {
            let Some(url) = sender
                .and_then(objc2_app_kit::NSMenuItem::representedObject)
                .and_then(|o| o.downcast::<NSString>().ok())
                .and_then(|u| Url::parse(&u.to_string()).ok())
            else {
                return;
            };
            match self.active_web_view() {
                Some(web_view) => {
                    load(&web_view, &url);
                    if let Some(window) = self.ivars().window.get() {
                        window.makeFirstResponder(Some(&web_view));
                    }
                }
                None => self.open_in_new_tab(url.as_str()),
            }
        }

        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(tab) = self.ivars().active_tab.get() {
                self.close_tab_by_id(tab);
            }
        }

        /// 最後に閉じたタブを、閉じたときの位置に開き直す（戻る / 進むの履歴も戻す）
        #[unsafe(method(reopenClosedTab:))]
        fn reopen_closed_tab(&self, _sender: Option<&AnyObject>) {
            let Some((index, saved)) = self.ivars().closed_tabs.borrow_mut().pop() else {
                return;
            };
            let space = self.space_for_new_tab(saved.space.as_deref());
            let configuration = self.configuration_for(space.as_deref());
            let (id, _) =
                self.insert_tab(space, &configuration, None, Some(saved), Activation::Background);
            {
                let mut tabs = self.ivars().tabs.borrow_mut();
                if let Some(from) = tabs.iter().position(|t| t.id == id) {
                    let tab = tabs.remove(from);
                    let index = index.min(tabs.len());
                    tabs.insert(index, tab);
                }
            }
            self.sort_tabs_by_space();
            self.activate_tab(id);
            if let Some(window) = self.ivars().window.get()
                && let Some(web_view) = self.active_web_view()
            {
                window.makeFirstResponder(Some(&web_view));
            }
        }

        /// タブの行のスピーカーが押された。そのタブの音を消す / 出す
        #[unsafe(method(toggleTabMute:))]
        fn toggle_tab_mute(&self, sender: &NSButton) {
            let Some(id) = TabId::from_tag(sender.tag()) else {
                return;
            };
            let web_view = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.web_view.clone());
            if let Some(web_view) = web_view {
                set_muted(&web_view, !is_muted(&web_view));
                self.refresh_tab_list();
            }
        }

        /// 「編集」>「パスワードアプリを開く」、アドレスバーの鍵のボタン
        #[unsafe(method(openPasswordsApp:))]
        fn open_passwords_app_action(&self, _sender: Option<&AnyObject>) {
            passwords::open_passwords_app();
        }

        /// ツールバーのパズルのボタン
        #[unsafe(method(showExtensionsMenu:))]
        fn show_extensions_menu_action(&self, sender: &NSView) {
            self.show_extensions_menu(sender);
        }

        /// 拡張のボタンか、拡張の一覧のメニューの項目（tag が一覧の位置）
        #[unsafe(method(performExtensionAction:))]
        fn perform_extension_action_action(&self, sender: Option<&AnyObject>) {
            if let Some(tag) = extension_toolbar::sender_tag(sender) {
                self.perform_extension_action(tag);
            }
        }

        /// 拡張の一覧のメニューの「ツールバーに表示」
        #[unsafe(method(toggleExtensionPinned:))]
        fn toggle_extension_pinned_action(&self, sender: Option<&AnyObject>) {
            if let Some(tag) = extension_toolbar::sender_tag(sender) {
                self.toggle_extension_pinned(tag);
            }
        }

        /// 「拡張機能の設定…」（設定ウィンドウの拡張機能を開く）
        #[unsafe(method(showExtensionSettings:))]
        fn show_extension_settings_action(&self, _sender: Option<&AnyObject>) {
            self.show_extension_settings();
        }

        /// 設定の「Chrome ウェブストアから追加…」
        #[unsafe(method(addExtensionFromStore:))]
        fn add_extension_from_store_action(&self, _sender: Option<&AnyObject>) {
            self.add_extension_from_store();
        }

        /// 設定の「ファイルから追加…」
        #[unsafe(method(addExtensionFromFile:))]
        fn add_extension_from_file_action(&self, _sender: Option<&AnyObject>) {
            self.add_extension_from_file();
        }

        /// 設定の「Safari 拡張を追加」のメニューの項目（tag が一覧の位置）
        #[unsafe(method(addSafariExtension:))]
        fn add_safari_extension_action(&self, sender: &NSMenuItem) {
            self.add_safari_extension(sender.tag());
        }

        /// 設定の拡張ごとのスイッチ（どのスイッチかは identifier に入れてある）
        #[unsafe(method(extensionSwitchChanged:))]
        fn extension_switch_changed_action(&self, sender: &objc2_app_kit::NSSwitch) {
            Self::extension_switch_changed(sender);
        }

        /// 設定の拡張ごとのボタン（どのボタンかは identifier に入れてある）
        #[unsafe(method(extensionButtonPressed:))]
        fn extension_button_pressed_action(&self, sender: &NSButton) {
            self.extension_button_pressed(sender);
        }

        /// サイドバーの行の閉じるボタンが押された（tag がタブの ID）
        #[unsafe(method(closeTabRow:))]
        fn close_tab_row(&self, sender: &NSButton) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.close_tab_by_id(id);
            }
        }

        /// 右クリックの「選択した部分をその場で解説」
        #[unsafe(method(explainSelectionInline:))]
        fn explain_selection_inline_action(&self, _sender: Option<&AnyObject>) {
            self.explain_selection_inline();
        }

        /// その場の解説の「チャットで続ける」
        #[unsafe(method(continueInlineExplanation:))]
        fn continue_inline_explanation_action(&self, _sender: Option<&AnyObject>) {
            self.continue_inline_explanation();
        }

        /// プレビューの「タブで開く」
        #[unsafe(method(openPeekInTab:))]
        fn open_peek_in_tab_action(&self, _sender: Option<&AnyObject>) {
            self.open_peek_in_tab();
        }

        /// プレビューを閉じる（Esc）
        #[unsafe(method(closePeek:))]
        fn close_peek_action(&self, _sender: Option<&AnyObject>) {
            self.close_peek();
        }

        /// 右クリックの「リンクをプレビュー」
        #[unsafe(method(peekHoveredLink:))]
        fn peek_hovered_link_action(&self, _sender: Option<&AnyObject>) {
            self.peek_hovered_link();
        }

        /// タブの右クリックの「タブを閉じる」
        #[unsafe(method(closeTabMenuItem:))]
        fn close_tab_menu_item(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.close_tab_by_id(id);
            }
        }

        /// タブの右クリックの「表示中のタブと並べて表示」
        #[unsafe(method(splitWithTab:))]
        fn split_with_tab(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.split_with(id);
            }
        }

        /// 「並べて表示をやめる」
        #[unsafe(method(unsplitTabs:))]
        fn unsplit_tabs(&self, _sender: Option<&AnyObject>) {
            self.unsplit();
        }

        /// 「表示」>「タブを並べて表示」
        #[unsafe(method(toggleSplitView:))]
        fn toggle_split_view_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_split_view();
        }

        /// 「表示」>「コマンドパレット」
        #[unsafe(method(showCommandPalette:))]
        fn show_command_palette(&self, _sender: Option<&AnyObject>) {
            self.show_palette();
        }

        /// 「開発」>「レスポンシブデザインモード」
        #[unsafe(method(toggleResponsiveDesignMode:))]
        fn toggle_responsive_design_mode_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_responsive_design_mode();
        }

        #[unsafe(method(responsiveDeviceSelected:))]
        fn responsive_device_selected_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.responsive_device_selected(sender);
        }

        #[unsafe(method(responsiveSizeEntered:))]
        fn responsive_size_entered_action(&self, _sender: Option<&AnyObject>) {
            self.responsive_size_entered();
        }

        #[unsafe(method(responsiveRotate:))]
        fn responsive_rotate_action(&self, _sender: Option<&AnyObject>) {
            self.responsive_rotate();
        }

        #[unsafe(method(responsiveScaleSelected:))]
        fn responsive_scale_selected_action(&self, sender: &objc2_app_kit::NSPopUpButton) {
            self.responsive_scale_selected(sender);
        }

        #[unsafe(method(responsiveToggleMobile:))]
        fn responsive_toggle_mobile_action(&self, _sender: Option<&AnyObject>) {
            self.responsive_toggle_mobile();
        }

        /// 設定の「検索エンジン」
        /// 設定の「翻訳」
        #[unsafe(method(translationEngineChanged:))]
        fn translation_engine_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(engine) = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|index| settings::TranslationEngine::ALL.get(index))
            {
                settings::save_translation_engine(*engine);
            }
        }

        #[unsafe(method(searchEngineChanged:))]
        fn search_engine_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            if let Some(engine) = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|index| noctis_core::SearchEngine::ALL.get(index))
            {
                settings::save_search_engine(*engine);
                // 新しいタブのページの入力欄の案内を変える
                shortcuts_changed();
            }
        }

        /// 設定の「テーマ」
        #[unsafe(method(themeChanged:))]
        fn theme_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            let Some(theme) = Theme::from_tag(sender.selectedTag()) else {
                return;
            };
            theme.save();
            theme.apply(self.mtm());
            // 浮かべた Glass の下地など、テーマで作り分けているものを合わせる
            for controller in all_controllers() {
                controller.refresh_chrome_backdrop();
            }
        }

        /// 設定ウィンドウのサイドバーで分類を選んだ
        #[unsafe(method(settingsPaneSelected:))]
        fn settings_pane_selected(&self, sender: &NSButton) {
            self.select_settings_pane(sender.tag());
        }

        #[unsafe(method(showSettings:))]
        fn show_settings(&self, _sender: Option<&AnyObject>) {
            self.open_settings(None);
        }

        /// 設定の「エージェント」の「追加…」
        #[unsafe(method(addAgentPrompt:))]
        fn add_agent_prompt_action(&self, _sender: Option<&AnyObject>) {
            self.add_agent_prompt();
        }

        /// 設定の「エージェント」の依頼の「編集…」
        #[unsafe(method(editAgentPrompt:))]
        fn edit_agent_prompt_action(&self, sender: &NSButton) {
            self.edit_agent_prompt(sender.tag());
        }

        /// 設定の「エージェント」の依頼の「削除」
        #[unsafe(method(deleteAgentPrompt:))]
        fn delete_agent_prompt_action(&self, sender: &NSButton) {
            agent_prompt_settings::delete_prompt(sender.tag());
        }

        /// 設定の「エージェント」の依頼を上へ
        #[unsafe(method(agentPromptMoveUp:))]
        fn agent_prompt_move_up(&self, sender: &NSButton) {
            agent_prompt_settings::move_prompt(sender.tag(), true);
        }

        /// 設定の「エージェント」の依頼を下へ
        #[unsafe(method(agentPromptMoveDown:))]
        fn agent_prompt_move_down(&self, sender: &NSButton) {
            agent_prompt_settings::move_prompt(sender.tag(), false);
        }

        /// 設定の「外部のエージェント」の「登録」
        #[unsafe(method(registerAgentClient:))]
        fn register_agent_client_action(&self, sender: &NSButton) {
            self.change_agent_client(sender.tag(), true);
        }

        /// 設定の「外部のエージェント」の「登録を解除」
        #[unsafe(method(unregisterAgentClient:))]
        fn unregister_agent_client_action(&self, sender: &NSButton) {
            self.change_agent_client(sender.tag(), false);
        }

        /// 設定の「外部のエージェント」の承認の「取り消す」
        #[unsafe(method(revokeAgentClient:))]
        fn revoke_agent_client_action(&self, sender: &NSButton) {
            self.revoke_agent_client(sender.tag());
        }

        /// サイドバーのウィジェットの行を押した
        #[unsafe(method(sidebarWidgetRowClicked:))]
        fn sidebar_widget_row_clicked_action(&self, sender: &NSButton) {
            self.sidebar_widget_row_clicked(sender.tag());
        }

        /// メディアのウィジェットの再生・一時停止
        #[unsafe(method(sidebarMediaPlayPause:))]
        fn sidebar_media_play_pause_action(&self, sender: &NSButton) {
            self.sidebar_media_play_pause(sender.tag());
        }

        /// メディアのウィジェットの消音
        #[unsafe(method(sidebarMediaMute:))]
        fn sidebar_media_mute_action(&self, sender: &NSButton) {
            self.sidebar_media_mute(sender.tag());
        }

        /// ウィジェットの右クリックのメニューで、出す・出さないを切り替えた
        #[unsafe(method(sidebarWidgetMenuToggled:))]
        fn sidebar_widget_menu_toggled(&self, sender: &NSMenuItem) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::toggle_widget(kind);
            }
        }

        /// ウィジェットの右クリックの「ウィジェットを設定…」
        #[unsafe(method(showWidgetSettings:))]
        fn show_widget_settings(&self, _sender: Option<&AnyObject>) {
            self.open_settings(Some(settings_window::Pane::Appearance));
        }

        /// 設定の、ウィジェットを出すかのスイッチ
        #[unsafe(method(sidebarWidgetSwitched:))]
        fn sidebar_widget_switched(&self, sender: &objc2_app_kit::NSSwitch) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::set_widget_enabled(
                    kind,
                    sender.state() == objc2_app_kit::NSControlStateValueOn,
                );
            }
        }

        /// 設定の、ウィジェットを上へ
        #[unsafe(method(sidebarWidgetMoveUp:))]
        fn sidebar_widget_move_up(&self, sender: &NSButton) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::move_widget(kind, true);
            }
        }

        /// 設定の、ウィジェットを下へ
        #[unsafe(method(sidebarWidgetMoveDown:))]
        fn sidebar_widget_move_down(&self, sender: &NSButton) {
            if let Some(kind) = sidebar_widgets::WidgetKind::from_tag(sender.tag()) {
                sidebar_widgets::move_widget(kind, false);
            }
        }

        /// 設定の、時計の行の書式
        #[unsafe(method(clockFormatChanged:))]
        fn clock_format_changed(&self, sender: &NSTextField) {
            sidebar_widgets::set_clock_format(sender.tag(), &sender.stringValue().to_string());
        }

        /// 設定の、時計の行の文字の大きさ
        #[unsafe(method(clockSizeChanged:))]
        fn clock_size_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_size(sender.tag(), sender.selectedTag());
        }

        /// 設定の、時計の行の文字の太さ
        #[unsafe(method(clockWeightChanged:))]
        fn clock_weight_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_weight(sender.tag(), sender.selectedTag());
        }

        /// 設定の、時計の字体
        #[unsafe(method(clockDesignChanged:))]
        fn clock_design_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_design(sender.selectedTag());
        }

        /// 設定の、時計のそろえ方
        #[unsafe(method(clockAlignmentChanged:))]
        fn clock_alignment_changed(&self, sender: &objc2_app_kit::NSPopUpButton) {
            sidebar_widgets::set_clock_alignment(sender.selectedTag());
        }

        /// 設定の分類の列の ×
        #[unsafe(method(closeSettings:))]
        fn close_settings_action(&self, _sender: Option<&AnyObject>) {
            self.close_settings();
        }

        /// 設定の「キャッシュを消去…」
        #[unsafe(method(clearCache:))]
        fn clear_cache(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.settings_window() {
                self.confirm_clear_site_data(&window, site_data::Kind::Cache);
            }
        }

        /// 設定の「Cookie とサイトのデータを消去…」
        #[unsafe(method(clearSiteData:))]
        fn clear_site_data(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.settings_window() {
                self.confirm_clear_site_data(&window, site_data::Kind::All);
            }
        }

        /// 右端の「…」ボタンを押した。ボタンの下にメニューを出す
        #[unsafe(method(showMoreMenu:))]
        fn show_more_menu(&self, sender: Option<&AnyObject>) {
            let Some(button) = sender.and_then(|s| s.downcast_ref::<NSView>()) else {
                return;
            };
            if let Some(menu) = button.menu() {
                // ボタンは上端が原点なので、高さ分下げるとボタンのすぐ下になる
                let below = NSPoint::new(0.0, button.bounds().size.height + MORE_MENU_GAP);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(button));
            }
        }

        #[unsafe(method(toggleTabSidebar:))]
        fn toggle_tab_sidebar(&self, _sender: Option<&AnyObject>) {
            let hidden = !self.ivars().sidebar_hidden.get();
            self.ivars().sidebar_hidden.set(hidden);
            NSUserDefaults::standardUserDefaults()
                .setBool_forKey(hidden, &NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN));
            save_all_sessions();
            self.animate_sidebar();
        }

        /// 「表示」>「コンパクトなサイドバー」。ファビコンだけの表示と文字の表示を切り替える
        /// （サイドバーを隠していれば出す）。右端をドラッグして細くしたときと同じ状態になる
        #[unsafe(method(toggleCompactSidebar:))]
        fn toggle_compact_sidebar(&self, _sender: Option<&AnyObject>) {
            let ivars = self.ivars();
            ivars.sidebar_compact.set(!ivars.sidebar_compact.get());
            if ivars.sidebar_hidden.get() {
                ivars.sidebar_hidden.set(false);
                NSUserDefaults::standardUserDefaults()
                    .setBool_forKey(false, &NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN));
                save_all_sessions();
            }
            self.save_sidebar_width();
            self.animate_sidebar();
        }

        /// 「表示」>「エージェント」。右側のカラムを開閉する
        #[unsafe(method(toggleChat:))]
        fn toggle_chat_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_chat();
        }

        /// 「表示」>「このページを AI で要約」
        #[unsafe(method(summarizePage:))]
        fn summarize_page(&self, _sender: Option<&AnyObject>) {
            self.ask_ai_about_page(Some(crate::chat::SUMMARIZE_PROMPT));
        }

        /// 「表示」>「このページについて AI に質問」（タブを添付して入力欄へ）
        #[unsafe(method(askAboutPage:))]
        fn ask_about_page(&self, _sender: Option<&AnyObject>) {
            self.ask_ai_about_page(None);
        }

        /// 右クリック >「選択した部分を AI に説明してもらう」
        #[unsafe(method(explainSelection:))]
        fn explain_selection_action(&self, _sender: Option<&AnyObject>) {
            self.explain_selection();
        }

        /// ⌘1〜⌘9（tag が 1〜9。9 は最後のタブ）
        #[unsafe(method(selectTabByNumber:))]
        fn select_tab_by_number(&self, sender: &NSMenuItem) {
            if let Ok(number) = usize::try_from(sender.tag()) {
                self.activate_tab_number(number);
            }
        }

        #[unsafe(method(selectNextTab:))]
        fn select_next_tab(&self, _sender: Option<&AnyObject>) {
            self.activate_neighbor_tab(Neighbor::Next);
        }

        #[unsafe(method(selectPreviousTab:))]
        fn select_previous_tab(&self, _sender: Option<&AnyObject>) {
            self.activate_neighbor_tab(Neighbor::Previous);
        }

        #[unsafe(method(focusAddressBar:))]
        fn focus_address_bar(&self, _sender: Option<&AnyObject>) {
            self.select_address_bar();
        }

        #[unsafe(method(splitPaneNavigation:))]
        fn split_pane_navigation_action(&self, sender: &NSButton) {
            self.split_pane_navigation(sender.tag());
        }

        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.go_back();
            }
        }

        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.go_forward();
            }
        }

        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.reload_page();
            }
        }

        /// ツールバーの再読み込みボタン（読み込み中は中止）
        #[unsafe(method(reloadOrStop:))]
        fn reload_or_stop(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                if web_view.is_loading() {
                    web_view.stop_loading();
                } else {
                    web_view.reload_page();
                }
            }
        }

        /// 「スペース」>「新規スペース…」
        #[unsafe(method(newSpace:))]
        fn new_space(&self, _sender: Option<&AnyObject>) {
            self.present_new_space();
        }

        /// スペースの見出しの「＋」と右クリックメニューの「新しいタブ」（tag はスペースの位置）
        #[unsafe(method(newTabInSpace:))]
        fn new_tab_in_space_action(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.new_tab_in_space(&space);
            }
        }

        /// スペースを編集する（メニューバーからは表示中のタブのスペース）
        #[unsafe(method(editSpace:))]
        fn edit_space(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.present_edit_space(&space);
            }
        }

        /// スペースを削除する（メニューバーからは表示中のタブのスペース）
        #[unsafe(method(deleteSpace:))]
        fn delete_space(&self, sender: Option<&AnyObject>) {
            if let Some(space) = self.space_for_tag(sender_tag(sender)) {
                self.confirm_delete_space(space);
            }
        }

        /// 「表示」>「このサイトで広告をブロックしない」
        #[unsafe(method(toggleSiteContentBlocking:))]
        fn toggle_site_content_blocking(&self, _sender: Option<&AnyObject>) {
            if let Some(host) = self.active_host() {
                crate::content_blocker::toggle_exception(self.current_space().as_deref(), &host);
                self.refresh_blocker_button();
                if let Some(web_view) = self.active_web_view() {
                    web_view.reload_page();
                }
            }
        }

        /// 設定の「Cookie の同意を拒否」
        #[unsafe(method(rejectCookieConsentChanged:))]
        fn reject_cookie_consent_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            cookie_consent::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// 設定の「同じサイトのタブをまとめる」
        #[unsafe(method(tabStacksChanged:))]
        fn tab_stacks_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            site_stacks::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// 設定の「まとめないサイト」の「すべて解除」
        #[unsafe(method(clearNeverStack:))]
        fn clear_never_stack(&self, _sender: Option<&AnyObject>) {
            site_stacks::clear_never_stacked();
        }

        /// まとめの見出しの右クリックの「まとめて閉じる」
        #[unsafe(method(closeTabStack:))]
        fn close_tab_stack_action(&self, sender: &NSMenuItem) {
            self.close_tab_stack(sender);
        }

        /// まとめの見出しの右クリックの「新しいフォルダに移す」
        #[unsafe(method(moveTabStackToFolder:))]
        fn move_tab_stack_to_folder_action(&self, sender: &NSMenuItem) {
            self.move_tab_stack_to_folder(sender);
        }

        /// まとめの見出しの右クリックの「このサイトはまとめない」
        #[unsafe(method(neverStackSite:))]
        fn never_stack_site_action(&self, sender: &NSMenuItem) {
            site_stacks::never_stack_site(sender);
        }

        /// 設定の「使っていないタブをスリープ」
        #[unsafe(method(tabSleepChanged:))]
        fn tab_sleep_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            tab_sleep::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        #[unsafe(method(newTabTerminalChanged:))]
        fn new_tab_terminal_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_new_tab_opens_terminal(
                sender.state() == objc2_app_kit::NSControlStateValueOn,
            );
        }

        #[unsafe(method(newTabAgentChanged:))]
        fn new_tab_agent_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            settings::set_new_tab_opens_agent(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// タブの右クリックの「ピン留め」/「ピン留めを外す」
        #[unsafe(method(togglePinTab:))]
        fn toggle_pin_tab(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::Pin);
        }

        /// ピン留めしたタブの行のピン（押すと外す）
        #[unsafe(method(unpinTabRow:))]
        fn unpin_tab_row(&self, sender: &NSButton) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.toggle_pin(id);
            }
        }

        /// タブの右クリックの「フォルダに入れる」> フォルダ
        #[unsafe(method(moveTabToFolder:))]
        fn move_tab_to_folder(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::MoveTo);
        }

        /// タブの右クリックの「フォルダに入れる」>「新しいフォルダ…」
        #[unsafe(method(newTabFolder:))]
        fn new_tab_folder(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::New);
        }

        /// タブの右クリックの「フォルダから出す」
        #[unsafe(method(removeTabFromFolder:))]
        fn remove_tab_from_folder(&self, sender: &NSMenuItem) {
            self.handle_folder_menu(sender, tab_groups::FolderMenu::RemoveFrom);
        }

        /// フォルダの見出しの右クリックの「名前を変更…」
        #[unsafe(method(renameTabFolder:))]
        fn rename_tab_folder_action(&self, sender: &NSMenuItem) {
            self.rename_tab_folder(sender);
        }

        /// フォルダの見出しの右クリックの「フォルダを削除」
        #[unsafe(method(deleteTabFolder:))]
        fn delete_tab_folder_action(&self, sender: &NSMenuItem) {
            tab_groups::delete_tab_folder(sender);
        }

        /// タブの右クリックの「タブをスリープ」
        #[unsafe(method(sleepTab:))]
        fn sleep_tab_action(&self, sender: &NSMenuItem) {
            if let Some(id) = TabId::from_tag(sender.tag()) {
                self.sleep_tab(id);
            }
        }

        /// 設定の「広告とトラッカーをブロック」
        #[unsafe(method(contentBlockingChanged:))]
        fn content_blocking_changed(&self, sender: &objc2_app_kit::NSSwitch) {
            crate::content_blocker::set_enabled(sender.state() == objc2_app_kit::NSControlStateValueOn);
        }

        /// 「表示」>「原文と訳文を並べて翻訳」
        #[unsafe(method(translatePageBilingual:))]
        fn translate_page_bilingual(&self, _sender: Option<&AnyObject>) {
            self.toggle_bilingual_translation();
        }

        /// 「表示」>「レシピを実行」・サイドバーの見出しの右クリックのレシピ
        #[unsafe(method(runRecipe:))]
        fn run_recipe_action(&self, sender: Option<&NSMenuItem>) {
            if let Some(id) = sender.and_then(recipes::recipe_id_of) {
                self.run_recipe(&id);
            }
        }

        /// 「ファイル」>「ほかのブラウザから取り込む…」
        #[unsafe(method(importFromBrowser:))]
        fn import_from_browser_action(&self, _sender: Option<&AnyObject>) {
            self.import_from_browser();
        }

        /// 「レシピを管理…」
        #[unsafe(method(showRecipeSettings:))]
        fn show_recipe_settings(&self, _sender: Option<&AnyObject>) {
            self.open_agent_settings();
        }

        /// 設定の「エージェント」のレシピの「追加…」
        #[unsafe(method(addRecipe:))]
        fn add_recipe_action(&self, _sender: Option<&AnyObject>) {
            self.add_recipe();
        }

        /// 設定の「エージェント」のレシピの「実行」
        #[unsafe(method(runRecipeAt:))]
        fn run_recipe_at(&self, sender: &NSButton) {
            if let Some(id) = Self::recipe_id_at(sender.tag()) {
                self.run_recipe(&id);
            }
        }

        /// 設定の「エージェント」のレシピの「編集…」
        #[unsafe(method(editRecipe:))]
        fn edit_recipe_action(&self, sender: &NSButton) {
            self.edit_recipe(sender.tag());
        }

        /// 設定の「エージェント」のレシピの「削除」
        #[unsafe(method(deleteRecipe:))]
        fn delete_recipe_action(&self, sender: &NSButton) {
            recipe_settings::delete_recipe(sender.tag());
        }

        /// 「表示」>「リーダーモード」とアドレスバーのボタン
        #[unsafe(method(toggleReader:))]
        fn toggle_reader_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_reader();
        }

        /// 「ファイル」>「Markdown で作業フォルダに保存」
        #[unsafe(method(saveMarkdownClip:))]
        fn save_markdown_clip_action(&self, _sender: Option<&AnyObject>) {
            self.save_markdown_clip();
        }

        /// 「表示」>「ページを翻訳」（訳してあれば原文に戻す）
        #[unsafe(method(translatePage:))]
        fn translate_page_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_translation();
        }

        /// メニューの項目を使えるか。「ページを翻訳」は、訳してあれば「原文を表示」にする。
        /// 「コンパクトなサイドバー」には、いまの状態のチェックを付ける
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            // define_class! の中では、bool を返す途中の return が使えないので式で書く
            let action = item.action();
            // プライベートウィンドウにはスペースがない
            let is_space = [sel!(newSpace:), sel!(editSpace:), sel!(deleteSpace:), sel!(toggleChat:), sel!(newSpaceTerminal:)]
                .iter()
                .any(|a| action == Some(*a));
            // AI に頼む項目は、通常のウィンドウで表示中のタブがあるときだけ
            let is_ai_page = [sel!(summarizePage:), sel!(askAboutPage:), sel!(explainSelection:), sel!(explainSelectionInline:)]
                .iter()
                .any(|a| action == Some(*a));
            let is_translate = action == Some(sel!(translatePage:));
            let is_reader = action == Some(sel!(toggleReader:));
            if is_reader {
                item.setState(if self.reader_active() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            let is_clip = action == Some(sel!(saveMarkdownClip:));
            // ページがなくても使えるが、プライベートウィンドウでは使わないもの
            let is_space_only = action == Some(sel!(runRecipe:)) || action == Some(sel!(importFromBrowser:));
            // 並べる翻訳は、訳していないときだけ（原文に戻すのは「原文を表示」で行う）
            let is_bilingual = action == Some(sel!(translatePageBilingual:));
            let is_site_blocking = action == Some(sel!(toggleSiteContentBlocking:));
            if is_site_blocking {
                let off = self.active_host().is_some_and(|h| {
                    crate::content_blocker::is_exception(self.current_space().as_deref(), &h)
                });
                item.setState(if off {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if action == Some(sel!(toggleResponsiveDesignMode:)) {
                item.setState(if self.responsive_active() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            let is_split = action == Some(sel!(toggleSplitView:));
            if is_split {
                item.setState(if self.split_partner().is_some() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if action == Some(sel!(toggleChat:)) {
                item.setState(if self.chat_visible() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if action == Some(sel!(toggleCompactSidebar:)) {
                item.setState(if self.ivars().sidebar_compact.get() {
                    objc2_app_kit::NSControlStateValueOn
                } else {
                    objc2_app_kit::NSControlStateValueOff
                });
            }
            if is_translate {
                let title = match self.active_translation() {
                    translation::Translation::Original => "ページを翻訳",
                    _ => "原文を表示",
                };
                item.setTitle(&NSString::from_str(title));
            }
            if is_space_only {
                !self.is_private()
            } else if is_ai_page || is_clip {
                !self.is_private() && self.active_host().is_some()
            } else if is_reader {
                self.active_host().is_some()
            } else if is_site_blocking {
                crate::content_blocker::enabled() && self.active_host().is_some()
            } else if is_bilingual {
                self.active_web_view().is_some()
                    && self.active_translation() == translation::Translation::Original
            } else if is_split {
                self.active_web_view().is_some()
            } else if is_space {
                !self.is_private()
            } else {
                !is_translate || self.active_web_view().is_some()
            }
        }

        #[unsafe(method(zoomIn:))]
        fn zoom_in(&self, _sender: Option<&AnyObject>) {
            self.step_zoom(zoom::Step::In);
        }

        #[unsafe(method(zoomOut:))]
        fn zoom_out(&self, _sender: Option<&AnyObject>) {
            self.step_zoom(zoom::Step::Out);
        }

        #[unsafe(method(actualSize:))]
        fn actual_size(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                web_view.set_page_zoom(1.0);
            }
            self.refresh_zoom_label();
        }

        #[unsafe(method(toggleWindowFullScreen:))]
        fn toggle_window_full_screen(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().window.get() {
                window.toggleFullScreen(None);
            }
        }

        #[unsafe(method(showWebInspector:))]
        fn show_web_inspector(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                show_inspector(&web_view);
            }
        }

        #[unsafe(method(showFindBar:))]
        fn show_find_bar(&self, _sender: Option<&AnyObject>) {
            let (Some(find_bar), Some(window)) =
                (self.ivars().find_bar.get(), self.ivars().window.get())
            else {
                return;
            };
            find_bar.glass.refresh_theme();
            find_bar.view.setHidden(false);
            window.makeFirstResponder(Some(&find_bar.field));
            select_all_text(&find_bar.field);
        }

        #[unsafe(method(findNext:))]
        fn find_next(&self, _sender: Option<&AnyObject>) {
            self.find(Direction::Forward, FindMode::Next);
        }

        #[unsafe(method(findPrevious:))]
        fn find_previous(&self, _sender: Option<&AnyObject>) {
            self.find(Direction::Backward, FindMode::Next);
        }

        /// 検索する文字が変わった（入力するたびに呼ばれる）
        #[unsafe(method(findFieldChanged:))]
        fn find_field_changed(&self, _sender: Option<&AnyObject>) {
            self.find(Direction::Forward, FindMode::NewQuery);
        }

        #[unsafe(method(closeFindBar:))]
        fn close_find_bar_action(&self, _sender: Option<&AnyObject>) {
            self.close_find_bar();
        }

        #[unsafe(method(showDownloads:))]
        fn show_downloads(&self, _sender: Option<&AnyObject>) {
            downloads::manager(self.mtm()).show_window();
        }

        /// 下部ターミナルの帯で、タブのターミナルかスペースのターミナルを選んだ

        /// 帯の「+」・「表示」>「スペースのターミナルを追加」
        #[unsafe(method(newSpaceTerminal:))]
        fn new_space_terminal_action(&self, _sender: Option<&AnyObject>) {
            self.new_space_terminal();
        }

        /// 帯の項目の閉じるボタン
        #[unsafe(method(closeSpaceTerminalButton:))]
        fn close_space_terminal_button(&self, sender: &NSButton) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.close_space_terminal(index);
            }
        }

        /// 帯の右クリックの「ターミナルを閉じる」
        #[unsafe(method(closeSpaceTerminal:))]
        fn close_space_terminal_action(&self, sender: &NSMenuItem) {
            if let Ok(index) = usize::try_from(sender.tag()) {
                self.close_space_terminal(index);
            }
        }

        #[unsafe(method(toggleTerminal:))]
        fn toggle_terminal(&self, _sender: Option<&AnyObject>) {
            if self.ivars().terminal_visible.get() {
                self.hide_terminal();
            } else {
                self.show_terminal();
            }
        }
    }
);

impl WindowController {
    /// ツールバーのボタンの有効・無効と、出すアイコン（SF Symbols の名前と説明。変えないなら None）。
    /// 戻る・進むの可否と、再読み込み / 中止の切り替え
    fn toolbar_button_state(
        &self,
        identifier: &str,
    ) -> (bool, Option<(&'static str, &'static str)>) {
        let web_view = self.active_web_view();
        match identifier {
            ITEM_BACK => (web_view.is_some_and(|w| w.can_go_back()), None),
            ITEM_FORWARD => (web_view.is_some_and(|w| w.can_go_forward()), None),
            ITEM_RELOAD => {
                let loading = web_view.as_ref().is_some_and(|w| w.is_loading());
                let icon = if loading {
                    ("xmark", "読み込みを中止")
                } else {
                    ("arrow.clockwise", "再読み込み")
                };
                (web_view.is_some(), Some(icon))
            }
            _ => (true, None),
        }
    }

    /// ツールバーとサイドバーの背面を、ウィンドウがアクティブかどうかに合わせる
    fn refresh_chrome_backdrop(&self) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let active = window.isKeyWindow() || window.isMainWindow();
        for backdrop in [
            ivars.toolbar_backdrop.get(),
            ivars.sidebar.get(),
            ivars.frame_backdrop.get(),
        ]
        .into_iter()
        .flatten()
        {
            ui::set_chrome_backdrop_active(backdrop, active);
        }
        self.refresh_chrome_backdrop_for_settings();
        if let Some(panel) = self.chat_panel() {
            panel.set_active(active);
        }
        self.set_new_tab_page_active(active);
        if let Some(panel) = ivars.terminal_panel.get() {
            crate::terminal::set_panel_active(panel, active);
        }
        // テーマを変えるとウィンドウは前面から外れるので、ここで浮かべた Glass の下地も合わせる
        if let Some(find_bar) = ivars.find_bar.get() {
            find_bar.glass.refresh_theme();
        }
        if let Some(link_status) = ivars.link_status.get() {
            link_status.glass.refresh_theme();
        }
    }

    /// プライベートウィンドウか
    pub(crate) fn is_private(&self) -> bool {
        self.ivars().kind == WindowKind::Private
    }

    /// 開いたページを履歴に残すか（プライベートウィンドウでは残さない）
    fn is_recording_history(&self) -> bool {
        !self.is_private()
    }

    /// このコントローラの NSWindow（open_window の前は None）
    pub(crate) fn window(&self) -> Option<&NSWindow> {
        self.ivars().window.get().map(|w| &**w)
    }

    /// ウィンドウを前面に出し、`id` のタブに切り替える
    pub(crate) fn bring_tab_to_front(&self, id: TabId) {
        if let Some(window) = self.window() {
            window.makeKeyAndOrderFront(None);
        }
        self.activate_tab(id);
    }

    /// `matches` に当てはまる Web ビューを持つタブ
    pub(crate) fn find_tab(&self, matches: impl Fn(&WKWebView) -> bool) -> Option<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find_map(|tab| matches(&tab.web_view).then_some(tab.id))
    }

    /// `matches` に当てはまる Web ビュー
    pub(crate) fn find_web_view(
        &self,
        matches: impl Fn(&WKWebView) -> bool,
    ) -> Option<Retained<WKWebView>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|tab| matches(&tab.web_view))
            .map(|tab| tab.web_view.clone())
    }

    /// NSAlert をこのウィンドウのシートで出し、閉じたら押されたボタンで `on_response` を呼ぶ。
    /// ウィンドウがなければすぐに `NSModalResponseAbort` で呼ぶ。
    /// シートは閉じるまで sheets に入れておく
    pub(crate) fn present_alert_sheet(
        &self,
        alert: &NSAlert,
        on_response: impl Fn(NSModalResponse) + 'static,
    ) {
        let Some(window) = self.window() else {
            on_response(NSModalResponseAbort);
            return;
        };
        let sheet: Retained<NSWindow> = alert.window();
        self.ivars().sheets.borrow_mut().push(sheet.clone());
        let this = self.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            this.ivars()
                .sheets
                .borrow_mut()
                .retain(|s| !std::ptr::eq(&raw const **s, &raw const *sheet));
            on_response(response);
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
    }

    pub(crate) fn new(mtm: MainThreadMarker, kind: WindowKind) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            kind,
            split_ratio: Cell::new(split::DEFAULT_SPLIT_RATIO),
            ..Ivars::default()
        });
        // SAFETY: ivars を設定した直後に、親クラス NSObject の init を 1 回だけ呼ぶ
        unsafe { msg_send![super(this), init] }
    }

    pub(crate) fn open_window(&self, saved: Option<session::SavedWindow>, url: Option<Url>) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        self.load_preferences();
        // 保存したウィンドウは、閉じたときのサイドバーの開閉状態に戻す
        if let Some(hidden) = saved.as_ref().and_then(|s| s.sidebar_hidden) {
            ivars.sidebar_hidden.set(hidden);
        }
        // チャットのカラムの幅と、ターミナルの高さも閉じたときのとおりにする
        if let Some(width) = saved.as_ref().and_then(|s| s.chat_width) {
            ivars
                .chat_width
                .set(width.clamp(crate::chat::CHAT_MIN_WIDTH, crate::chat::CHAT_MAX_WIDTH));
        }
        if let Some(height) = saved.as_ref().and_then(|s| s.terminal_height) {
            ivars.terminal_height.set(height);
        }
        let window = self.make_browser_window();
        // プライベートウィンドウは、ダーク表示と紫がかったアドレスバーで見分けられるようにする
        if self.is_private() {
            window.setAppearance(
                // SAFETY: AppKit が定義する定数を読むだけ
                NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
            );
        }
        self.make_address_bar();
        self.make_toolbar(&window);
        let saved_frame = saved.as_ref().and_then(|s| s.frame.clone());

        let root = window.contentView().expect("window has a content view");
        let bounds = root.bounds();

        // ページの板のまわりのぼかし（いちばん奥。位置は layout_content で合わせる）
        let frame_backdrop = ui::chrome_backdrop(mtm);
        root.addSubview(&frame_backdrop);
        let _ = ivars.frame_backdrop.set(frame_backdrop);

        // WKWebView を並べる領域。ウィンドウより一回り小さい角丸の板にする（位置は layout_content で合わせる）
        let container = NSView::initWithFrame(NSView::alloc(mtm), bounds);
        ui::round_corners(&container, layout::PAGE_CORNER_RADIUS);
        root.addSubview(&container);

        // ツールバーの背面のぼかし（ページより手前。高さは layout_content で合わせる）
        let backdrop = ui::chrome_backdrop(mtm);
        backdrop.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        root.addSubview(&backdrop);
        let _ = ivars.toolbar_backdrop.set(backdrop);

        let (sidebar, tab_list) = self.make_sidebar();
        root.addSubview(&sidebar);
        let _ = ivars.sidebar.set(sidebar);
        let _ = ivars.tab_list.set(tab_list);
        // サイドバーの右端（ページより手前に置いて、ドラッグを受け取る）
        let divider = sidebar::make_sidebar_divider(mtm);
        root.addSubview(&divider);
        let _ = ivars.sidebar_divider.set(divider);

        let find_bar = find_bar::make(mtm, self, ProtocolObject::from_ref(self));
        root.addSubview(&find_bar.view);
        let _ = ivars.find_bar.set(find_bar);

        let link_status = link_status::LinkStatus::new(mtm);
        root.addSubview(&link_status.view);
        let _ = ivars.link_status.set(link_status);

        let _ = ivars.window.set(window.clone());
        // ツールバーの高さの変化（全画面など）を受けて、サイドバーとページの配置を更新する
        // SAFETY: 監視の解除は window_closed で、同じ self とキーで行う。context は使わない（null）
        unsafe {
            window.addObserver_forKeyPath_options_context(
                self,
                &NSString::from_str("contentLayoutRect"),
                NSKeyValueObservingOptions::New,
                std::ptr::null_mut(),
            );
        }
        let _ = ivars.container.set(container);
        // プライベートウィンドウは、ほかのウィンドウと Cookie などを共有しない設定にする
        // （通常のウィンドウは、タブのスペースごとの設定を使う）
        if self.is_private() {
            let _ = ivars.configuration.set(private_configuration(mtm));
        }

        // 位置と大きさは、中身をすべて作ってから決める（先に決めるとツールバーの分だけ高くなる）
        self.place_window(&window, saved_frame.as_deref());
        window.makeKeyAndOrderFront(None);

        // 前回開いていたターミナルとチャットは、表示中のタブに切り替えたとき（sync_tab_panels）に開き直す
        self.restore_tabs(saved, url);
        // 新しいタブのページなら、新しいタブを開いたときと同じくアドレスバーを入力の対象にする
        if self.new_tab_page_shown() {
            self.select_address_bar();
        } else if let Some(web_view) = self.active_web_view() {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// 設定（サイドバーの表示とターミナルの高さ）を読む
    fn load_preferences(&self) {
        let ivars = self.ivars();
        let defaults = NSUserDefaults::standardUserDefaults();
        let width = defaults.doubleForKey(&NSString::from_str(DEFAULTS_SIDEBAR_WIDTH));
        let compact = if width > 0.0 {
            width <= SIDEBAR_COMPACT_WIDTH
        } else {
            defaults.boolForKey(&NSString::from_str(DEFAULTS_SIDEBAR_COMPACT_LEGACY))
        };
        ivars.sidebar_compact.set(compact);
        ivars.sidebar_width.set(if width > SIDEBAR_COMPACT_WIDTH {
            width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
        } else {
            SIDEBAR_WIDTH
        });
        ivars
            .sidebar_hidden
            .set(defaults.boolForKey(&NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN)));
        self.load_chat_width();
        let terminal_height = defaults.doubleForKey(&NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
        ivars.terminal_height.set(if terminal_height > 0.0 {
            terminal_height
        } else {
            TERMINAL_DEFAULT_HEIGHT
        });
    }

    /// ブラウザのウィンドウを作る（2 枚目からは手前のウィンドウから少しずらす）
    fn make_browser_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            // ページをツールバーの下まで広げ、ツールバーを半透明にする（Safari と同じ）
            | NSWindowStyleMask::FullSizeContentView;
        // SAFETY: NSWindow の指定イニシャライザ initWithContentRect:styleMask:backing:defer: を、宣言どおりの型の引数で呼ぶ
        let window: Retained<BrowserWindow> = unsafe {
            msg_send![
                BrowserWindow::alloc(mtm),
                initWithContentRect: NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(INITIAL_WIDTH, INITIAL_HEIGHT),
                ),
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let window: Retained<NSWindow> = Retained::into_super(window);
        keep_when_closed(&window);
        window.setTitle(&NSString::from_str("noctis"));
        // タイトルバーとツールバーを一体にしてタイトル文字は出さない。
        // 高さは薄い Compact（Zen ブラウザに近い約38pt。NSToolbar ではこれより薄くできない）
        // （タイトルはウィンドウメニューや Mission Control で使われる）
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
        // 標準のタイトルバー背景は消し、デスクトップを透かすぼかし（toolbar_backdrop）を自前で敷く
        window.setTitlebarAppearsTransparent(true);
        window.setDelegate(Some(ProtocolObject::from_ref(self)));
        window
    }

    /// ウィンドウの位置と大きさを決める。保存したウィンドウは閉じたときのとおりにする。
    /// 2 枚目からは手前のウィンドウと同じ大きさで、少しずらして重ねる。
    /// 1 枚目は最後に使ったウィンドウの位置と大きさ（なければ画面の中央）
    fn place_window(&self, window: &NSWindow, saved: Option<&str>) {
        if let Some(frame) = saved {
            window.setFrameFromString(&NSString::from_str(frame));
            return;
        }
        let front = front_controller()
            .filter(|c| !is_same_object(&**c, self))
            .and_then(|c| c.ivars().window.get().cloned());
        match front {
            Some(front) => {
                let frame = front.frame();
                window.setFrame_display(NSRect::new(window.frame().origin, frame.size), false);
                let top_left = NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height);
                window.cascadeTopLeftFromPoint(window.cascadeTopLeftFromPoint(top_left));
            }
            None => match NSUserDefaults::standardUserDefaults()
                .stringForKey(&NSString::from_str(DEFAULTS_WINDOW_FRAME))
            {
                Some(frame) => window.setFrameFromString(&frame),
                None => window.center(),
            },
        }
    }

    /// ウィンドウの位置と大きさが変わった。次に開くときのために保存する
    fn remember_frame(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        // 表示する前（開くときに位置と大きさを決めている間）と、全画面のときは保存しない
        if !window.isVisible() {
            return;
        }
        if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        if !crate::profile::is_temporary() {
            // SAFETY: NSString を値として保存するだけ
            unsafe {
                NSUserDefaults::standardUserDefaults().setObject_forKey(
                    Some(&window.stringWithSavedFrame()),
                    &NSString::from_str(DEFAULTS_WINDOW_FRAME),
                );
            }
        }
        crate::app::save_all_sessions();
    }

    /// 保存するこのウィンドウのタブ（保存するタブがなければ None）
    pub(crate) fn saved_window(&self) -> Option<session::SavedWindow> {
        let ivars = self.ivars();
        // プライベートウィンドウは保存しない
        if self.is_private() {
            return None;
        }
        let tabs = ivars.tabs.borrow();
        let active = ivars.active_tab.get();
        let mut saved = Vec::new();
        let mut active_index = 0;
        // 左右に並べているタブの、保存するタブの中での位置
        let pair = ivars.split.get();
        let (mut split_left, mut split_right) = (None, None);
        for tab in tabs.iter() {
            let Some(entry) = snapshot_tab(tab) else {
                continue;
            };
            if Some(tab.id) == active {
                active_index = saved.len();
            }
            if let Some((left, right)) = pair {
                if tab.id == left {
                    split_left = Some(saved.len());
                } else if tab.id == right {
                    split_right = Some(saved.len());
                }
            }
            saved.push(entry);
        }
        // 片方が保存されない（空のページ）なら、組も保存しない
        let split = split_left.zip(split_right);
        let collapsed = ivars.collapsed_spaces.borrow().iter().cloned().collect();
        let frame = ivars
            .window
            .get()
            .map(|window| window.stringWithSavedFrame().to_string());
        (!saved.is_empty()).then_some(session::SavedWindow {
            tabs: saved,
            active: active_index,
            collapsed,
            frame,
            sidebar_hidden: Some(ivars.sidebar_hidden.get()),
            chat_width: Some(ivars.chat_width.get()),
            terminal_height: Some(ivars.terminal_height.get()),
            split,
            split_ratio: split.map(|_| self.split_ratio()),
        })
    }

    /// ウィンドウを閉じた。タブの監視を外して、保存するウィンドウから外す
    pub(crate) fn window_closed(&self) {
        // CONTROLLERS から外すと最後の強参照がなくなるので、この関数を抜けるまで自分を保つ
        let keep = self.retain();
        let ids: Vec<TabId> = self.ivars().tabs.borrow().iter().map(|t| t.id).collect();
        for id in ids {
            self.notify_extension_tab_closing(id, true);
        }
        Self::notify_extension_window(&keep, extension_bridge::WindowEvent::Closed);
        let tabs: Vec<Tab> = self.ivars().tabs.borrow_mut().drain(..).collect();
        for tab in tabs {
            self.detach_web_view(&tab.web_view);
        }
        self.hide_suggestions();
        if let Some(window) = self.ivars().window.get() {
            // SAFETY: open_window で同じ self とキーで始めた監視を解除する
            unsafe {
                window.removeObserver_forKeyPath(self, &NSString::from_str("contentLayoutRect"));
            }
            window.setDelegate(None);
        }
        registry::unregister(self);
        save_all_sessions();
    }

    /// 閉じるタブの Web ビューを外す（insert_tab で始めた監視とデリゲートを解く）
    pub(crate) fn detach_web_view(&self, web_view: &WKWebView) {
        // SAFETY: insert_tab で同じキーを self が監視し、デリゲートに self を設定している
        unsafe {
            for key in OBSERVED_KEYS {
                web_view.removeObserver_forKeyPath(self, &NSString::from_str(key));
            }
            web_view.setNavigationDelegate(None);
            web_view.setUIDelegate(None);
        }
        // 入れ物ごと外す（Web インスペクタを開いていれば、それも入れ物の中にある）
        if let Some(host) = tabs::tab_host(web_view) {
            host.removeFromSuperview();
        }
        web_view.removeFromSuperview();
        security::forget(web_view);
        self.ivars()
            .blocked_port_pages
            .borrow_mut()
            .retain(|w| !is_same_object(&**w, web_view));
    }
}

/// メニュー項目・ボタンの tag（それ以外から呼ばれたら None）。
/// メニューバーの項目の tag は 0 なので、スペースのメニューバーの項目には -1 を入れて区別する
fn sender_tag(sender: Option<&AnyObject>) -> Option<isize> {
    let sender = sender?;
    let tag = if let Some(item) = sender.downcast_ref::<NSMenuItem>() {
        item.tag()
    } else {
        sender.downcast_ref::<NSButton>()?.tag()
    };
    (tag >= 0).then_some(tag)
}

impl WindowController {
    /// カメラ・マイク・位置情報の許可。スペースに記録があればそれを使い、なければ尋ねて記録する。
    /// `permissions` が複数（カメラとマイク）なら、すべて許可してあるときだけ許可する。
    /// プライベートウィンドウでは毎回尋ね、記録しない
    fn ask_site_permission(
        &self,
        web_view: &WKWebView,
        origin: &WKSecurityOrigin,
        what: &str,
        permissions: &[Permission],
        done: impl Fn(bool) + 'static,
    ) {
        let Some(space) = self.space_of(web_view) else {
            self.present_permission(origin, what, false, done);
            return;
        };
        let key = site_permissions::origin_key(origin);
        site_permissions::touch(&space, &key);
        let saved: Vec<Option<bool>> = permissions
            .iter()
            .map(|p| site_permissions::get(&space, *p, &key))
            .collect();
        if saved.contains(&Some(false)) {
            done(false);
            return;
        }
        if saved.iter().all(|s| *s == Some(true)) {
            done(true);
            return;
        }
        let permissions = permissions.to_vec();
        self.present_permission(origin, what, true, move |granted| {
            for permission in &permissions {
                site_permissions::set(&space, *permission, &key, granted);
            }
            done(granted);
        });
    }
}
