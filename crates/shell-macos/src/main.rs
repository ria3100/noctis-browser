// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS（AppKit + WebKit）版のブラウザ。
//!
//! タブごとに WKWebView を 1 つ持ち、表示中のタブ以外は非表示にする。
//! キー入力・IME・スクロール・カーソル・コンテキストメニュー・`<select>` などは WKWebView が処理する。

mod downloads;
mod find_bar;
mod library;
mod notifications;
mod prompts;
mod security;
mod session;
mod site_data;
mod suggestions;
mod terminal;

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2::{ClassType, Message};
use objc2_app_kit::{
    NSAnimationContext, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua,
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSApplicationTerminateReply, NSAutoresizingMaskOptions, NSBackingStoreType, NSBox, NSBoxType,
    NSButton, NSColor, NSControl, NSControlStateValueOff, NSControlStateValueOn,
    NSControlTextEditingDelegate, NSEvent, NSEventModifierFlags, NSFocusRingType, NSImage,
    NSImageScaling, NSImageView, NSLayoutAttribute, NSLayoutConstraint,
    NSLayoutConstraintOrientation, NSLineBreakMode, NSMenu, NSMenuDelegate, NSMenuItem,
    NSMenuToolbarItem, NSModalResponse, NSModalResponseOK, NSPrintInfo, NSPrintJobSavingURL,
    NSPrintSaveJob, NSPrintingPaginationMode, NSResponder, NSSavePanel, NSScrollView,
    NSSearchFieldDelegate, NSStackView, NSTextAlignment, NSTextField, NSTextFieldDelegate,
    NSTextView, NSTitlePosition, NSToolbar, NSToolbarDelegate, NSToolbarDisplayMode,
    NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem, NSToolbarItemValidation,
    NSToolbarItemVisibilityPriorityHigh, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility, NSWindowToolbarStyle,
};
use objc2_foundation::{
    NSArray, NSBundle, NSCopying, NSData, NSEdgeInsets, NSError, NSKeyValueObservingOptions,
    NSNotification, NSNumber, NSObject, NSObjectNSKeyValueCoding,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSOperationQueue, NSPoint, NSRect,
    NSSet, NSSize, NSString, NSURL, NSURLRequest, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration, NSUserDefaults,
};
use objc2_web_kit::{
    WKDownload, WKFindConfiguration, WKFindResult, WKMediaCaptureType, WKNavigation,
    WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKNavigationType, WKPermissionDecision, WKSecurityOrigin,
    WKUIDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore, WKWindowFeatures,
};
use url::Url;

const INITIAL_WIDTH: f64 = 1200.0;
const INITIAL_HEIGHT: f64 = 800.0;
/// 垂直タブのサイドバーの幅
const SIDEBAR_WIDTH: f64 = 240.0;
/// ファビコンだけを表示するときのサイドバーの幅
const SIDEBAR_COMPACT_WIDTH: f64 = 52.0;
/// 設定「タブの表示」をコンパクト（ファビコンのみ）にしているか（NSUserDefaults のキー）
const DEFAULTS_SIDEBAR_COMPACT: &str = "SidebarCompact";
/// タブ（サイドバー）を隠しているか（NSUserDefaults のキー）
const DEFAULTS_SIDEBAR_HIDDEN: &str = "SidebarHidden";
/// 下部ターミナルの高さ（NSUserDefaults のキー）
const DEFAULTS_TERMINAL_HEIGHT: &str = "TerminalHeight";
/// ⌘⇧T で開き直せる閉じたタブの数
const MAX_CLOSED_TABS: usize = 20;
const TERMINAL_DEFAULT_HEIGHT: f64 = 280.0;
const TERMINAL_MIN_HEIGHT: f64 = 80.0;
const TERMINAL_ANIMATION_DURATION: f64 = 0.25;
/// ターミナルを広げても、ページの表示に最低限残す高さ
const TERMINAL_MIN_PAGE_HEIGHT: f64 = 120.0;
/// サイドバーの切り替えアニメーションの長さ（秒）
const SIDEBAR_ANIMATION_DURATION: f64 = 0.25;
/// 押してからこれ以上上下に動かしたらドラッグとみなす（pt）
const TAB_DRAG_THRESHOLD: f64 = 4.0;
/// ドラッグ中にほかのタブが詰める・離したタブが収まるアニメーションの長さ（秒）
const TAB_MOVE_ANIMATION_DURATION: f64 = 0.15;
/// 「…」メニューのズームの行の幅と、「ズーム」の文字の位置（ほかの項目のタイトルにそろえる）
const ZOOM_MENU_WIDTH: f64 = 320.0;
const ZOOM_MENU_TITLE_X: f64 = 35.0;
/// ファビコンの表示サイズ
const FAVICON_SIZE: f64 = 16.0;
/// ページのファビコンの URL を返す JavaScript（指定がなければ /favicon.ico）
const FAVICON_SCRIPT: &str = r#"(() => {
  const links = [...document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"]')];
  const link = links.find(l => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
  return link ? link.href : new URL('/favicon.ico', location.href).href;
})()"#;
/// 「新しいタブ」ボタンの左端（タブの行のファビコンと位置をそろえる）
const NEW_TAB_LEADING: f64 = SIDEBAR_PADDING + 10.0;
/// サイドバーのタブ 1 行の高さ
const TAB_ROW_HEIGHT: f64 = 32.0;
const ADDRESS_BAR_MIN_WIDTH: f64 = 240.0;
const ADDRESS_BAR_MAX_WIDTH: f64 = 640.0;
const ADDRESS_BAR_HEIGHT: f64 = 28.0;
const ADDRESS_BAR_CORNER_RADIUS: f64 = 8.0;
/// アドレスバー背景の濃さ（文字色に対する不透明度）
const ADDRESS_BAR_FILL_ALPHA: f64 = 0.1;
/// アドレスバーの左右の内側の余白
const ADDRESS_BAR_PADDING: f64 = 10.0;
/// プライベートウィンドウのアドレスバーの背景（紫）の濃さ
const PRIVATE_ADDRESS_BAR_ALPHA: f64 = 0.35;
/// アドレスバーの右端から星（ブックマーク）までの間隔
const BOOKMARK_BUTTON_INSET: f64 = 6.0;
/// メニューバーの「ブックマーク」メニュー。先頭の固定の項目の数（後ろにブックマークを並べる）
const BOOKMARKS_MENU_TITLE: &str = "ブックマーク";
const BOOKMARKS_MENU_FIXED_ITEMS: isize = 3;
/// 「ブックマーク」メニューに並べる最大数
const BOOKMARKS_MENU_LIMIT: usize = 50;
/// サイドバーの内側の余白
const SIDEBAR_PADDING: f64 = 8.0;

// ツールバーの項目
const ITEM_SIDEBAR: &str = "noctis.sidebar";
const ITEM_BACK: &str = "noctis.back";
const ITEM_FORWARD: &str = "noctis.forward";
const ITEM_ADDRESS: &str = "noctis.address";
const ITEM_RELOAD: &str = "noctis.reload";
const ITEM_MORE: &str = "noctis.more";

/// KVO で監視する WKWebView のプロパティ
const OBSERVED_KEYS: [&str; 7] = [
    "title",
    "URL",
    "canGoBack",
    "canGoForward",
    "loading",
    "hasOnlySecureContent",
    // 音が鳴っているか（非公開のプロパティ。タブの行のスピーカーに使う）
    "_isPlayingAudio",
];

/// ページの拡大率の段階（Safari と同じ）
const ZOOM_LEVELS: [f64; 13] = [
    0.5, 0.63, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0,
];

thread_local! {
    /// 開いているブラウザのウィンドウ（開いた順）
    static CONTROLLERS: RefCell<Vec<Retained<WindowController>>> = const { RefCell::new(Vec::new()) };
    /// 全ウィンドウで共有する Web ビューの設定（Cookie などの保存先を含む）
    static CONFIGURATION: OnceCell<Retained<WKWebViewConfiguration>> = const { OnceCell::new() };
    static APP_CONTROLLER: OnceCell<Retained<AppController>> = const { OnceCell::new() };
    /// 終了中（終了時に閉じられるウィンドウで、保存したタブを消さないため）
    static TERMINATING: Cell<bool> = const { Cell::new(false) };
}

define_class!(
    /// アプリ全体の処理（起動・終了・タブの保存・「ブックマーク」メニュー）。
    /// ウィンドウごとの処理は WindowController が受け持つ。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAppController"]
    struct AppController;

    unsafe impl NSObjectProtocol for AppController {}

    unsafe impl NSApplicationDelegate for AppController {
        /// 前回のウィンドウとタブを復元する。引数の URL は最後のウィンドウに新しいタブで開く
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            let url = location_argument().and_then(|arg| noctis_core::resolve_location(&arg));
            let saved = session::load();
            if saved.is_empty() {
                open_browser_window(mtm, None, url, false);
                return;
            }
            let last = saved.len() - 1;
            for (index, window) in saved.into_iter().enumerate() {
                let url = if index == last { url.clone() } else { None };
                open_browser_window(mtm, Some(window), url, false);
            }
        }

        /// 終了する前（ウィンドウが閉じられる前）に、全ウィンドウのタブを保存する
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            save_all_sessions();
            TERMINATING.with(|t| t.set(true));
            NSApplicationTerminateReply::TerminateNow
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }

        /// Dock のアイコンを押したとき、ブラウザのウィンドウがなければ開く
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
            if all_controllers().is_empty() {
                open_browser_window(self.mtm(), None, None, false);
            }
            true
        }
    }

    unsafe impl NSMenuDelegate for AppController {
        /// 「ブックマーク」メニューを開く前に、ブックマークを並べ直す
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            if let Some(controller) = front_controller() {
                controller.rebuild_bookmarks_menu(menu);
            }
        }
    }

    impl AppController {
        #[unsafe(method(newWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, false);
        }

        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, true);
        }

        /// 履歴や設定のウィンドウが手前にあるときも、メニューの操作（⌘T など）を
        /// 手前のブラウザのウィンドウで行う（応答の連鎖の最後にあるこのオブジェクトから回す）
        #[unsafe(method(respondsToSelector:))]
        fn responds_to_selector(&self, selector: Sel) -> bool {
            let responds: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            responds
                || (is_menu_action(selector)
                    && front_controller().is_some_and(|c| c.respondsToSelector(selector)))
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target_for_selector(&self, selector: Sel) -> *mut AnyObject {
            match front_controller() {
                Some(controller) if is_menu_action(selector) => {
                    // 一覧（CONTROLLERS）が持っているので、返したあとも解放されない
                    Retained::as_ptr(&controller) as *mut AnyObject
                }
                _ => std::ptr::null_mut(),
            }
        }
    }
);

impl AppController {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// メニューの操作（`newTab:` のように引数 1 つで、delegate のメソッドではないもの）か
fn is_menu_action(selector: Sel) -> bool {
    let name = selector.name().to_string_lossy();
    name.matches(':').count() == 1
        && name.ends_with(':')
        && !name.starts_with("application")
        && !name.starts_with("menu")
}

type TabId = u64;

struct Tab {
    id: TabId,
    web_view: Retained<WKWebView>,
    /// ページのファビコン（読み込めていなければ None）
    favicon: Option<Retained<NSImage>>,
    /// 前回から復元したまま、まだ読み込んでいないページ（初めて表示するときに読み込む）
    pending: Option<session::SavedTab>,
}

#[derive(Default)]
struct Ivars {
    /// プライベートウィンドウ（Cookie などを保存せず、履歴にもタブの保存にも残さない）
    private: Cell<bool>,
    window: OnceCell<Retained<NSWindow>>,
    address_bar: OnceCell<Retained<NSTextField>>,
    /// アドレスバーの背景（ツールバーにはこれを置く）
    address_box: OnceCell<Retained<NSBox>>,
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
    sidebar_hidden: Cell<bool>,
    /// サイドバーをファビコンだけの細い表示にしているか（設定。NSUserDefaults に保存する）
    sidebar_compact: Cell<bool>,
    settings_window: OnceCell<Retained<NSWindow>>,
    /// 「…」メニューのズームの倍率表示
    zoom_label: OnceCell<Retained<NSTextField>>,
    /// ファビコンを取得するセッション（完了処理はメインスレッドで動く）
    favicon_session: OnceCell<Retained<NSURLSession>>,
    /// WKWebView を並べる領域（サイドバーの右。上端はツールバーの下に潜る）
    container: OnceCell<Retained<NSView>>,
    /// 全タブで共有する設定（Cookie などの保存先を含む）
    configuration: OnceCell<Retained<WKWebViewConfiguration>>,
    /// タブ（表示順）
    tabs: RefCell<Vec<Tab>>,
    active_tab: Cell<Option<TabId>>,
    next_tab_id: Cell<TabId>,
    /// 閉じたタブ（新しいものが末尾）と閉じたときの位置。⌘⇧T で開き直す
    closed_tabs: RefCell<Vec<(usize, session::SavedTab)>>,
    /// 表示中のシート（ページからのダイアログなど）。閉じるまで保持する
    sheets: RefCell<Vec<Retained<NSWindow>>>,
    /// 下部ターミナルの枠（初めて開くときに作る）
    terminal_panel: OnceCell<Retained<NSView>>,
    terminal_view: OnceCell<Retained<terminal::TerminalView>>,
    terminal_visible: Cell<bool>,
    terminal_height: Cell<f64>,
    /// ページ内検索のバー
    find_bar: OnceCell<find_bar::FindBar>,
    /// 何件目の一致を選んでいるか（1 から）と、一致の数
    find_index: Cell<usize>,
    find_count: Cell<usize>,
}

/// サイドバーのタブ 1 行（背景・ファビコン・タイトル・閉じるボタン）。
/// 行は tabs と同じ順に並べ、押された行の位置からタブを引く。閉じるボタンは tag にタブの ID を入れる。
struct TabRow {
    background: Retained<TabRowView>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    /// 音が鳴っている（またはミュートした）タブのスピーカー。押すとミュートを切り替える
    audio: Retained<NSButton>,
    close: Retained<NSButton>,
}

/// サイドバーでドラッグ中のタブ。
struct TabDrag {
    id: TabId,
    /// 押し始めた位置（ウィンドウ座標の y）
    start_y: f64,
    /// ドラッグ中にカーソルについて動く、行の見た目の写し（動き始めるまでは None）
    snapshot: Option<Retained<NSImageView>>,
    /// 写しの上端からつかんだ位置までの距離（一覧の座標）
    grab_offset: f64,
}

define_class!(
    /// サイドバーのタブ 1 行。押すとそのタブに切り替え、上下にドラッグすると並べ替える。
    /// 閉じるボタン以外の場所（ファビコン・タイトル）の操作はこの行で受け取る。
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTabRowView"]
    struct TabRowView;

    impl TabRowView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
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
    }
);

define_class!(
    /// 上端を原点にするビュー（スクロールビューの中身を上から詰めるため）。
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFlippedView"]
    struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

define_class!(
    /// ⌘ 付きのキーを、ページより先にメニューのショートカットに照合するウィンドウ。
    ///
    /// AppKit の既定ではキーウィンドウのビュー（WKWebView）が先に受け取るため、
    /// ページがキーを処理済みにすると ⌘T や ⌘W が効かなくなる（Safari ではページより
    /// ブラウザのショートカットが優先される）。
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindow"]
    struct BrowserWindow;

    impl BrowserWindow {
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let handled_by_menu = event.modifierFlags().contains(NSEventModifierFlags::Command)
                && NSApplication::sharedApplication(self.mtm())
                    .mainMenu()
                    .is_some_and(|menu| menu.performKeyEquivalent(event));
            handled_by_menu || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }
    }
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindowController"]
    #[ivars = Ivars]
    struct WindowController;

    unsafe impl NSObjectProtocol for WindowController {}

    unsafe impl NSWindowDelegate for WindowController {
        /// ウィンドウを閉じた。タブを片付けて、保存するタブから外す
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.window_closed();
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
            toolbar_identifiers()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn toolbar_allowed_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_identifiers()
        }
    }

    unsafe impl NSMenuDelegate for WindowController {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            if menu.title().to_string() == BOOKMARKS_MENU_TITLE {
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
                self.find(shift, false);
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
        /// 戻る・進むの可否と、再読み込み / 中止の切り替え
        #[unsafe(method(validateToolbarItem:))]
        fn validate_toolbar_item(&self, item: &NSToolbarItem) -> bool {
            let web_view = self.active_web_view();
            match item.itemIdentifier().to_string().as_str() {
                ITEM_BACK => web_view.is_some_and(|w| unsafe { w.canGoBack() }),
                ITEM_FORWARD => web_view.is_some_and(|w| unsafe { w.canGoForward() }),
                ITEM_RELOAD => {
                    let loading = web_view.as_ref().is_some_and(|w| unsafe { w.isLoading() });
                    let (symbol, label) = if loading {
                        ("xmark", "読み込みを中止")
                    } else {
                        ("arrow.clockwise", "再読み込み")
                    };
                    item.setImage(symbol_image(symbol, label).as_deref());
                    item.setToolTip(Some(&NSString::from_str(label)));
                    web_view.is_some()
                }
                _ => true,
            }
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
            let is_proceed = unsafe { navigation_action.request().URL() }
                .and_then(|url| url.scheme())
                .is_some_and(|scheme| scheme.to_string() == security::PROCEED_SCHEME);
            if is_proceed {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                security::proceed(web_view, navigation_action);
                return;
            }
            // ⌘ クリック・中クリックしたリンクは新しいタブで開く（⇧ も押していれば前面に出す）
            if let Some(activate) = link_new_tab_disposition(navigation_action) {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                let request = unsafe { navigation_action.request() };
                if let Some(configuration) = self.ivars().configuration.get().cloned() {
                    let web_view = self.insert_tab_after_active(&configuration, activate);
                    unsafe { web_view.loadRequest(&request) };
                }
                return;
            }
            let policy = if unsafe { navigation_action.shouldPerformDownload() } {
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
            let download = unsafe { navigation_response.isForMainFrame() }
                && (!unsafe { navigation_response.canShowMIMEType() }
                    || is_attachment(&*unsafe { navigation_response.response() }));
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
                    Retained::as_ptr(&credential) as *mut _,
                ));
                return;
            }
            self.present_authentication(challenge, completion_handler.copy());
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            self.fetch_favicon(web_view);
            // エラーページは履歴に残さない
            let is_error_page = navigation.is_some_and(|navigation| {
                let mut pages = self.ivars().error_pages.borrow_mut();
                let found = pages.iter().position(|n| std::ptr::eq(&**n, navigation));
                found.map(|i| pages.swap_remove(i)).is_some()
            });
            // エラーページとプライベートウィンドウは履歴に残さない
            if !is_error_page
                && !self.ivars().private.get()
                && let Some(url) = unsafe { web_view.URL() }.and_then(|u| u.absoluteString()) {
                let title = unsafe { web_view.title() }.map(|t| t.to_string()).unwrap_or_default();
                library::record_visit(&url.to_string(), &title);
            }
            self.save_session();
        }

        /// Web コンテンツのプロセスが落ちた。タブを残したまま再読み込みする。
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, web_view: &WKWebView) {
            unsafe { web_view.reload() };
        }
    }

    unsafe impl WKUIDelegate for WindowController {
        /// target=_blank や window.open。渡された設定で WKWebView を作り、新しいタブとして前面に開く。
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            navigation_action: &WKNavigationAction,
            _window_features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            // target="_blank" のリンクなど。⌘ クリック・中クリックなら後ろに開く
            let activate = link_new_tab_disposition(navigation_action).unwrap_or(true);
            Some(self.insert_tab_after_active(configuration, activate))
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
            _web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &objc2_web_kit::WKFrameInfo,
            capture_type: WKMediaCaptureType,
            decision_handler: &block2::DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            let what = match capture_type {
                WKMediaCaptureType::Camera => "カメラ",
                WKMediaCaptureType::Microphone => "マイク",
                _ => "カメラとマイク",
            };
            let done = decision_handler.copy();
            self.present_permission(origin, what, move |granted| {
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
                std::ptr::eq(&**w as *const NSWindow as *const AnyObject, object)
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
                .find(|t| std::ptr::eq(&*t.web_view as *const WKWebView as *const AnyObject, object))
                .map(|t| (t.id, t.web_view.clone()));
            if let Some((tab, web_view)) = tab {
                // 読み込み後にタイトルが変わった（SPA など）。履歴のタイトルを更新する
                if key_path.is_some_and(|k| k.to_string() == "title")
                    && !self.ivars().private.get()
                    && let Some(url) = unsafe { web_view.URL() }.and_then(|u| u.absoluteString())
                    && let Some(title) = unsafe { web_view.title() }
                {
                    library::update_title(&url.to_string(), &title.to_string());
                }
                if let Some(toolbar) = self.ivars().toolbar.get() {
                    toolbar.validateVisibleItems();
                }
                self.refresh_tab_list();
                if self.ivars().active_tab.get() == Some(tab) {
                    self.refresh_active_tab_info(false);
                }
            }
        }

        /// 位置情報（navigator.geolocation）を使おうとした。WebKit の非公開の UI デリゲートメソッド
        /// （WKUIDelegatePrivate）で、実装しないと常に拒否される
        #[unsafe(method(_webView:requestGeolocationPermissionForFrame:decisionHandler:))]
        fn request_geolocation_permission(
            &self,
            _web_view: &WKWebView,
            frame: &objc2_web_kit::WKFrameInfo,
            decision_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let frame = prompts::forwarding_target(frame, sel!(securityOrigin));
            let origin = unsafe { frame.securityOrigin() };
            let done = decision_handler.copy();
            self.present_permission(&origin, "位置情報", move |granted| {
                done.call((objc2::runtime::Bool::new(granted),));
            });
        }

        /// ページが通知（Notification API）を出す許可を求めた。プライベートウィンドウと、
        /// .app から起動していない（通知を出せない）ときは尋ねずに拒否する
        #[unsafe(method(_webView:requestNotificationPermissionForSecurityOrigin:decisionHandler:))]
        fn request_notification_permission(
            &self,
            _web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            decision_handler: &block2::DynBlock<dyn Fn(objc2::runtime::Bool)>,
        ) {
            let done = decision_handler.copy();
            if self.ivars().private.get() || !notifications::available() {
                done.call((objc2::runtime::Bool::NO,));
                return;
            }
            let key = notifications::origin_key(origin);
            if let Some(allowed) = notifications::permission(&key) {
                done.call((objc2::runtime::Bool::new(allowed),));
                return;
            }
            self.present_notification_permission(origin, move |allowed| {
                notifications::set_permission(&key, allowed);
                done.call((objc2::runtime::Bool::new(allowed),));
            });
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
            completion_handler.call((menu as *const NSMenu as *mut NSMenu,));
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
            if let Some(configuration) = self.ivars().configuration.get().cloned() {
                let web_view = self.insert_tab_after_active(&configuration, false);
                unsafe { web_view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
            }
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
                open_browser_window(self.mtm(), None, Some(url), self.ivars().private.get());
            }
        }

        #[unsafe(method(addressEntered:))]
        fn address_entered(&self, sender: &NSTextField) {
            self.hide_suggestions();
            let input = sender.stringValue().to_string();
            let Some(url) = noctis_core::resolve_location(&input) else {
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
            open_browser_window(self.mtm(), None, None, false);
        }

        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, true);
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
            #[allow(deprecated)]
            panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str(
                "pdf",
            )])));
            panel.setCanCreateDirectories(true);
            let title = unsafe { web_view.title() }
                .map(|t| t.to_string())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "ページ".to_owned());
            panel.setNameFieldStringValue(&NSString::from_str(&format!(
                "{}.pdf",
                pdf_file_stem(&title)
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
            library::show_history(self.mtm());
        }

        #[unsafe(method(showBookmarks:))]
        fn show_bookmarks(&self, _sender: Option<&AnyObject>) {
            library::show_bookmarks(self.mtm());
        }

        /// 表示中のページをブックマークに追加する（すでにあれば外す）
        #[unsafe(method(toggleBookmark:))]
        fn toggle_bookmark(&self, _sender: Option<&AnyObject>) {
            if let Some((url, title)) = self.current_page() {
                library::toggle_bookmark(&url, &title);
            }
        }

        /// 「ブックマーク」メニューの項目を選んだ（representedObject が URL）。表示中のタブで開く
        #[unsafe(method(openBookmark:))]
        fn open_bookmark(&self, sender: Option<&NSMenuItem>) {
            let Some(url) = sender
                .and_then(|item| item.representedObject())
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
            let Some(configuration) = self.ivars().configuration.get().cloned() else {
                return;
            };
            let (id, _) = self.insert_tab(&configuration, None, Some(saved), false);
            {
                let mut tabs = self.ivars().tabs.borrow_mut();
                if let Some(tab) = tabs.pop() {
                    let index = index.min(tabs.len());
                    tabs.insert(index, tab);
                }
            }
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
            let id = sender.tag() as TabId;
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

        /// サイドバーの行の閉じるボタンが押された（tag がタブの ID）
        #[unsafe(method(closeTabRow:))]
        fn close_tab_row(&self, sender: &NSButton) {
            self.close_tab_by_id(sender.tag() as TabId);
        }

        /// 設定ウィンドウで、タブの表示（tag 0: 通常 / 1: コンパクト）が選ばれた
        #[unsafe(method(tabStyleChanged:))]
        fn tab_style_changed(&self, sender: &NSButton) {
            let compact = sender.tag() == 1;
            NSUserDefaults::standardUserDefaults()
                .setBool_forKey(compact, &NSString::from_str(DEFAULTS_SIDEBAR_COMPACT));
            for controller in all_controllers() {
                controller.ivars().sidebar_compact.set(compact);
                controller.animate_sidebar();
            }
        }

        #[unsafe(method(showSettings:))]
        fn show_settings(&self, _sender: Option<&AnyObject>) {
            let window = self
                .ivars()
                .settings_window
                .get_or_init(|| self.make_settings_window());
            window.makeKeyAndOrderFront(None);
        }

        /// 設定の「キャッシュを消去…」
        #[unsafe(method(clearCache:))]
        fn clear_cache(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().settings_window.get() {
                self.confirm_clear_site_data(window, site_data::Kind::Cache);
            }
        }

        /// 設定の「Cookie とサイトのデータを消去…」
        #[unsafe(method(clearSiteData:))]
        fn clear_site_data(&self, _sender: Option<&AnyObject>) {
            if let Some(window) = self.ivars().settings_window.get() {
                self.confirm_clear_site_data(window, site_data::Kind::All);
            }
        }

        #[unsafe(method(toggleTabSidebar:))]
        fn toggle_tab_sidebar(&self, _sender: Option<&AnyObject>) {
            let hidden = !self.ivars().sidebar_hidden.get();
            self.ivars().sidebar_hidden.set(hidden);
            NSUserDefaults::standardUserDefaults()
                .setBool_forKey(hidden, &NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN));
            self.animate_sidebar();
        }

        /// ⌘1〜⌘9（tag が 1〜9。9 は最後のタブ）
        #[unsafe(method(selectTabByNumber:))]
        fn select_tab_by_number(&self, sender: &NSMenuItem) {
            let count = self.ivars().tabs.borrow().len() as isize;
            let number = sender.tag();
            let index = if number == 9 { count - 1 } else { number - 1 };
            self.activate_tab_at(index);
        }

        #[unsafe(method(selectNextTab:))]
        fn select_next_tab(&self, _sender: Option<&AnyObject>) {
            self.activate_relative_tab(1);
        }

        #[unsafe(method(selectPreviousTab:))]
        fn select_previous_tab(&self, _sender: Option<&AnyObject>) {
            self.activate_relative_tab(-1);
        }

        #[unsafe(method(focusAddressBar:))]
        fn focus_address_bar(&self, _sender: Option<&AnyObject>) {
            self.select_address_bar();
        }

        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                unsafe { web_view.goBack() };
            }
        }

        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                unsafe { web_view.goForward() };
            }
        }

        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                unsafe { web_view.reload() };
            }
        }

        /// ツールバーの再読み込みボタン（読み込み中は中止）
        #[unsafe(method(reloadOrStop:))]
        fn reload_or_stop(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                unsafe {
                    if web_view.isLoading() {
                        web_view.stopLoading();
                    } else {
                        web_view.reload();
                    }
                }
            }
        }

        #[unsafe(method(zoomIn:))]
        fn zoom_in(&self, _sender: Option<&AnyObject>) {
            self.step_zoom(1);
        }

        #[unsafe(method(zoomOut:))]
        fn zoom_out(&self, _sender: Option<&AnyObject>) {
            self.step_zoom(-1);
        }

        #[unsafe(method(actualSize:))]
        fn actual_size(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                unsafe { web_view.setPageZoom(1.0) };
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
            find_bar.view.setHidden(false);
            window.makeFirstResponder(Some(&find_bar.field));
            // SAFETY: メインスレッドから、ウィンドウに追加済みの入力欄に対して呼ぶ。
            unsafe { find_bar.field.selectText(None) };
        }

        #[unsafe(method(findNext:))]
        fn find_next(&self, _sender: Option<&AnyObject>) {
            self.find(false, false);
        }

        #[unsafe(method(findPrevious:))]
        fn find_previous(&self, _sender: Option<&AnyObject>) {
            self.find(true, false);
        }

        /// 検索する文字が変わった（入力するたびに呼ばれる）
        #[unsafe(method(findFieldChanged:))]
        fn find_field_changed(&self, _sender: Option<&AnyObject>) {
            self.find(false, true);
        }

        #[unsafe(method(closeFindBar:))]
        fn close_find_bar_action(&self, _sender: Option<&AnyObject>) {
            self.close_find_bar();
        }

        #[unsafe(method(showDownloads:))]
        fn show_downloads(&self, _sender: Option<&AnyObject>) {
            downloads::manager(self.mtm()).show_window();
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
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        unsafe { msg_send![super(this), init] }
    }

    fn open_window(&self, saved: Option<session::SavedWindow>, url: Option<Url>) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        let defaults = NSUserDefaults::standardUserDefaults();
        ivars
            .sidebar_compact
            .set(defaults.boolForKey(&NSString::from_str(DEFAULTS_SIDEBAR_COMPACT)));
        ivars
            .sidebar_hidden
            .set(defaults.boolForKey(&NSString::from_str(DEFAULTS_SIDEBAR_HIDDEN)));
        let terminal_height = defaults.doubleForKey(&NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
        ivars.terminal_height.set(if terminal_height > 0.0 {
            terminal_height
        } else {
            TERMINAL_DEFAULT_HEIGHT
        });

        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable
            // ページをツールバーの下まで広げ、ツールバーを半透明にする（Safari と同じ）
            | NSWindowStyleMask::FullSizeContentView;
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
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str("noctis"));
        // タイトルバーとツールバーを一体にしてタイトル文字は出さない。
        // 高さは薄い Compact（Zen ブラウザに近い約38pt。NSToolbar ではこれより薄くできない）
        // （タイトルはウィンドウメニューや Mission Control で使われる）
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setToolbarStyle(NSWindowToolbarStyle::UnifiedCompact);
        // 標準のタイトルバー背景は消し、デスクトップを透かすぼかし（toolbar_backdrop）を自前で敷く
        window.setTitlebarAppearsTransparent(true);
        // 2 枚目からは手前のウィンドウから少しずらして重ねる
        match front_controller().and_then(|c| c.ivars().window.get().cloned()) {
            Some(front) => {
                let frame = front.frame();
                let top_left = NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height);
                window.cascadeTopLeftFromPoint(window.cascadeTopLeftFromPoint(top_left));
            }
            None => window.center(),
        }
        window.setDelegate(Some(ProtocolObject::from_ref(self)));

        // アドレスバー（ツールバーの左右中央に置く。幅は空きに合わせて最小〜最大の間で伸縮）。
        // 見た目は Zen ブラウザに合わせ、枠なしの文字欄を半透明の角丸の背景（NSBox）に載せる
        let address_bar = NSTextField::textFieldWithString(&NSString::from_str(""), mtm);
        address_bar.setBezeled(false);
        address_bar.setDrawsBackground(false);
        address_bar.setFocusRingType(NSFocusRingType::None);
        address_bar.setUsesSingleLineMode(true);
        address_bar.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        address_bar
            .setPlaceholderString(Some(&NSString::from_str("検索または Web サイト名を入力")));
        address_bar.setTranslatesAutoresizingMaskIntoConstraints(false);
        unsafe {
            address_bar.setTarget(Some(self));
            address_bar.setAction(Some(sel!(addressEntered:)));
            // 入力中の候補（controlTextDidChange: など）を受け取る
            address_bar.setDelegate(Some(ProtocolObject::from_ref(self)));
        }

        let address_box = NSBox::new(mtm);
        address_box.setBoxType(NSBoxType::Custom);
        address_box.setTitlePosition(NSTitlePosition::NoTitle);
        address_box.setBorderWidth(0.0);
        address_box.setCornerRadius(ADDRESS_BAR_CORNER_RADIUS);
        // 文字色を薄くした色なので、ダーク / ライトどちらでも背景より少し明るく（暗く）なる
        address_box
            .setFillColor(&NSColor::labelColor().colorWithAlphaComponent(ADDRESS_BAR_FILL_ALPHA));
        // プライベートウィンドウは、ダーク表示と紫がかったアドレスバーで見分けられるようにする
        if ivars.private.get() {
            window.setAppearance(
                NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
            );
            address_box.setFillColor(
                &NSColor::systemPurpleColor().colorWithAlphaComponent(PRIVATE_ADDRESS_BAR_ALPHA),
            );
            address_bar.setPlaceholderString(Some(&NSString::from_str(
                "プライベートブラウズ — 検索または Web サイト名を入力",
            )));
        }
        address_box.setContentViewMargins(NSSize::new(0.0, 0.0));
        address_box.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = address_box.contentView().expect("NSBox has a content view");
        content.addSubview(&address_bar);
        // 左端の鍵（接続の安全性。押すと説明と証明書を出す）
        let security_button = unsafe {
            NSButton::buttonWithImage_target_action(
                &symbol_image("lock.fill", "安全な接続").expect("SF Symbol exists"),
                Some(self),
                Some(sel!(showSecurityInfo:)),
                mtm,
            )
        };
        security_button.setBordered(false);
        security_button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        security_button.setTranslatesAutoresizingMaskIntoConstraints(false);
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
        // 右端の星（ブックマーク）
        let bookmark_button = unsafe {
            NSButton::buttonWithImage_target_action(
                &symbol_image("star", "ブックマークに追加").expect("SF Symbol exists"),
                Some(self),
                Some(sel!(toggleBookmark:)),
                mtm,
            )
        };
        bookmark_button.setBordered(false);
        bookmark_button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        bookmark_button.setTranslatesAutoresizingMaskIntoConstraints(false);
        bookmark_button.setHidden(true);
        content.addSubview(&bookmark_button);
        bookmark_button
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -BOOKMARK_BUTTON_INSET)
            .setActive(true);
        bookmark_button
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
            .constraintEqualToAnchor_constant(&bookmark_button.leadingAnchor(), -4.0)
            .setActive(true);
        address_bar
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor())
            .setActive(true);
        let height = address_box
            .heightAnchor()
            .constraintEqualToConstant(ADDRESS_BAR_HEIGHT);
        height.setPriority(750.0);
        height.setActive(true);
        let width = address_box.widthAnchor();
        width
            .constraintGreaterThanOrEqualToConstant(ADDRESS_BAR_MIN_WIDTH)
            .setActive(true);
        width
            .constraintLessThanOrEqualToConstant(ADDRESS_BAR_MAX_WIDTH)
            .setActive(true);
        let _ = ivars.address_box.set(address_box);
        let _ = ivars.bookmark_button.set(bookmark_button);
        let _ = ivars
            .security_button
            .set((security_button, leading_plain, leading_with_icon));
        let _ = ivars.address_bar.set(address_bar);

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
        let _ = ivars.toolbar.set(toolbar);

        let root = window.contentView().expect("window has a content view");
        let bounds = root.bounds();

        // WKWebView を並べる領域（残りすべて）
        let container = NSView::initWithFrame(NSView::alloc(mtm), bounds);
        container.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        root.addSubview(&container);

        // ツールバーの背面のぼかし（ページより手前。高さは apply_obscured_insets で合わせる）。
        // ウィンドウの後ろ（デスクトップや他のウィンドウ）をぼかして透かす
        let backdrop = NSVisualEffectView::new(mtm);
        // マテリアルは Zen ブラウザと同程度に透ける Popover（Titlebar は色が沈みすぎる）
        backdrop.setMaterial(NSVisualEffectMaterial::Popover);
        backdrop.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        backdrop.setState(NSVisualEffectState::FollowsWindowActiveState);
        backdrop.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        root.addSubview(&backdrop);
        let _ = ivars.toolbar_backdrop.set(backdrop);

        let (sidebar, tab_list) = self.make_sidebar();
        root.addSubview(&sidebar);
        let _ = ivars.sidebar.set(sidebar);
        let _ = ivars.tab_list.set(tab_list);

        let find_bar = find_bar::make(mtm, self, ProtocolObject::from_ref(self));
        root.addSubview(&find_bar.view);
        let _ = ivars.find_bar.set(find_bar);

        let _ = ivars.window.set(window.clone());
        // ツールバーの高さの変化（全画面など）を受けて、サイドバーとページの配置を更新する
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
        let configuration = if ivars.private.get() {
            make_configuration(mtm, true)
        } else {
            shared_configuration(mtm)
        };
        let _ = ivars.configuration.set(configuration.clone());

        window.makeKeyAndOrderFront(None);

        // 前回のタブを復元する（表示中だったタブ以外は、表示するまで読み込まない）
        if let Some(saved) = saved {
            let active = saved.active;
            let ids: Vec<TabId> = saved
                .tabs
                .into_iter()
                .map(|tab| self.insert_tab(&configuration, None, Some(tab), false).0)
                .collect();
            if let Some(id) = ids.get(active) {
                self.activate_tab(*id);
            }
        }
        // URL は新しいタブで開く。何も開いていなければホームを開く
        if url.is_some() || self.ivars().tabs.borrow().is_empty() {
            let url = url.unwrap_or_else(|| {
                Url::parse(noctis_core::DEFAULT_HOME).expect("valid default URL")
            });
            self.add_tab(&configuration, Some(&url));
        }
        if let Some(web_view) = self.active_web_view() {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// 開いているタブを保存する（全ウィンドウ分をまとめて保存する）
    fn save_session(&self) {
        save_all_sessions();
    }

    /// 保存するこのウィンドウのタブ（保存するタブがなければ None）
    fn saved_window(&self) -> Option<session::SavedWindow> {
        let ivars = self.ivars();
        // プライベートウィンドウは保存しない
        if ivars.private.get() {
            return None;
        }
        let tabs = ivars.tabs.borrow();
        let active = ivars.active_tab.get();
        let mut saved = Vec::new();
        let mut active_index = 0;
        for tab in tabs.iter() {
            let Some(entry) = snapshot_tab(tab) else {
                continue;
            };
            if Some(tab.id) == active {
                active_index = saved.len();
            }
            saved.push(entry);
        }
        (!saved.is_empty()).then_some(session::SavedWindow {
            tabs: saved,
            active: active_index,
        })
    }

    /// ウィンドウを閉じた。タブの監視を外して、保存するウィンドウから外す
    fn window_closed(&self) {
        // CONTROLLERS から外すと最後の強参照がなくなるので、この関数を抜けるまで自分を保つ
        let _keep = self.retain();
        let tabs: Vec<Tab> = self.ivars().tabs.borrow_mut().drain(..).collect();
        for tab in tabs {
            self.detach_web_view(&tab.web_view);
        }
        self.hide_suggestions();
        if let Some(window) = self.ivars().window.get() {
            unsafe {
                window.removeObserver_forKeyPath(self, &NSString::from_str("contentLayoutRect"));
            }
            window.setDelegate(None);
        }
        CONTROLLERS.with(|c| c.borrow_mut().retain(|c| !std::ptr::eq(&**c, self)));
        save_all_sessions();
    }

    /// 閉じるタブの Web ビューを外す（insert_tab で始めた監視とデリゲートを解く）
    fn detach_web_view(&self, web_view: &WKWebView) {
        // SAFETY: insert_tab で同じキーを self が監視し、デリゲートに self を設定している
        unsafe {
            for key in OBSERVED_KEYS {
                web_view.removeObserver_forKeyPath(self, &NSString::from_str(key));
            }
            web_view.setNavigationDelegate(None);
            web_view.setUIDelegate(None);
        }
        web_view.removeFromSuperview();
        security::forget(web_view);
    }

    fn make_toolbar_item(&self, identifier: &NSString) -> Option<Retained<NSToolbarItem>> {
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
    fn make_more_menu_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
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
    fn make_zoom_menu_view(&self) -> Retained<NSView> {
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
            let button = unsafe {
                NSButton::buttonWithImage_target_action(
                    &symbol_image(symbol, description).expect("SF Symbol exists"),
                    Some(self),
                    Some(action),
                    mtm,
                )
            };
            button.setBordered(false);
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
    fn refresh_zoom_label(&self) {
        let Some(label) = self.ivars().zoom_label.get() else {
            return;
        };
        let zoom = self
            .active_web_view()
            .map(|w| unsafe { w.pageZoom() })
            .unwrap_or(1.0);
        label.setStringValue(&NSString::from_str(&format!("{:.0}%", zoom * 100.0)));
    }

    /// サイドバーとページの領域を、ツールバーの高さとサイドバーの表示状態に合わせて配置する。
    fn layout_content(&self) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let bounds = root.bounds();
        // ツールバーに隠れる上端の高さ
        let top = (bounds.size.height - window.contentLayoutRect().size.height).max(0.0);
        if let Some(backdrop) = ivars.toolbar_backdrop.get() {
            backdrop.setFrame(NSRect::new(
                NSPoint::new(0.0, bounds.size.height - top),
                NSSize::new(bounds.size.width, top),
            ));
        }
        let hidden = ivars.sidebar_hidden.get();
        let full_width = if ivars.sidebar_compact.get() {
            SIDEBAR_COMPACT_WIDTH
        } else {
            SIDEBAR_WIDTH
        };
        let sidebar_width = if hidden { 0.0 } else { full_width };
        if let Some(sidebar) = ivars.sidebar.get() {
            // 隠すときは左へずらしてウィンドウの外に出す（アニメーションで滑らせるため）
            sidebar.setFrame(NSRect::new(
                NSPoint::new(if hidden { -full_width } else { 0.0 }, 0.0),
                NSSize::new(full_width, bounds.size.height - top),
            ));
            sidebar.layoutSubtreeIfNeeded();
        }
        // 開いているときの高さ。閉じているときは枠の高さを 0 にする（開閉はこの高さのアニメーション）
        let full_terminal_height =
            self.clamped_terminal_height(ivars.terminal_height.get(), bounds.size.height - top);
        let terminal_height = if ivars.terminal_visible.get() {
            full_terminal_height
        } else {
            0.0
        };
        if let Some(panel) = ivars.terminal_panel.get() {
            panel.setFrame(NSRect::new(
                NSPoint::new(sidebar_width, 0.0),
                NSSize::new(bounds.size.width - sidebar_width, terminal_height),
            ));
        }
        if let Some(view) = ivars.terminal_view.get() {
            // ターミナルは常に開いたときの大きさで、枠の上端に付ける（上端の 1pt は境界線）
            view.setFrame(NSRect::new(
                NSPoint::new(0.0, terminal_height - full_terminal_height),
                NSSize::new(
                    bounds.size.width - sidebar_width,
                    full_terminal_height - 1.0,
                ),
            ));
        }
        if let Some(container) = ivars.container.get() {
            container.setFrame(NSRect::new(
                NSPoint::new(sidebar_width, terminal_height),
                NSSize::new(
                    bounds.size.width - sidebar_width,
                    bounds.size.height - terminal_height,
                ),
            ));
        }
        if let Some(find_bar) = ivars.find_bar.get() {
            // ページの右上（ツールバーの下）に浮かべる
            find_bar.view.setFrame(NSRect::new(
                NSPoint::new(
                    bounds.size.width - find_bar::WIDTH - find_bar::MARGIN,
                    bounds.size.height - top - find_bar::HEIGHT - find_bar::MARGIN,
                ),
                NSSize::new(find_bar::WIDTH, find_bar::HEIGHT),
            ));
        }
        for tab in ivars.tabs.borrow().iter() {
            set_obscured_top_inset(&tab.web_view, top);
        }
    }

    // --- ページ内検索 ---

    /// 表示中のタブで、検索バーの文字の次（`backwards` なら前）の一致を選ぶ。
    /// `restart` が true（文字が変わった）ならページの先頭から探し、一致の数を数え直す
    fn find(&self, backwards: bool, restart: bool) {
        let ivars = self.ivars();
        let (Some(find_bar), Some(web_view)) = (ivars.find_bar.get(), self.active_web_view())
        else {
            return;
        };
        if find_bar.view.isHidden() {
            return;
        }
        let query = find_bar.field.stringValue();
        if query.length() == 0 {
            ivars.find_index.set(0);
            ivars.find_count.set(0);
            find_bar.count.setStringValue(&NSString::from_str(""));
            return;
        }
        let this = self.retain();
        let search = RcBlock::new(move |_result: *mut AnyObject, _error: *mut NSError| {
            let app = this.clone();
            let Some(web_view) = app.active_web_view() else {
                return;
            };
            let configuration = unsafe { WKFindConfiguration::new(app.mtm()) };
            unsafe {
                configuration.setBackwards(backwards);
                configuration.setWraps(true);
                configuration.setCaseSensitive(false);
            }
            let app_for_done = app.clone();
            let done = RcBlock::new(move |result: NonNull<WKFindResult>| {
                // SAFETY: WebKit がメインスレッドで有効な結果を渡す。
                let found = unsafe { result.as_ref().matchFound() };
                app_for_done.after_find(found, backwards, restart);
            });
            let query = app
                .ivars()
                .find_bar
                .get()
                .map(|f| f.field.stringValue())
                .unwrap_or_default();
            unsafe {
                web_view.findString_withConfiguration_completionHandler(
                    &query,
                    Some(&configuration),
                    &done,
                )
            };
        });
        if restart {
            // 選択を外してから探すと、ページの先頭から（1 件目から）見つかる
            unsafe {
                web_view.evaluateJavaScript_completionHandler(
                    &NSString::from_str("window.getSelection().removeAllRanges()"),
                    Some(&search),
                )
            };
        } else {
            search.call((std::ptr::null_mut(), std::ptr::null_mut()));
        }
    }

    fn after_find(&self, found: bool, backwards: bool, restart: bool) {
        let ivars = self.ivars();
        let Some(find_bar) = ivars.find_bar.get() else {
            return;
        };
        if !found {
            ivars.find_index.set(0);
            ivars.find_count.set(0);
            find_bar
                .count
                .setStringValue(&NSString::from_str("見つかりません"));
            return;
        }
        if restart {
            ivars.find_index.set(1);
            let Some(web_view) = self.active_web_view() else {
                return;
            };
            let script = find_bar::count_script(&find_bar.field.stringValue().to_string());
            let this = self.retain();
            let counted = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit がメインスレッドで、数値（または nil）を渡して呼ぶ。
                let count = unsafe { result.as_ref() }
                    .and_then(|r| r.downcast_ref::<NSNumber>())
                    .map_or(0, |n| n.integerValue().max(0) as usize);
                {
                    let app = &this;
                    // 数え方の違い（非表示の文字など）で 0 になっても、見つかった 1 件は数える
                    app.ivars().find_count.set(count.max(1));
                    app.refresh_find_count();
                }
            });
            unsafe {
                web_view.evaluateJavaScript_completionHandler(
                    &NSString::from_str(&script),
                    Some(&counted),
                )
            };
            return;
        }
        let count = ivars.find_count.get().max(1);
        let index = ivars.find_index.get();
        let next = if backwards {
            if index <= 1 { count } else { index - 1 }
        } else if index >= count {
            1
        } else {
            index + 1
        };
        ivars.find_index.set(next);
        self.refresh_find_count();
    }

    fn refresh_find_count(&self) {
        let ivars = self.ivars();
        if let Some(find_bar) = ivars.find_bar.get() {
            let text = format!("{} / {}", ivars.find_index.get(), ivars.find_count.get());
            find_bar.count.setStringValue(&NSString::from_str(&text));
        }
    }

    /// 検索バーを閉じる（入力中ならページに戻る）
    fn close_find_bar(&self) {
        let ivars = self.ivars();
        let Some(find_bar) = ivars.find_bar.get() else {
            return;
        };
        if find_bar.view.isHidden() {
            return;
        }
        find_bar.view.setHidden(true);
        if let (Some(window), Some(web_view)) = (ivars.window.get(), self.active_web_view()) {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// ターミナルの高さを、最小の高さとページに残す高さの間に収める（`available` はツールバーの下の高さ）
    fn clamped_terminal_height(&self, height: f64, available: f64) -> f64 {
        height
            .min(available - TERMINAL_MIN_PAGE_HEIGHT)
            .max(TERMINAL_MIN_HEIGHT)
    }

    /// 下部ターミナルを開く（初めてなら作り、シェルが終了していれば起動し直す）。
    fn show_terminal(&self) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        if ivars.terminal_panel.get().is_none() {
            let (panel, view) = terminal::make_panel(
                self.mtm(),
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(root.bounds().size.width, ivars.terminal_height.get()),
                ),
            );
            // サイドバーより奥（サイドバーを出し入れするアニメーションで上に重ならないように）
            if let Some(sidebar) = ivars.sidebar.get() {
                root.addSubview_positioned_relativeTo(
                    &panel,
                    objc2_app_kit::NSWindowOrderingMode::Below,
                    Some(sidebar),
                );
            } else {
                root.addSubview(&panel);
            }
            let _ = ivars.terminal_panel.set(panel);
            let _ = ivars.terminal_view.set(view);
            // 閉じた状態（高さ 0）から開くアニメーションを始める
            self.layout_content();
        }
        ivars.terminal_visible.set(true);
        if let Some(panel) = ivars.terminal_panel.get() {
            panel.setHidden(false);
        }
        // シェルの起動（libghostty の描画の準備）はアニメーションの前に済ませる。
        // アニメーション中に作ると、初回に描画されないため
        let started = ivars
            .terminal_view
            .get()
            .is_some_and(|view| view.ensure_surface());
        self.animate_terminal();
        if started && let Some(view) = ivars.terminal_view.get() {
            window.makeFirstResponder(Some(view));
        }
    }

    /// 下部ターミナルを閉じる（シェルは動かしたままにし、次に開いたときに続きから使える）。
    fn hide_terminal(&self) {
        let ivars = self.ivars();
        ivars.terminal_visible.set(false);
        self.animate_terminal();
        let Some(window) = ivars.window.get() else {
            return;
        };
        // ターミナルに入力中だったら、表示中のページに戻す
        let focused_terminal = match (window.firstResponder(), ivars.terminal_view.get()) {
            (Some(responder), Some(view)) => std::ptr::eq(
                Retained::as_ptr(&responder).cast::<c_void>(),
                Retained::as_ptr(view).cast::<c_void>(),
            ),
            _ => false,
        };
        if focused_terminal {
            match self.active_web_view() {
                Some(web_view) => window.makeFirstResponder(Some(&web_view)),
                None => window.makeFirstResponder(None),
            };
        }
    }

    /// ターミナルの開閉をアニメーションで反映する。閉じ終わったら枠を隠す（描画を止める）
    fn animate_terminal(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(TERMINAL_ANIMATION_DURATION);
            context.setAllowsImplicitAnimation(true);
            this.layout_content();
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            let app = &this;
            let ivars = app.ivars();
            // 閉じている途中で開き直していなければ隠す
            if !ivars.terminal_visible.get()
                && let Some(panel) = ivars.terminal_panel.get()
            {
                panel.setHidden(true);
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }

    /// 境界線のドラッグで高さを変える（`bottom_to_top` はウィンドウの下端から境界線までの高さ）。
    /// `save` が true なら（ドラッグの終わり）高さを保存する
    pub fn set_terminal_height(&self, bottom_to_top: f64, save: bool) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let bounds = root.bounds();
        let top = (bounds.size.height - window.contentLayoutRect().size.height).max(0.0);
        let height = self.clamped_terminal_height(bottom_to_top, bounds.size.height - top);
        ivars.terminal_height.set(height);
        self.layout_content();
        if save {
            NSUserDefaults::standardUserDefaults()
                .setDouble_forKey(height, &NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
        }
    }

    /// シェルが終了した（ターミナルを閉じる。次に開くと新しいシェルを起動する）
    pub fn terminal_closed(&self) {
        if self.ivars().terminal_visible.get() {
            self.hide_terminal();
        }
    }

    /// ターミナルで ⌘ クリックしたリンクなどを新しいタブで開く
    pub fn open_in_new_tab(&self, text: &str) {
        let Some(url) = noctis_core::resolve_location(text) else {
            return;
        };
        if let Some(configuration) = self.ivars().configuration.get().cloned() {
            self.add_tab(&configuration, Some(&url));
        }
    }

    /// 設定ウィンドウ（タブの表示: 通常 / コンパクト）を作る。
    fn make_settings_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(420.0, 190.0)),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str("設定"));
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
            (0, "通常（ファビコンとタイトル）", !compact, 144.0),
            (1, "コンパクト（ファビコンのみ）", compact, 118.0),
        ];
        for (tag, title, selected, y) in options {
            // 同じ親・同じアクションのラジオボタンは、AppKit が 1 つだけ選べるようにまとめる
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

    /// サイドバーの幅・位置と文字の表示を、アニメーションで切り替える。
    fn animate_sidebar(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(SIDEBAR_ANIMATION_DURATION);
            context.setAllowsImplicitAnimation(true);
            this.refresh_tab_list();
        });
        NSAnimationContext::runAnimationGroup(&changes);
    }

    /// 垂直タブのサイドバーを作る（上に「新しいタブ」、その下にタブの一覧）。
    fn make_sidebar(&self) -> (Retained<NSVisualEffectView>, Retained<NSStackView>) {
        let mtm = self.mtm();
        // ツールバーと同じぼかしにして、ツールバーとひと続きに見せる
        let sidebar = NSVisualEffectView::new(mtm);
        sidebar.setMaterial(NSVisualEffectMaterial::Popover);
        sidebar.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        sidebar.setState(NSVisualEffectState::FollowsWindowActiveState);
        sidebar.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        // 細くするアニメーションの途中で、はみ出した文字がページの上に描かれないようにする
        sidebar.setClipsToBounds(true);

        // 「新しいタブ」（＋ のアイコンと文字。アイコンはタブの行のファビコンと同じ位置）
        let new_tab_icon = unsafe {
            NSButton::buttonWithImage_target_action(
                &symbol_image("plus", "新しいタブ").expect("SF Symbol exists"),
                Some(self),
                Some(sel!(newTab:)),
                mtm,
            )
        };
        new_tab_icon.setBordered(false);
        new_tab_icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        new_tab_icon.setToolTip(Some(&NSString::from_str("新しいタブ")));
        new_tab_icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&new_tab_icon);
        let new_tab = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str("新しいタブ"),
                Some(self),
                Some(sel!(newTab:)),
                mtm,
            )
        };
        new_tab.setBordered(false);
        new_tab.setAlignment(NSTextAlignment::Left);
        new_tab.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        new_tab.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        new_tab.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&new_tab);

        let tab_list = NSStackView::new(mtm);
        tab_list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        tab_list.setAlignment(NSLayoutAttribute::Leading);
        tab_list.setSpacing(2.0);
        tab_list.setTranslatesAutoresizingMaskIntoConstraints(false);

        // タブが多いときはスクロールする。中身は上から詰める
        let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        document.addSubview(&tab_list);
        let _ = self.ivars().tab_list_document.set(document.clone());
        let scroll = NSScrollView::new(mtm);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDocumentView(Some(&document));
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&scroll);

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
                .constraintEqualToAnchor(&sidebar.bottomAnchor()),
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
    fn make_tab_row(&self, tab_list: &NSStackView) -> TabRow {
        let mtm = self.mtm();
        let background: Retained<TabRowView> = unsafe { msg_send![TabRowView::alloc(mtm), init] };
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(ADDRESS_BAR_CORNER_RADIUS);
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

        let close = unsafe {
            NSButton::buttonWithImage_target_action(
                &symbol_image("xmark", "タブを閉じる").expect("SF Symbol exists"),
                Some(self),
                Some(sel!(closeTabRow:)),
                mtm,
            )
        };
        close.setBordered(false);
        close.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        close.setToolTip(Some(&NSString::from_str("タブを閉じる")));
        close.setTranslatesAutoresizingMaskIntoConstraints(false);

        let audio = unsafe {
            NSButton::buttonWithImage_target_action(
                &symbol_image("speaker.wave.2.fill", "タブの音を消す").expect("SF Symbol exists"),
                Some(self),
                Some(sel!(toggleTabMute:)),
                mtm,
            )
        };
        audio.setBordered(false);
        audio.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        audio.setHidden(true);
        audio.setTranslatesAutoresizingMaskIntoConstraints(false);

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
        // 幅が狭くなる（ファビコンだけの表示）とタイトルと閉じるボタンは右にはみ出して隠れる。
        // ファビコンは行の左端から一定の位置なので、細い表示ではちょうど中央に来る
        let layout = [
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 10.0),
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
        TabRow {
            background,
            icon,
            title,
            audio,
            close,
        }
    }

    // --- タブのドラッグ ---

    /// サイドバーの行が押された。そのタブに切り替え、ドラッグに備える。
    fn begin_tab_drag(&self, row: &TabRowView, event: &NSEvent) {
        let index = self
            .ivars()
            .tab_rows
            .borrow()
            .iter()
            .position(|r| std::ptr::eq(&*r.background, row));
        let Some(id) = index.and_then(|i| self.ivars().tabs.borrow().get(i).map(|t| t.id)) else {
            return;
        };
        self.ivars().tab_drag.replace(Some(TabDrag {
            id,
            start_y: event.locationInWindow().y,
            snapshot: None,
            grab_offset: 0.0,
        }));
        self.activate_tab(id);
    }

    /// ドラッグ中。行の写しをカーソルに合わせて動かし、写しの中心にいちばん近い位置へタブを移す。
    /// ほかの行はアニメーションで空いた場所へ詰める。
    fn continue_tab_drag(&self, event: &NSEvent) {
        let (Some(tab_list), Some(document)) = (
            self.ivars().tab_list.get(),
            self.ivars().tab_list_document.get(),
        ) else {
            return;
        };
        // タブが多くてスクロールするときは、端に寄せると自動でスクロールする
        document.autoscroll(event);
        let point = document.convertPoint_fromView(event.locationInWindow(), None);

        let mut drag = self.ivars().tab_drag.borrow_mut();
        let Some(drag) = drag.as_mut() else {
            return;
        };
        let Some(from) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .position(|t| t.id == drag.id)
        else {
            return;
        };
        // 行は tabs と同じ数だけある約束だが、ずれていても panic しないように get で引く
        let row_frame = |index: usize| {
            let rows = self.ivars().tab_rows.borrow();
            let row = &rows.get(index)?.background;
            Some(row.convertRect_toView(row.bounds(), Some(document)))
        };

        if drag.snapshot.is_none() {
            if (event.locationInWindow().y - drag.start_y).abs() < TAB_DRAG_THRESHOLD {
                return;
            }
            // 動き始めた。行の見た目を写して浮かせ、元の行は空けておく
            let Some(frame) = row_frame(from) else {
                return;
            };
            let rows = self.ivars().tab_rows.borrow();
            let Some(row) = rows.get(from).map(|r| &r.background) else {
                return;
            };
            let bounds = row.bounds();
            let Some(bitmap) = row.bitmapImageRepForCachingDisplayInRect(bounds) else {
                return;
            };
            row.cacheDisplayInRect_toBitmapImageRep(bounds, &bitmap);
            let image = NSImage::initWithSize(NSImage::alloc(), bounds.size);
            image.addRepresentation(&bitmap);
            let snapshot = NSImageView::imageViewWithImage(&image, self.mtm());
            snapshot.setFrame(frame);
            document.addSubview(&snapshot);
            row.setAlphaValue(0.0);
            drag.grab_offset = point.y - frame.origin.y;
            drag.snapshot = Some(snapshot);
        }
        let Some(snapshot) = &drag.snapshot else {
            return;
        };

        // 写しをカーソルについて動かす（一覧の上端と下端の間に収める）
        let count = self.ivars().tabs.borrow().len();
        let (Some(first), Some(last)) = (row_frame(0), count.checked_sub(1).and_then(row_frame))
        else {
            return;
        };
        // clamp は下限が上限を超えると panic するので max / min で収める
        let y = (point.y - drag.grab_offset)
            .max(first.origin.y)
            .min(last.origin.y);
        snapshot.setFrameOrigin(NSPoint::new(first.origin.x, y));

        // 写しの中心にいちばん近い行の位置へ移す
        let center = y + first.size.height / 2.0;
        let to = (0..count)
            .min_by(|a, b| {
                let distance = |i: usize| {
                    row_frame(i).map_or(f64::INFINITY, |frame| {
                        (frame.origin.y + frame.size.height / 2.0 - center).abs()
                    })
                };
                distance(*a).total_cmp(&distance(*b))
            })
            .unwrap_or(from);
        if to == from {
            return;
        }
        // タブと行を一緒に動かす（行は tabs と同じ順に並べる約束）
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let tab = tabs.remove(from);
            tabs.insert(to, tab);
            let mut rows = self.ivars().tab_rows.borrow_mut();
            let row = rows.remove(from);
            tab_list.removeArrangedSubview(&row.background);
            tab_list.insertArrangedSubview_atIndex(&row.background, to as isize);
            rows.insert(to, row);
        }
        let tab_list_for_animation = tab_list.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(TAB_MOVE_ANIMATION_DURATION);
            context.setAllowsImplicitAnimation(true);
            tab_list_for_animation.layoutSubtreeIfNeeded();
        });
        NSAnimationContext::runAnimationGroup(&changes);
    }

    /// ドラッグを終えた。写しを行の位置へ戻してから消す。
    fn end_tab_drag(&self) {
        let Some(drag) = self.ivars().tab_drag.replace(None) else {
            return;
        };
        let (Some(snapshot), Some(document)) =
            (drag.snapshot, self.ivars().tab_list_document.get())
        else {
            return;
        };
        let Some(index) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .position(|t| t.id == drag.id)
        else {
            snapshot.removeFromSuperview();
            return;
        };
        let Some(row) = self
            .ivars()
            .tab_rows
            .borrow()
            .get(index)
            .map(|r| r.background.clone())
        else {
            snapshot.removeFromSuperview();
            return;
        };
        let target = row.convertRect_toView(row.bounds(), Some(document));
        let snapshot_for_animation = snapshot.clone();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(TAB_MOVE_ANIMATION_DURATION);
            context.setAllowsImplicitAnimation(true);
            snapshot_for_animation.setFrame(target);
        });
        let completion = RcBlock::new(move || {
            snapshot.removeFromSuperview();
            row.setAlphaValue(1.0);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
        // 並べ替えた順で保存する
        self.save_session();
    }

    // --- ファビコン ---

    /// 読み込みが終わったページのファビコンを取得して、サイドバーに出す。
    fn fetch_favicon(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        let this = self.retain();
        let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit はメインスレッドで、文字列（または nil）を渡して呼ぶ。
            let Some(result) = (unsafe { result.as_ref() }) else {
                return;
            };
            let Some(href) = result.downcast_ref::<NSString>() else {
                return;
            };
            this.download_favicon(id, href);
        });
        unsafe {
            web_view.evaluateJavaScript_completionHandler(
                &NSString::from_str(FAVICON_SCRIPT),
                Some(&handler),
            );
        }
    }

    fn download_favicon(&self, id: TabId, href: &NSString) {
        let Some(url) = NSURL::URLWithString(href) else {
            return;
        };
        let session = self.ivars().favicon_session.get_or_init(|| unsafe {
            // Cookie などを残さないセッション。完了処理はメインキューで呼ばれる
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
                None,
                Some(&NSOperationQueue::mainQueue()),
            )
        });
        let this = self.retain();
        let handler = RcBlock::new(
            move |data: *mut NSData, _response: *mut NSURLResponse, _error: *mut NSError| {
                // SAFETY: メインキューで呼ばれ、data は nil か NSData。
                let Some(data) = (unsafe { data.as_ref() }) else {
                    return;
                };
                let Some(image) = NSImage::initWithData(NSImage::alloc(), data) else {
                    return;
                };
                image.setSize(NSSize::new(FAVICON_SIZE, FAVICON_SIZE));
                let app = &this;
                if let Some(tab) = app
                    .ivars()
                    .tabs
                    .borrow_mut()
                    .iter_mut()
                    .find(|t| t.id == id)
                {
                    tab.favicon = Some(image);
                }
                app.refresh_tab_list();
            },
        );
        let task = unsafe { session.dataTaskWithURL_completionHandler(&url, &handler) };
        task.resume();
    }

    fn select_address_bar(&self) {
        if let Some(field) = self.ivars().address_bar.get() {
            // SAFETY: メインスレッドから、ウィンドウに追加済みのテキストフィールドに対して呼ぶ。
            unsafe { field.selectText(None) };
        }
    }

    // --- タブ ---

    /// 何も読み込まない新しいタブを前面に開く。
    fn open_blank_tab(&self) {
        if let Some(configuration) = self.ivars().configuration.get().cloned() {
            self.add_tab(&configuration, None);
        }
    }

    /// タブを追加して前面に出す。`url` が `None` なら何も読み込まない（ページ側から開かれたタブや新規タブ）。
    fn add_tab(
        &self,
        configuration: &WKWebViewConfiguration,
        url: Option<&Url>,
    ) -> Retained<WKWebView> {
        self.insert_tab(configuration, url, None, true).1
    }

    /// 右クリックメニューの、新規ウインドウで開く項目を作り替える。
    /// WebKit の既定ではどれも createWebView（noctis ではタブ）になり、項目名と動きが合わないため
    fn adjust_context_menu(&self, menu: &NSMenu, element: &AnyObject) {
        let hit_test: Option<Retained<AnyObject>> = unsafe { msg_send![element, hitTestResult] };
        let url_of = |key: &str| -> Option<Retained<NSURL>> {
            let hit_test = hit_test.as_ref()?;
            let value: Option<Retained<AnyObject>> =
                unsafe { msg_send![&**hit_test, valueForKey: &*NSString::from_str(key)] };
            value?.downcast::<NSURL>().ok()
        };
        let link = url_of("absoluteLinkURL");
        let image = url_of("absoluteImageURL");
        let mtm = self.mtm();
        let items = menu.itemArray();
        for item in items.iter() {
            let identifier = objc2_app_kit::NSUserInterfaceItemIdentification::identifier(&*item)
                .map(|i| i.to_string())
                .unwrap_or_default();
            if identifier == "WKMenuItemIdentifierOpenLinkInNewWindow"
                && let Some(link) = &link
            {
                let tab_item = context_menu_item(
                    mtm,
                    "リンクを新しいタブで開く",
                    sel!(openURLInNewTab:),
                    self,
                    link,
                );
                tab_item.setImage(symbol_image(NEW_TAB_SYMBOL, "新しいタブ").as_deref());
                let index = menu.indexOfItem(&item);
                menu.insertItem_atIndex(&tab_item, index);
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(openURLInNewWindow:)));
                }
                unsafe { item.setRepresentedObject(Some(link)) };
            } else if identifier == "WKMenuItemIdentifierOpenImageInNewWindow"
                && let Some(image) = &image
            {
                item.setTitle(&NSString::from_str("画像を新しいタブで開く"));
                item.setImage(symbol_image(NEW_TAB_SYMBOL, "新しいタブ").as_deref());
                unsafe {
                    item.setTarget(Some(self));
                    item.setAction(Some(sel!(openURLInNewTab:)));
                }
                unsafe { item.setRepresentedObject(Some(image)) };
            }
        }
    }

    /// 表示中のタブのすぐ後ろに空のタブを追加する（リンクから開くタブ）
    fn insert_tab_after_active(
        &self,
        configuration: &WKWebViewConfiguration,
        activate: bool,
    ) -> Retained<WKWebView> {
        let active_index = self.ivars().active_tab.get().and_then(|active| {
            self.ivars()
                .tabs
                .borrow()
                .iter()
                .position(|t| t.id == active)
        });
        let (id, web_view) = self.insert_tab(configuration, None, None, false);
        if let Some(index) = active_index {
            let mut tabs = self.ivars().tabs.borrow_mut();
            if let Some(tab) = tabs.pop() {
                let index = (index + 1).min(tabs.len());
                tabs.insert(index, tab);
            }
        }
        if activate {
            self.activate_tab(id);
        } else {
            self.refresh_tab_list();
            self.save_session();
        }
        web_view
    }

    /// タブを末尾に追加する。`pending` があれば、初めて表示するときにそのページを読み込む。
    fn insert_tab(
        &self,
        configuration: &WKWebViewConfiguration,
        url: Option<&Url>,
        pending: Option<session::SavedTab>,
        activate: bool,
    ) -> (TabId, Retained<WKWebView>) {
        let mtm = self.mtm();
        let container = self.ivars().container.get().expect("window is open");
        let web_view = unsafe {
            WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                container.bounds(),
                configuration,
            )
        };
        web_view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            // 2 本指スワイプで戻る / 進む、ピンチで拡大
            web_view.setAllowsBackForwardNavigationGestures(true);
            web_view.setAllowsMagnification(true);
            // Safari の「開発」メニューや showWebInspector から検査できるようにする
            web_view.setInspectable(true);
            notifications::install(&web_view);
            for key in OBSERVED_KEYS {
                web_view.addObserver_forKeyPath_options_context(
                    self,
                    &NSString::from_str(key),
                    NSKeyValueObservingOptions::New,
                    std::ptr::null_mut(),
                );
            }
        }
        web_view.setHidden(true);
        container.addSubview(&web_view);
        if let Some(window) = self.ivars().window.get()
            && let Some(root) = window.contentView()
        {
            let top = (root.bounds().size.height - window.contentLayoutRect().size.height).max(0.0);
            set_obscured_top_inset(&web_view, top);
        }

        let id = self.ivars().next_tab_id.get() + 1;
        self.ivars().next_tab_id.set(id);
        self.ivars().tabs.borrow_mut().push(Tab {
            id,
            web_view: web_view.clone(),
            favicon: None,
            pending,
        });
        if let Some(url) = url {
            load(&web_view, url);
        }
        if activate {
            self.activate_tab(id);
        } else {
            self.refresh_tab_list();
        }
        (id, web_view)
    }

    fn close_tab_by_id(&self, id: TabId) {
        let (index, tab) = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(index) = tabs.iter().position(|t| t.id == id) else {
                return;
            };
            (index, tabs.remove(index))
        };
        if let Some(saved) = snapshot_tab(&tab) {
            let mut closed = self.ivars().closed_tabs.borrow_mut();
            closed.push((index, saved));
            // 古いものから捨てる
            if closed.len() > MAX_CLOSED_TABS {
                closed.remove(0);
            }
        }
        self.detach_web_view(&tab.web_view);

        if self.ivars().active_tab.get() == Some(id) {
            self.ivars().active_tab.set(None);
            let next = {
                let tabs = self.ivars().tabs.borrow();
                tabs.get(index)
                    .or_else(|| tabs.get(index.wrapping_sub(1)))
                    .map(|t| t.id)
            };
            if let Some(next) = next {
                self.activate_tab(next);
            }
        }
        self.refresh_tab_list();
        self.save_session();

        // 最後のタブを閉じたらウィンドウを閉じる（アプリも終了する）
        if self.ivars().tabs.borrow().is_empty()
            && let Some(window) = self.ivars().window.get()
        {
            window.performClose(None);
        }
    }

    fn activate_tab(&self, id: TabId) {
        // 検索はタブごとなので、切り替えたら閉じる
        if let Some(find_bar) = self.ivars().find_bar.get() {
            find_bar.view.setHidden(true);
        }
        self.hide_suggestions();
        // 復元したまま読み込んでいないタブなら、ここで読み込む
        let pending = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
            .and_then(|t| t.pending.take().map(|p| (t.web_view.clone(), p)));
        if let Some((web_view, pending)) = pending {
            match &pending.state {
                Some(state) => unsafe { web_view.setInteractionState(Some(state)) },
                None => {
                    if let Ok(url) = Url::parse(&pending.url) {
                        load(&web_view, &url);
                    }
                }
            }
        }
        let mut active = None;
        for tab in self.ivars().tabs.borrow().iter() {
            let is_active = tab.id == id;
            tab.web_view.setHidden(!is_active);
            if is_active {
                active = Some(tab.web_view.clone());
            }
        }
        let Some(web_view) = active else { return };
        self.ivars().active_tab.set(Some(id));
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&web_view));
        }
        self.refresh_tab_list();
        // タブを切り替えたら、入力中でもアドレスバーをそのタブの URL にする
        self.refresh_active_tab_info(true);
        self.save_session();
    }

    fn activate_tab_at(&self, index: isize) {
        let id = usize::try_from(index)
            .ok()
            .and_then(|i| self.ivars().tabs.borrow().get(i).map(|t| t.id));
        if let Some(id) = id {
            self.activate_tab(id);
        }
    }

    fn activate_relative_tab(&self, offset: isize) {
        let (current, count) = {
            let tabs = self.ivars().tabs.borrow();
            let current = self
                .ivars()
                .active_tab
                .get()
                .and_then(|id| tabs.iter().position(|t| t.id == id));
            (current, tabs.len() as isize)
        };
        if let Some(current) = current
            && count > 0
        {
            self.activate_tab_at((current as isize + offset).rem_euclid(count));
        }
    }

    fn tab_of(&self, web_view: &WKWebView) -> Option<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| std::ptr::eq(&*t.web_view, web_view))
            .map(|t| t.id)
    }

    fn active_web_view(&self) -> Option<Retained<WKWebView>> {
        let active = self.ivars().active_tab.get()?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == active)
            .map(|t| t.web_view.clone())
    }

    /// サイドバーのタブの一覧を、タブの並び・タイトル・表示中のタブに合わせて更新する。
    fn refresh_tab_list(&self) {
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
        for (tab, row) in tabs.iter().zip(rows.iter()) {
            let label = match &tab.pending {
                Some(pending) if !pending.title.is_empty() => pending.title.clone(),
                Some(pending) => pending.url.clone(),
                None => tab_label(&tab.web_view),
            };
            let label = NSString::from_str(&label);
            let is_active = active == Some(tab.id);
            row.title.setStringValue(&label);
            row.background.setToolTip(Some(&label));
            row.close.setTag(tab.id as isize);
            match &tab.favicon {
                Some(image) => row.icon.setImage(Some(image)),
                None => row.icon.setImage(Some(&default_favicon())),
            }
            row.title.setAlphaValue(text_alpha);
            row.close.setAlphaValue(text_alpha);
            // 音が鳴っているか、ミュートしたタブだけにスピーカーを出す
            let muted = is_muted(&tab.web_view);
            let playing = tab.pending.is_none() && is_playing_audio(&tab.web_view);
            row.audio.setHidden(!(muted || playing));
            row.audio.setAlphaValue(text_alpha);
            row.audio.setTag(tab.id as isize);
            let (symbol, label) = if muted {
                ("speaker.slash.fill", "タブの音を出す")
            } else {
                ("speaker.wave.2.fill", "タブの音を消す")
            };
            row.audio.setImage(symbol_image(symbol, label).as_deref());
            row.audio.setToolTip(Some(&NSString::from_str(label)));
            // 閉じるボタンは表示中のタブだけに出す
            row.close.setHidden(!is_active);
            let fill = if is_active {
                NSColor::labelColor().colorWithAlphaComponent(ADDRESS_BAR_FILL_ALPHA)
            } else {
                NSColor::clearColor()
            };
            row.background.setFillColor(&fill);
        }
    }

    /// 表示中のタブの URL とタイトルをアドレスバーとウィンドウタイトルに反映する。
    /// `force` が false のときは、入力中のアドレスバーを上書きしない。
    fn refresh_active_tab_info(&self, force: bool) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let title = unsafe { web_view.title() }
            .map(|t| t.to_string())
            .filter(|t| !t.is_empty());
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(title.as_deref().unwrap_or("noctis")));
        }
        if let Some(address_bar) = self.ivars().address_bar.get()
            && (force || address_bar.currentEditor().is_none())
        {
            let url = unsafe { web_view.URL() }
                .and_then(|u| u.absoluteString())
                .map(|s| s.to_string())
                .filter(|s| s != "about:blank")
                .unwrap_or_default();
            address_bar.setStringValue(&NSString::from_str(&url));
        }
        self.refresh_bookmark_button();
        self.refresh_security_button();
    }

    fn show_error_page(&self, web_view: &WKWebView, error: &NSError) {
        if let Some(navigation) = show_error_page(web_view, error) {
            let mut pages = self.ivars().error_pages.borrow_mut();
            // 読み込みが終わらなかったものが溜まらないようにする
            if pages.len() >= 16 {
                pages.remove(0);
            }
            pages.push(navigation);
        }
    }

    fn is_address_bar(&self, control: &NSControl) -> bool {
        self.ivars()
            .address_bar
            .get()
            .is_some_and(|a| std::ptr::eq(&***a as *const NSControl, control))
    }

    /// アドレスバーの入力中のキー操作。↑↓ で候補を選び、esc で候補を閉じる。処理したら true
    fn address_bar_command(&self, text_view: &NSTextView, command: Sel) -> bool {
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
    fn update_suggestions(&self) {
        let (Some(window), Some(address_bar), Some(anchor)) = (
            self.ivars().window.get(),
            self.ivars().address_bar.get(),
            self.ivars().address_box.get(),
        ) else {
            return;
        };
        let typed = address_bar
            .currentEditor()
            .map(|editor| editor.string().to_string())
            .unwrap_or_else(|| address_bar.stringValue().to_string());
        let items = if typed.trim().is_empty() {
            Vec::new()
        } else {
            library::with_storage(|s| s.suggestions(&typed, suggestions::LIMIT))
                .and_then(Result::ok)
                .unwrap_or_default()
        };
        let popup = self
            .ivars()
            .suggestions
            .get_or_init(|| suggestions::SuggestionsPopup::new(self.mtm()));
        popup.show(window, anchor, &typed, items);
    }

    fn hide_suggestions(&self) {
        if let Some(popup) = self.ivars().suggestions.get() {
            popup.hide();
        }
    }

    /// 候補をクリックした。表示中のタブで開く
    pub fn suggestion_clicked(&self, index: usize) {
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

    /// 表示中のページの URL とタイトル（何も開いていなければ None）
    fn current_page(&self) -> Option<(String, String)> {
        let web_view = self.active_web_view()?;
        let url = unsafe { web_view.URL() }?.absoluteString()?.to_string();
        let title = unsafe { web_view.title() }
            .map(|t| t.to_string())
            .unwrap_or_default();
        Some((url, title))
    }

    /// アドレスバーの鍵を、表示中のページの接続の安全性に合わせる
    fn refresh_security_button(&self) {
        let Some((button, leading_plain, leading_with_icon)) = self.ivars().security_button.get()
        else {
            return;
        };
        let symbol = self
            .active_web_view()
            .and_then(|web_view| security::symbol(security::state(&web_view)));
        match symbol {
            Some((name, label)) => {
                button.setImage(symbol_image(name, label).as_deref());
                button.setToolTip(Some(&NSString::from_str(label)));
                button.setHidden(false);
                leading_plain.setActive(false);
                leading_with_icon.setActive(true);
            }
            None => {
                button.setHidden(true);
                leading_with_icon.setActive(false);
                leading_plain.setActive(true);
            }
        }
    }

    /// アドレスバーの星を、表示中のページがブックマークにあるかに合わせる
    pub fn refresh_bookmark_button(&self) {
        let Some(button) = self.ivars().bookmark_button.get() else {
            return;
        };
        let url = self
            .current_page()
            .map(|(url, _)| url)
            .filter(|url| library::is_bookmarkable(url));
        let Some(url) = url else {
            button.setHidden(true);
            return;
        };
        let bookmarked = library::is_bookmarked(&url);
        let (symbol, label) = if bookmarked {
            ("star.fill", "ブックマークから削除")
        } else {
            ("star", "ブックマークに追加")
        };
        button.setImage(symbol_image(symbol, label).as_deref());
        button.setToolTip(Some(&NSString::from_str(label)));
        let tint = if bookmarked {
            NSColor::systemYellowColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        button.setContentTintColor(Some(&tint));
        button.setHidden(false);
    }

    /// メニューバーの「ブックマーク」メニューを開く前に、ブックマークを並べ直す
    fn rebuild_bookmarks_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        while menu.numberOfItems() > BOOKMARKS_MENU_FIXED_ITEMS {
            menu.removeItemAtIndex(BOOKMARKS_MENU_FIXED_ITEMS);
        }
        if let Some(toggle) = menu.itemAtIndex(0) {
            let bookmarked = self
                .current_page()
                .is_some_and(|(url, _)| library::is_bookmarked(&url));
            toggle.setTitle(&NSString::from_str(if bookmarked {
                "このページをブックマークから削除"
            } else {
                "このページをブックマークに追加"
            }));
        }
        let bookmarks = library::bookmarks();
        if bookmarks.is_empty() {
            let empty = NSMenuItem::new(mtm);
            empty.setTitle(&NSString::from_str("ブックマークはありません"));
            empty.setEnabled(false);
            menu.addItem(&empty);
            return;
        }
        for bookmark in bookmarks.into_iter().take(BOOKMARKS_MENU_LIMIT) {
            let title = if bookmark.title.is_empty() {
                bookmark.url.clone()
            } else {
                bookmark.title.clone()
            };
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&title),
                    Some(sel!(openBookmark:)),
                    &NSString::new(),
                )
            };
            unsafe {
                item.setTarget(Some(self));
                item.setRepresentedObject(Some(&NSString::from_str(&bookmark.url)));
            }
            item.setToolTip(Some(&NSString::from_str(&bookmark.url)));
            item.setImage(Some(&default_favicon()));
            menu.addItem(&item);
        }
    }

    fn step_zoom(&self, direction: isize) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let current = unsafe { web_view.pageZoom() };
        let next = if direction > 0 {
            ZOOM_LEVELS.iter().copied().find(|z| *z > current + 0.001)
        } else {
            ZOOM_LEVELS
                .iter()
                .rev()
                .copied()
                .find(|z| *z < current - 0.001)
        };
        if let Some(zoom) = next {
            unsafe { web_view.setPageZoom(zoom) };
        }
        self.refresh_zoom_label();
    }
}

fn toolbar_identifiers() -> Retained<NSArray<NSString>> {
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

/// ファビコンがないときのアイコン。
fn default_favicon() -> Retained<NSImage> {
    symbol_image("globe", "Web ページ").expect("SF Symbol exists")
}

/// `_WKMediaMutedState` の、音を消している状態
const MEDIA_AUDIO_MUTED: usize = 1 << 0;

/// ページの音が鳴っているか（非公開のプロパティ `_isPlayingAudio`）
fn is_playing_audio(web_view: &WKWebView) -> bool {
    unsafe { msg_send![web_view, _isPlayingAudio] }
}

/// ページの音を消しているか（非公開のプロパティ `_mediaMutedState`）
fn is_muted(web_view: &WKWebView) -> bool {
    let state: usize = unsafe { msg_send![web_view, _mediaMutedState] };
    state & MEDIA_AUDIO_MUTED != 0
}

/// ページの音を消す / 出す（非公開のメソッド `_setPageMuted:`。カメラなどの状態は変えない）
fn set_muted(web_view: &WKWebView, muted: bool) {
    let state: usize = unsafe { msg_send![web_view, _mediaMutedState] };
    let state = if muted {
        state | MEDIA_AUDIO_MUTED
    } else {
        state & !MEDIA_AUDIO_MUTED
    };
    unsafe {
        let _: () = msg_send![web_view, _setPageMuted: state];
    }
}

/// 右クリックメニューの「新しいタブで開く」のアイコン
const NEW_TAB_SYMBOL: &str = "plus.square.on.square";

/// 右クリックメニューに足す項目（`url` を representedObject に持つ）
fn context_menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Sel,
    target: &AnyObject,
    url: &NSURL,
) -> Retained<NSMenuItem> {
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::new(),
        )
    };
    unsafe { item.setTarget(Some(target)) };
    unsafe { item.setRepresentedObject(Some(url)) };
    item
}

/// SF Symbols の画像。
fn symbol_image(name: &str, description: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        Some(&NSString::from_str(description)),
    )
}

/// Web ビューの設定。`private` なら Cookie などを保存しない（プライベートウィンドウ）
fn make_configuration(mtm: MainThreadMarker, private: bool) -> Retained<WKWebViewConfiguration> {
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        // NOCTIS_TEMPORARY_PROFILE=1 なら Cookie などを保存しない一時プロファイル
        let store = if private || std::env::var_os("NOCTIS_TEMPORARY_PROFILE").is_some() {
            WKWebsiteDataStore::nonPersistentDataStore(mtm)
        } else {
            WKWebsiteDataStore::defaultDataStore(mtm)
        };
        configuration.setWebsiteDataStore(&store);
        // Web インスペクタを開くのに必要（非公開の設定項目。show_inspector を参照）
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("developerExtrasEnabled"),
        );
        // getUserMedia（カメラ・マイク）を使えるようにする（非公開の設定項目。WKWebView では既定で無効）
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("mediaDevicesEnabled"),
        );
        // 動画などの全画面表示（Fullscreen API）。WKWebView では既定で無効
        configuration
            .preferences()
            .setElementFullscreenEnabled(true);
        // 既定の UA には Safari の識別子が付かず、簡易版のページを返すサイトがあるため付ける
        configuration.setApplicationNameForUserAgent(Some(&NSString::from_str(&format!(
            "Version/{} Safari/605.1.15",
            safari_version()
        ))));
        configuration
    }
}

/// インストールされている Safari のバージョン（UA に使う）。
fn safari_version() -> String {
    NSBundle::bundleWithPath(&NSString::from_str("/Applications/Safari.app"))
        .and_then(|bundle| {
            bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))
        })
        .and_then(|value| value.downcast::<NSString>().ok())
        .map(|v| v.to_string())
        .unwrap_or_else(|| "18.0".to_owned())
}

fn load(web_view: &WKWebView, url: &Url) {
    if let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) {
        let request = NSURLRequest::requestWithURL(&ns_url);
        unsafe { web_view.loadRequest(&request) };
    }
}

/// タブバーに出す名前。
fn tab_label(web_view: &WKWebView) -> String {
    if let Some(title) = unsafe { web_view.title() }.map(|t| t.to_string())
        && !title.is_empty()
    {
        return title;
    }
    unsafe { web_view.URL() }
        .and_then(|u| u.host())
        .map(|h| h.to_string())
        .unwrap_or_else(|| "新しいタブ".to_owned())
}

/// タブを保存できる形にする。何も開いていないタブは None
fn snapshot_tab(tab: &Tab) -> Option<session::SavedTab> {
    if let Some(pending) = &tab.pending {
        return Some(session::SavedTab {
            url: pending.url.clone(),
            title: pending.title.clone(),
            state: pending.state.clone(),
        });
    }
    let url = unsafe { tab.web_view.URL() }
        .and_then(|u| u.absoluteString())
        .map(|u| u.to_string())
        .unwrap_or_default();
    if url.is_empty() || url == "about:blank" {
        return None;
    }
    Some(session::SavedTab {
        url,
        title: unsafe { tab.web_view.title() }
            .map(|t| t.to_string())
            .unwrap_or_default(),
        state: unsafe { tab.web_view.interactionState() }.and_then(|s| s.downcast::<NSData>().ok()),
    })
}

/// 起動時の引数で渡された URL。`-キー 値` の組（NSUserDefaults の設定の上書き）は飛ばす
fn location_argument() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg.starts_with('-') {
            args.next();
            continue;
        }
        return Some(arg);
    }
    None
}

/// ページを PDF に書き出す。印刷の仕組み（印刷用の CSS が効く）で用紙の大きさに区切る
fn write_pdf(web_view: &WKWebView, window: &NSWindow, url: &NSURL) {
    let info = NSPrintInfo::sharedPrintInfo();
    // 共有の設定を変えないように複製する
    let info: Retained<NSPrintInfo> = unsafe { msg_send![&*info, copy] };
    info.setJobDisposition(unsafe { NSPrintSaveJob });
    unsafe {
        info.dictionary()
            .setObject_forKey(url, ProtocolObject::from_ref(NSPrintJobSavingURL));
    }
    // 横は用紙の幅に合わせて縮め、縦は複数ページに分ける
    info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
    info.setHorizontallyCentered(false);
    info.setVerticallyCentered(false);
    let operation = unsafe { web_view.printOperationWithPrintInfo(&info) };
    operation.setShowsPrintPanel(false);
    operation.setShowsProgressPanel(true);
    // WKWebView の印刷用のビューは大きさが 0 のままだと何も描かれない
    if let Some(view) = operation.view() {
        view.setFrame(web_view.bounds());
    }
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
}

/// PDF のファイル名に使えるようにしたページのタイトル
fn pdf_file_stem(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if c == '/' || c == ':' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim().trim_start_matches('.');
    // 長すぎる名前は保存できないので切り詰める
    let stem: String = stem.chars().take(120).collect();
    if stem.is_empty() {
        "ページ".to_owned()
    } else {
        stem
    }
}

/// ⌘ クリック・中クリックでリンクを開くとき、新しいタブを前面に出すか（⇧ も押していれば出す）。
/// それ以外の操作なら None
fn link_new_tab_disposition(action: &WKNavigationAction) -> Option<bool> {
    if unsafe { action.navigationType() } != WKNavigationType::LinkActivated {
        return None;
    }
    let flags = unsafe { action.modifierFlags() };
    // buttonNumber: 0 が左、1 が右、2 が中ボタン
    let middle = unsafe { action.buttonNumber() } == 2;
    if !(flags.contains(NSEventModifierFlags::Command) || middle) {
        return None;
    }
    Some(flags.contains(NSEventModifierFlags::Shift))
}

fn permission_decision(granted: bool) -> WKPermissionDecision {
    if granted {
        WKPermissionDecision::Grant
    } else {
        WKPermissionDecision::Deny
    }
}

/// Content-Disposition: attachment で送られてきた（ダウンロードとして保存すべき）応答か
fn is_attachment(response: &NSURLResponse) -> bool {
    let Ok(http) = response
        .retain()
        .downcast::<objc2_foundation::NSHTTPURLResponse>()
    else {
        return false;
    };
    http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition"))
        .is_some_and(|value| {
            value
                .to_string()
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("attachment")
        })
}

/// 読み込みに失敗したときの簡易エラーページ。エラーページを読み込んだらその読み込みを返す
fn show_error_page(web_view: &WKWebView, error: &NSError) -> Option<Retained<WKNavigation>> {
    // 利用者やページによる中断（NSURLErrorCancelled）、ダウンロードへの切り替え（WebKitErrorFrameLoadInterruptedByPolicyChange）は除く
    let code = error.code();
    if code == -999 || code == 102 {
        return None;
    }
    let failing_url = error
        .userInfo()
        .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
        .and_then(|value| value.downcast::<NSURL>().ok());
    // 証明書のエラーは、理由と「それでも表示する」を出す
    if let Some(html) = security::certificate_error_page(web_view, error) {
        return unsafe {
            web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref())
        };
    }
    let description = escape_html(&error.localizedDescription().to_string());
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>ページを開けません</title>\
         <style>body{{font:15px -apple-system,sans-serif;color:#555;max-width:560px;margin:15vh auto;padding:0 24px}}\
         h1{{font-size:22px;color:#222}}@media(prefers-color-scheme:dark){{body{{background:#1e1e1e;color:#aaa}}h1{{color:#eee}}}}</style>\
         <h1>ページを開けません</h1><p>{description}</p>"
    );
    unsafe { web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref()) }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// ページ上端の `top` pt がツールバーの下に隠れていることを WKWebView に伝える。
/// 先頭は隠れずに表示され、スクロールするとツールバーの下に潜る。
///
/// macOS 26 以降は公開 API、それより前は非公開 API（`_setObscuredInsets:`）を使う。
fn set_obscured_top_inset(web_view: &WKWebView, top: f64) {
    let insets = NSEdgeInsets {
        top,
        left: 0.0,
        bottom: 0.0,
        right: 0.0,
    };
    unsafe {
        let public: bool = msg_send![web_view, respondsToSelector: sel!(setObscuredContentInsets:)];
        if public {
            web_view.setObscuredContentInsets(insets);
            return;
        }
        let private: bool = msg_send![web_view, respondsToSelector: sel!(_setObscuredInsets:)];
        if private {
            let _: () = msg_send![web_view, _setObscuredInsets: insets];
        }
    }
}

/// Web インスペクタを noctis の中に開く（非公開 API `_inspector`）。
///
/// 非公開 API のため Mac App Store には出せず、OS の更新で使えなくなる可能性がある。
/// 使えない場合は何もしない（Safari の「開発」メニューからは引き続き検査できる）。
fn show_inspector(web_view: &WKWebView) {
    unsafe {
        let responds: bool = msg_send![web_view, respondsToSelector: sel!(_inspector)];
        if !responds {
            return;
        }
        let inspector: *mut AnyObject = msg_send![web_view, _inspector];
        let Some(inspector) = inspector.as_ref() else {
            return;
        };
        let responds: bool = msg_send![inspector, respondsToSelector: sel!(show)];
        if responds {
            let _: () = msg_send![inspector, show];
        }
    }
}

/// いちばん手前のブラウザのウィンドウ（履歴や設定のウィンドウが手前にあっても、その後ろのもの）
fn front_controller() -> Option<Retained<WindowController>> {
    let controllers = all_controllers();
    let mtm = MainThreadMarker::new()?;
    for window in NSApplication::sharedApplication(mtm)
        .orderedWindows()
        .iter()
    {
        if let Some(controller) = controllers.iter().find(|c| {
            c.ivars()
                .window
                .get()
                .is_some_and(|w| std::ptr::eq(&**w, &*window))
        }) {
            return Some(controller.clone());
        }
    }
    controllers.last().cloned()
}

/// `window` を受け持つブラウザのウィンドウ
fn controller_for_window(window: &NSWindow) -> Option<Retained<WindowController>> {
    all_controllers().into_iter().find(|c| {
        c.ivars()
            .window
            .get()
            .is_some_and(|w| std::ptr::eq(&**w, window))
    })
}

/// `view` を載せているブラウザのウィンドウ
fn controller_for_view(view: &NSView) -> Option<Retained<WindowController>> {
    controller_for_window(&*view.window()?)
}

fn all_controllers() -> Vec<Retained<WindowController>> {
    CONTROLLERS.with(|c| c.borrow().clone())
}

/// 全ウィンドウで共有する Web ビューの設定
fn shared_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    CONFIGURATION.with(|c| c.get_or_init(|| make_configuration(mtm, false)).clone())
}

/// 新しいブラウザのウィンドウを開く。`saved` があればそのタブを復元し、`url` があれば新しいタブで開く。
/// どちらもなければホームを開く
/// `private` ならプライベートウィンドウ（Cookie などを保存せず、履歴にもタブの保存にも残さない）
fn open_browser_window(
    mtm: MainThreadMarker,
    saved: Option<session::SavedWindow>,
    url: Option<Url>,
    private: bool,
) -> Retained<WindowController> {
    let controller = WindowController::new(mtm);
    controller.ivars().private.set(private);
    CONTROLLERS.with(|c| c.borrow_mut().push(controller.clone()));
    controller.open_window(saved, url);
    controller
}

/// 全ウィンドウのタブを保存する（次に起動したときに復元する）。終了中は保存し直さない
fn save_all_sessions() {
    if TERMINATING.with(Cell::get) {
        return;
    }
    let windows: Vec<session::SavedWindow> = all_controllers()
        .iter()
        .filter_map(|c| c.saved_window())
        .collect();
    session::save(&windows);
}

fn build_main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    fn item(
        mtm: MainThreadMarker,
        title: &str,
        action: Option<Sel>,
        key: &str,
    ) -> Retained<NSMenuItem> {
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                action,
                &NSString::from_str(key),
            )
        }
    }

    fn with_modifiers(
        item: Retained<NSMenuItem>,
        mask: NSEventModifierFlags,
    ) -> Retained<NSMenuItem> {
        item.setKeyEquivalentModifierMask(mask);
        item
    }

    fn submenu(
        mtm: MainThreadMarker,
        title: &str,
        items: &[Retained<NSMenuItem>],
    ) -> Retained<NSMenuItem> {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for i in items {
            menu.addItem(i);
        }
        let holder = item(mtm, title, None, "");
        holder.setSubmenu(Some(&menu));
        holder
    }

    let command_shift = NSEventModifierFlags::Command | NSEventModifierFlags::Shift;
    let command_option = NSEventModifierFlags::Command | NSEventModifierFlags::Option;

    let main = NSMenu::new(mtm);
    main.addItem(&submenu(
        mtm,
        "noctis",
        &[
            item(mtm, "noctis を隠す", Some(sel!(hide:)), "h"),
            with_modifiers(
                item(mtm, "ほかを隠す", Some(sel!(hideOtherApplications:)), "h"),
                command_option,
            ),
            item(mtm, "すべてを表示", Some(sel!(unhideAllApplications:)), ""),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "設定…", Some(sel!(showSettings:)), ","),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "noctis を終了", Some(sel!(terminate:)), "q"),
        ],
    ));

    let mut file_items = vec![
        item(mtm, "新規タブ", Some(sel!(newTab:)), "t"),
        item(mtm, "新規ウィンドウ", Some(sel!(newWindow:)), "n"),
        with_modifiers(
            item(
                mtm,
                "新規プライベートウィンドウ",
                Some(sel!(newPrivateWindow:)),
                "n",
            ),
            command_shift,
        ),
        item(mtm, "タブを閉じる", Some(sel!(closeTab:)), "w"),
        NSMenuItem::separatorItem(mtm),
        item(mtm, "PDF として書き出す…", Some(sel!(exportPDF:)), ""),
        with_modifiers(
            item(
                mtm,
                "閉じたタブを開き直す",
                Some(sel!(reopenClosedTab:)),
                "t",
            ),
            command_shift,
        ),
        NSMenuItem::separatorItem(mtm),
        with_modifiers(
            item(mtm, "次のタブを表示", Some(sel!(selectNextTab:)), "]"),
            command_shift,
        ),
        with_modifiers(
            item(mtm, "前のタブを表示", Some(sel!(selectPreviousTab:)), "["),
            command_shift,
        ),
        NSMenuItem::separatorItem(mtm),
    ];
    for number in 1..=9 {
        let title = if number == 9 {
            "最後のタブを表示".to_owned()
        } else {
            format!("{number} 番目のタブを表示")
        };
        let entry = item(
            mtm,
            &title,
            Some(sel!(selectTabByNumber:)),
            &number.to_string(),
        );
        entry.setTag(number);
        file_items.push(entry);
    }
    main.addItem(&submenu(mtm, "ファイル", &file_items));

    // 編集操作はファーストレスポンダ（WKWebView やアドレスバー）が処理する
    main.addItem(&submenu(
        mtm,
        "編集",
        &[
            item(mtm, "取り消す", Some(sel!(undo:)), "z"),
            item(mtm, "やり直す", Some(sel!(redo:)), "Z"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "カット", Some(sel!(cut:)), "x"),
            item(mtm, "コピー", Some(sel!(copy:)), "c"),
            item(mtm, "ペースト", Some(sel!(paste:)), "v"),
            item(mtm, "すべてを選択", Some(sel!(selectAll:)), "a"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "検索…", Some(sel!(showFindBar:)), "f"),
            item(mtm, "次を検索", Some(sel!(findNext:)), "g"),
            with_modifiers(
                item(mtm, "前を検索", Some(sel!(findPrevious:)), "g"),
                command_shift,
            ),
        ],
    ));
    main.addItem(&submenu(
        mtm,
        "表示",
        &[
            with_modifiers(
                item(
                    mtm,
                    "サイドバーの表示を切り替える",
                    Some(sel!(toggleTabSidebar:)),
                    "s",
                ),
                NSEventModifierFlags::Command | NSEventModifierFlags::Control,
            ),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "場所を開く", Some(sel!(focusAddressBar:)), "l"),
            item(mtm, "再読み込み", Some(sel!(reloadPage:)), "r"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "戻る", Some(sel!(goBack:)), "["),
            item(mtm, "進む", Some(sel!(goForward:)), "]"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "拡大", Some(sel!(zoomIn:)), "+"),
            item(mtm, "縮小", Some(sel!(zoomOut:)), "-"),
            item(mtm, "実際のサイズ", Some(sel!(actualSize:)), "0"),
        ],
    ));
    main.addItem(&submenu(
        mtm,
        "履歴",
        &[item(
            mtm,
            "すべての履歴を表示",
            Some(sel!(showHistory:)),
            "y",
        )],
    ));
    main.addItem(&submenu(
        mtm,
        BOOKMARKS_MENU_TITLE,
        &[
            item(
                mtm,
                "このページをブックマークに追加",
                Some(sel!(toggleBookmark:)),
                "d",
            ),
            with_modifiers(
                item(
                    mtm,
                    "すべてのブックマークを表示",
                    Some(sel!(showBookmarks:)),
                    "b",
                ),
                command_option,
            ),
            NSMenuItem::separatorItem(mtm),
        ],
    ));
    main.addItem(&submenu(
        mtm,
        "開発",
        &[
            with_modifiers(
                item(
                    mtm,
                    "Web インスペクタを表示",
                    Some(sel!(showWebInspector:)),
                    "i",
                ),
                command_option,
            ),
            with_modifiers(
                item(
                    mtm,
                    "ターミナルの表示を切り替える",
                    Some(sel!(toggleTerminal:)),
                    "`",
                ),
                NSEventModifierFlags::Control,
            ),
        ],
    ));
    main
}

fn main() {
    terminal::prepare_environment();
    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&build_main_menu(mtm)));

    let controller = AppController::new(mtm);
    // NSApplication の delegate は弱参照なので、終了まで持っておく
    APP_CONTROLLER.with(|c| {
        let _ = c.set(controller.clone());
    });
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    // 「ブックマーク」メニューは開く前にブックマークを並べ直す
    if let Some(menu) = app
        .mainMenu()
        .and_then(|m| m.itemWithTitle(&NSString::from_str(BOOKMARKS_MENU_TITLE)))
        .and_then(|item| item.submenu())
    {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    app.run();
}
