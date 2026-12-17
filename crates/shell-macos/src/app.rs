// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! アプリ全体の処理（起動・終了・ウィンドウを開く・タブの保存）。

use std::cell::{Cell, OnceCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSApplicationTerminateReply, NSMenu, NSMenuDelegate,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol};
use url::Url;

use crate::session;
use crate::window::{
    Theme, WindowController, WindowKind, all_controllers, front_controller, register,
};

define_class!(
    /// アプリ全体の処理（起動・終了・タブの保存・「ブックマーク」メニュー）。
    /// ウィンドウごとの処理は WindowController が受け持つ。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAppController"]
    pub(crate) struct AppController;

    unsafe impl NSObjectProtocol for AppController {}

    unsafe impl NSApplicationDelegate for AppController {
        /// 前回のウィンドウとタブを復元する。引数の URL は最後のウィンドウに新しいタブで開く
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            // 削除した拡張のページのデータを消す（WebKit がデータストアを使い始める前に）
            crate::extensions::purge::run();
            // 保存したテーマ（ライト / ダーク / システム）を、ウィンドウを開く前に当てる
            Theme::load().apply(mtm);
            let url = location_argument().and_then(|arg| noctis_core::resolve_location(&arg, crate::window::search_engine()));
            let saved = session::load();
            crate::agent::load_sessions();
            crate::chat::install();
            // Web 拡張機能を読み込み始める（ウィンドウの Web ビューの設定を作る前に、一覧を読む）
            crate::extensions::init(mtm);
            // 広告とトラッカーの規則を組み立てる（できたらすべての Web ビューに入れる）
            crate::content_blocker::rebuild_all();
            // 使っていないタブを探してスリープするタイマー
            crate::window::tab_sleep::start();
            // レシピを決めた時刻に実行するタイマー
            crate::window::start_recipe_scheduler();
            // 新しい版で増えた作業フォルダのファイル（AGENTS.md など）を、既にある作業フォルダに置く
            crate::window::space_terminal::fill_space_folders();
            crate::agent::start_debug_session();
            if saved.is_empty() {
                open_browser_window(mtm, None, url, WindowKind::Normal);
                show_debug_chat();
                return;
            }
            let last = saved.len() - 1;
            for (index, window) in saved.into_iter().enumerate() {
                let url = if index == last { url.clone() } else { None };
                open_browser_window(mtm, Some(window), url, WindowKind::Normal);
            }
            show_debug_chat();
        }

        /// 終了する前（ウィンドウが閉じられる前）に、全ウィンドウのタブを保存する
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            save_all_sessions();
            crate::agent::shutdown();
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
                open_browser_window(self.mtm(), None, None, WindowKind::Normal);
            }
            true
        }
    }

    unsafe impl NSMenuDelegate for AppController {
        /// 「ブックマーク」メニューを開く前に、ブックマークを並べ直す
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            let Some(controller) = front_controller() else {
                return;
            };
            if crate::menu::is_extensions_menu(menu) {
                controller.fill_extensions_menu(menu);
            } else {
                controller.rebuild_bookmarks_menu(menu);
            }
        }
    }

    impl AppController {
        #[unsafe(method(newWindow:))]
        fn new_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, WindowKind::Normal);
        }

        #[unsafe(method(newPrivateWindow:))]
        fn new_private_window(&self, _sender: Option<&AnyObject>) {
            open_browser_window(self.mtm(), None, None, WindowKind::Private);
        }

        /// 履歴や設定のウィンドウが手前にあるときも、メニューの操作（⌘T など）を
        /// 手前のブラウザのウィンドウで行う（応答の連鎖の最後にあるこのオブジェクトから回す）
        #[unsafe(method(respondsToSelector:))]
        fn responds_to_selector(&self, selector: Sel) -> bool {
            // SAFETY: 親クラス（NSObject）の respondsToSelector: は SEL を受け取り BOOL を返す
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
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: ivars を設定した直後の、まだ init していないオブジェクトを NSObject の init で初期化する
        unsafe { msg_send![super(this), init] }
    }
}

/// メニューの操作（`newTab:` のように引数 1 つで、delegate のメソッドではないもの）か
pub(crate) fn is_menu_action(selector: Sel) -> bool {
    let name = selector.name().to_string_lossy();
    name.matches(':').count() == 1
        && name.ends_with(':')
        && !name.starts_with("application")
        && !name.starts_with("menu")
}

/// 新しいブラウザのウィンドウを開く。`saved` があればそのタブを復元し、`url` があれば新しいタブで開く。
/// どちらもなければホームを開く
/// `private` ならプライベートウィンドウ（Cookie などを保存せず、履歴にもタブの保存にも残さない）
pub(crate) fn open_browser_window(
    mtm: MainThreadMarker,
    saved: Option<session::SavedWindow>,
    url: Option<Url>,
    kind: WindowKind,
) -> Retained<WindowController> {
    let controller = WindowController::new(mtm, kind);
    register(&controller);
    controller.open_window(saved, url);
    WindowController::notify_extension_window(
        &controller,
        crate::window::extension_bridge::WindowEvent::Opened,
    );
    controller
}

/// 全ウィンドウのタブを保存する（次に起動したときに復元する）。終了中は保存し直さない
pub(crate) fn save_all_sessions() {
    if TERMINATING.with(Cell::get) {
        return;
    }
    let windows: Vec<session::SavedWindow> = all_controllers()
        .iter()
        .filter_map(|c| c.saved_window())
        .collect();
    session::save(&windows);
}

/// 起動時の引数で渡された URL。`-キー 値` の組（NSUserDefaults の設定の上書き）は飛ばす
pub(crate) fn location_argument() -> Option<String> {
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

thread_local! {
    pub(crate) static APP_CONTROLLER: OnceCell<Retained<AppController>> = const { OnceCell::new() };
}

thread_local! {
    /// 終了中（終了時に閉じられるウィンドウで、保存したタブを消さないため）
    pub(crate) static TERMINATING: Cell<bool> = const { Cell::new(false) };
}

/// 動作確認用: `NOCTIS_AGENT_DEBUG_SHOW_CHAT` を付けて起動したら、手前のウィンドウでチャットを開く
fn show_debug_chat() {
    if std::env::var_os("NOCTIS_AGENT_DEBUG_SHOW_CHAT").is_some()
        && let Some(controller) = crate::window::front_controller()
    {
        controller.show_chat();
        // 画面で確かめるため、アプリを前面にせずにウィンドウだけ手前に出す（隠れていると WebKit が描かない）
        if let Some(window) = controller.window() {
            window.orderFrontRegardless();
        }
    }
}
