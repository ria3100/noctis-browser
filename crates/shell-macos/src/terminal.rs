// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ウィンドウ下部のターミナル（libghostty の埋め込み）。
//!
//! 描画・端末の処理・シェルの起動は libghostty が行い、ここではビューの用意と
//! キー入力（IME を含む）・マウス・クリップボードの受け渡しをする。
//! 実装は Ghostty の macOS 版（macos/Sources/Ghostty/Surface View/SurfaceView_AppKit.swift）に倣う。

use crate::cocoa::pasteboard_string_type;
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use block2::RcBlock;
use noctis_ghostty_sys as gt;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAutoresizingMaskOptions, NSCursor, NSEvent,
    NSEventModifierFlags, NSEventPhase, NSPasteboard, NSPasteboardTypeString, NSResponder,
    NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSNotFound, NSNumber, NSObject, NSObjectProtocol,
    NSOperationQueue, NSPoint, NSRange, NSRect, NSSize, NSString, NSTimer,
};

/// 境界線のつまみ（上下にドラッグして高さを変える）の高さ
const DIVIDER_HIT_HEIGHT: f64 = 5.0;

/// libghostty のアプリ（設定と、全ターミナルで共有する状態）。最初にターミナルを開くときに作る
struct Runtime {
    app: gt::ghostty_app_t,
}

thread_local! {
    static RUNTIME: OnceCell<Option<Runtime>> = const { OnceCell::new() };
}

/// ghostty_app_tick を呼ぶため、別スレッドからの wakeup でも参照できるように置く
static APP: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(ptr::null_mut());

/// シェル統合と terminfo の場所を libghostty に渡す。スレッドが増える前（main の最初）に呼ぶ。
pub fn prepare_environment() {
    if std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some() {
        return;
    }
    let candidates = [
        gt::RESOURCES_DIR,
        "/Applications/Ghostty.app/Contents/Resources/ghostty",
    ];
    if let Some(dir) = candidates
        .iter()
        .find(|dir| std::path::Path::new(dir).is_dir())
    {
        // SAFETY: まだ他のスレッドを作っていない（main の最初に呼ぶ）
        unsafe { std::env::set_var("GHOSTTY_RESOURCES_DIR", dir) };
    }
}

fn runtime_app() -> Option<gt::ghostty_app_t> {
    RUNTIME.with(|cell| cell.get_or_init(create_runtime).as_ref().map(|r| r.app))
}

fn create_runtime() -> Option<Runtime> {
    // SAFETY: ghostty_init に渡す argv は NUL 終端の文字列と null で終わる配列で、この関数の間だけ生きていればよい。config と app は libghostty が返したものをそのまま渡し、診断メッセージは null を確認してから読む
    unsafe {
        let mut program_name = *b"noctis\0";
        let mut argv = [program_name.as_mut_ptr().cast::<c_char>(), ptr::null_mut()];
        if gt::ghostty_init(1, argv.as_mut_ptr()) != gt::GHOSTTY_SUCCESS.cast_signed() {
            eprintln!("noctis: libghostty の初期化に失敗しました");
            return None;
        }
        // Ghostty と同じ設定ファイル（~/.config/ghostty/config など）を読む
        let config = gt::ghostty_config_new();
        gt::ghostty_config_load_default_files(config);
        gt::ghostty_config_load_recursive_files(config);
        // noctis の中では背景を透明にして、後ろに敷いたぼかし（エージェントのカラムと同じ背景）を見せる
        if let Some(path) = write_overrides() {
            gt::ghostty_config_load_file(config, path.as_ptr());
            // 読み込んだら要らない
            let _ = std::fs::remove_file(path.to_string_lossy().as_ref());
        }
        gt::ghostty_config_finalize(config);
        for i in 0..gt::ghostty_config_diagnostics_count(config) {
            let diagnostic = gt::ghostty_config_get_diagnostic(config, i);
            if !diagnostic.message.is_null() {
                eprintln!(
                    "noctis: Ghostty の設定: {}",
                    CStr::from_ptr(diagnostic.message).to_string_lossy()
                );
            }
        }
        let runtime = gt::ghostty_runtime_config_s {
            userdata: ptr::null_mut(),
            supports_selection_clipboard: false,
            wakeup_cb: Some(wakeup),
            action_cb: Some(action),
            read_clipboard_cb: Some(read_clipboard),
            confirm_read_clipboard_cb: Some(confirm_read_clipboard),
            write_clipboard_cb: Some(write_clipboard),
            close_surface_cb: Some(close_surface),
        };
        let app = gt::ghostty_app_new(&raw const runtime, config);
        if app.is_null() {
            eprintln!("noctis: libghostty のアプリを作れませんでした");
            return None;
        }
        APP.store(app, std::sync::atomic::Ordering::Release);
        Some(Runtime { app })
    }
}

/// メインスレッドで後から動かす（libghostty のコールバックの中で AppKit を触らないため）。
/// どのスレッドからも呼ばれるので、`work` は別のスレッドへ送れるものに限る
fn on_main(work: impl Fn() + Send + 'static) {
    enqueue_on_main(work);
}

/// メインスレッドから、いまの処理を抜けた後に動かす（`mtm` がメインスレッドである証拠）。
/// メインスレッドだけで使えるオブジェクトを `work` に持たせてよい
fn later_on_main(_mtm: MainThreadMarker, work: impl Fn() + 'static) {
    enqueue_on_main(work);
}

fn enqueue_on_main(work: impl Fn() + 'static) {
    let block = RcBlock::new(work);
    // SAFETY: メインキューはブロックをメインスレッドで動かす。メインスレッド以外から渡す
    // ブロックは on_main が Send に限っている
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// どのスレッドからも呼ばれる。メインスレッドで状態を進める
unsafe extern "C" fn wakeup(_userdata: *mut c_void) {
    on_main(|| {
        let app = APP.load(std::sync::atomic::Ordering::Acquire);
        if !app.is_null() {
            // SAFETY: app は ghostty_app_new が返した null でないポインタで、終了まで解放しない。tick はメインスレッドで呼ぶ（on_main の中）
            unsafe { gt::ghostty_app_tick(app) };
        }
    });
}

unsafe extern "C" fn action(
    _app: gt::ghostty_app_t,
    target: gt::ghostty_target_s,
    action: gt::ghostty_action_s,
) -> bool {
    match action.tag {
        // 進み具合の報告（OSC 9;4）。Claude Code などは、動いている間これを送る。タブに黄色い丸を出すのに使う
        gt::GHOSTTY_ACTION_PROGRESS_REPORT => {
            if target.tag != gt::GHOSTTY_TARGET_SURFACE {
                return false;
            }
            // SAFETY: tag が GHOSTTY_ACTION_PROGRESS_REPORT なので、共用体の progress_report が有効
            let state = unsafe { action.action.progress_report }.state;
            // SAFETY: target の tag が GHOSTTY_TARGET_SURFACE なので、共用体の surface が有効。
            // userdata は surface を作ったときに渡した TerminalView（view_from を参照）
            let view = unsafe {
                let userdata = gt::ghostty_surface_userdata(target.target.surface);
                view_from(userdata)
            };
            let Some(view) = view else {
                return false;
            };
            let view = view.retain();
            let working = state == gt::GHOSTTY_PROGRESS_STATE_SET
                || state == gt::GHOSTTY_PROGRESS_STATE_INDETERMINATE;
            later_on_main(view.mtm(), move || view.set_working(working));
            true
        }
        // コマンドが終わった（シェル統合）。長くかかったものは、見ていなければ通知する
        gt::GHOSTTY_ACTION_COMMAND_FINISHED => {
            if target.tag != gt::GHOSTTY_TARGET_SURFACE {
                return false;
            }
            // SAFETY: tag が GHOSTTY_ACTION_COMMAND_FINISHED なので、共用体の command_finished が有効
            let finished = unsafe { action.action.command_finished };
            // SAFETY: target の tag が GHOSTTY_TARGET_SURFACE なので、共用体の surface が有効。
            // userdata は surface を作ったときに渡した TerminalView（view_from を参照）
            let view = unsafe {
                let userdata = gt::ghostty_surface_userdata(target.target.surface);
                view_from(userdata)
            };
            let Some(view) = view else {
                return false;
            };
            let view = view.retain();
            // duration はナノ秒
            let duration = std::time::Duration::from_nanos(finished.duration);
            later_on_main(view.mtm(), move || {
                crate::window::terminal_command_finished(&view, finished.exit_code, duration);
            });
            true
        }
        // ⌘ クリックしたリンクは noctis の新しいタブで開く
        gt::GHOSTTY_ACTION_OPEN_URL => {
            // SAFETY: tag が GHOSTTY_ACTION_OPEN_URL なので、共用体の open_url が有効
            let open = unsafe { action.action.open_url };
            if open.url.is_null() {
                return false;
            }
            // SAFETY: url は null でないことを確認済みで、libghostty は len バイトの文字列をこのコールバックの間だけ渡す
            let bytes = unsafe { std::slice::from_raw_parts(open.url.cast::<u8>(), open.len) };
            let url = String::from_utf8_lossy(bytes).into_owned();
            on_main(move || {
                if let Some(delegate) = crate::window::front_controller() {
                    delegate.open_in_new_tab(&url);
                }
            });
            true
        }
        _ => false,
    }
}

/// surface の userdata（TerminalView）を引く
unsafe fn view_from<'a>(userdata: *mut c_void) -> Option<&'a TerminalView> {
    MainThreadMarker::new()?;
    // SAFETY: userdata は ensure_surface で渡した TerminalView へのポインタで、surface を解放するまで（ビューが生きている間）有効。メインスレッドであることを確認済み
    unsafe { userdata.cast::<TerminalView>().as_ref() }
}

unsafe extern "C" fn read_clipboard(
    userdata: *mut c_void,
    location: gt::ghostty_clipboard_e,
    state: *mut c_void,
    mimes: *const *const c_char,
    mimes_len: usize,
    list: bool,
) -> gt::ghostty_clipboard_read_result_e {
    // SAFETY: userdata は libghostty が surface の userdata として渡すもの（view_from を参照）
    let Some(view) = (unsafe { view_from(userdata) }) else {
        return gt::GHOSTTY_CLIPBOARD_READ_UNSUPPORTED;
    };
    let surface = view.ivars().surface.get();
    if surface.is_null() || location != gt::GHOSTTY_CLIPBOARD_STANDARD {
        return gt::GHOSTTY_CLIPBOARD_READ_UNSUPPORTED;
    }
    let text = NSPasteboard::generalPasteboard()
        .stringForType(pasteboard_string_type())
        .map(|s| s.to_string());
    let wants_text = (0..mimes_len).any(|i| {
        // SAFETY: mimes は libghostty が mimes_len 個の要素を持つ配列として渡す
        let mime = unsafe { *mimes.add(i) };
        // SAFETY: mime は null でないことを確認済みで、libghostty が渡す NUL 終端の文字列
        !mime.is_null() && unsafe { CStr::from_ptr(mime) }.to_bytes() == b"text/plain"
    });
    let content = if wants_text { text.clone() } else { None };
    if content.is_none() && !list {
        return gt::GHOSTTY_CLIPBOARD_READ_UNAVAILABLE;
    }
    let available = if list && text.is_some() {
        vec!["text/plain"]
    } else {
        Vec::new()
    };
    complete_clipboard(surface, state, content.as_deref(), &available, false);
    gt::GHOSTTY_CLIPBOARD_READ_STARTED
}

/// クリップボードの読み取りを libghostty に返す
fn complete_clipboard(
    surface: gt::ghostty_surface_t,
    state: *mut c_void,
    text: Option<&str>,
    available: &[&str],
    confirmed: bool,
) {
    let mime = c"text/plain";
    // NUL を含む文字列は送れないので取り除く
    let data = text.map(|t| CString::new(t.replace('\0', "")).expect("no NUL"));
    let contents: Vec<gt::ghostty_clipboard_content_s> = data
        .iter()
        .map(|d| gt::ghostty_clipboard_content_s {
            mime: mime.as_ptr(),
            data: d.as_ptr(),
            len: d.as_bytes().len(),
        })
        .collect();
    let available_c: Vec<CString> = available
        .iter()
        .map(|a| CString::new(*a).expect("no NUL"))
        .collect();
    let available_ptrs: Vec<*const c_char> = available_c.iter().map(|a| a.as_ptr()).collect();
    let complete = gt::ghostty_clipboard_complete_s {
        contents: contents.as_ptr(),
        contents_len: contents.len(),
        available: available_ptrs.as_ptr(),
        available_len: available_ptrs.len(),
        confirmed,
        remember: false,
    };
    // SAFETY: surface と state は libghostty から受け取ったもの。complete と、それが指す配列（contents・available_ptrs とその中の CString）はこの呼び出しの間生きている
    unsafe { gt::ghostty_surface_complete_clipboard_request(surface, &raw const complete, state) };
}

/// 改行を含むなど、そのまま貼ると危険な内容の貼り付けを確認する
unsafe extern "C" fn confirm_read_clipboard(
    userdata: *mut c_void,
    confirm: *const gt::ghostty_clipboard_confirm_s,
    state: *mut c_void,
    _request: gt::ghostty_clipboard_request_e,
) {
    // SAFETY: userdata は libghostty が surface の userdata として渡すもの（view_from を参照）
    let Some(view) = (unsafe { view_from(userdata) }) else {
        return;
    };
    let surface = view.ivars().surface.get();
    if surface.is_null() {
        return;
    }
    // SAFETY: confirm は libghostty が渡すポインタで、null なら None になる
    let Some(confirm) = (unsafe { confirm.as_ref() }) else {
        // SAFETY: surface は null でないことを確認済み。state はこのリクエストで libghostty から受け取ったもの
        unsafe { gt::ghostty_surface_deny_clipboard_request(surface, state) };
        return;
    };
    let mut text = None;
    for i in 0..confirm.contents_len {
        // SAFETY: contents は libghostty が contents_len 個の要素を持つ配列として渡す
        let content = unsafe { &*confirm.contents.add(i) };
        // SAFETY: mime は libghostty が渡す NUL 終端の文字列
        if unsafe { CStr::from_ptr(content.mime) }.to_bytes() == b"text/plain" {
            // SAFETY: data は libghostty が len バイトの内容として渡す（このコールバックの間有効）
            let bytes =
                unsafe { std::slice::from_raw_parts(content.data.cast::<u8>(), content.len) };
            text = Some(String::from_utf8_lossy(bytes).into_owned());
        }
    }
    let Some(text) = text else {
        // SAFETY: surface は null でないことを確認済み。state はこのリクエストで libghostty から受け取ったもの
        unsafe { gt::ghostty_surface_deny_clipboard_request(surface, state) };
        return;
    };
    // 確認ダイアログはコールバックを抜けてから出す。
    // それまでに surface が作り直されたら、古いリクエストは古い surface とともに破棄されているので何もしない
    let view = view.retain();
    let generation = view.ivars().surface_generation.get();
    let state = state as usize;
    later_on_main(view.mtm(), move || {
        let is_same_surface = || {
            let ivars = view.ivars();
            ivars.surface_generation.get() == generation && !ivars.surface.get().is_null()
        };
        if !is_same_surface() {
            return;
        }
        let surface = view.ivars().surface.get();
        let state = state as *mut c_void;
        let alert = NSAlert::new(view.mtm());
        alert.setMessageText(&NSString::from_str("この内容を貼り付けますか？"));
        let preview: String = text.chars().take(600).collect();
        alert.setInformativeText(&NSString::from_str(&format!(
            "コマンドとして実行される可能性があります。\n\n{preview}"
        )));
        alert.addButtonWithTitle(&NSString::from_str("貼り付ける"));
        alert.addButtonWithTitle(&NSString::from_str("キャンセル"));
        let paste = alert.runModal() == NSAlertFirstButtonReturn;
        // ダイアログを出している間にシェルが終了していることもあるので、確かめ直す
        if !is_same_surface() {
            return;
        }
        if paste {
            complete_clipboard(surface, state, Some(&text), &[], true);
        } else {
            // SAFETY: surface はリクエストを受けたときと同じで、解放されていない。state は確認待ちのリクエストのもので、まだ完了も拒否もしていない
            unsafe { gt::ghostty_surface_deny_clipboard_request(surface, state) };
        }
    });
}

unsafe extern "C" fn write_clipboard(
    userdata: *mut c_void,
    location: gt::ghostty_clipboard_e,
    content: *const gt::ghostty_clipboard_content_s,
    len: usize,
    confirm: bool,
) {
    // 確認が必要な書き込み（OSC 52 など）は受け付けない
    if confirm || location != gt::GHOSTTY_CLIPBOARD_STANDARD || content.is_null() {
        return;
    }
    // SAFETY: userdata は libghostty が surface の userdata として渡すもの（view_from を参照）
    if unsafe { view_from(userdata) }.is_none() {
        return;
    }
    for i in 0..len {
        // SAFETY: content は null でないことを確認済みで、libghostty が len 個の要素を持つ配列として渡す
        let item = unsafe { &*content.add(i) };
        // SAFETY: mime は null でないことを確認済みで、libghostty が渡す NUL 終端の文字列
        if item.mime.is_null() || unsafe { CStr::from_ptr(item.mime) }.to_bytes() != b"text/plain" {
            continue;
        }
        // SAFETY: data は libghostty が len バイトの内容として渡す（このコールバックの間有効）
        let bytes = unsafe { std::slice::from_raw_parts(item.data.cast::<u8>(), item.len) };
        let text = String::from_utf8_lossy(bytes);
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: AppKit が定義する定数を読むだけ
        pasteboard.setString_forType(&NSString::from_str(&text), unsafe {
            NSPasteboardTypeString
        });
        return;
    }
}

/// シェルが終了した（exit など）
unsafe extern "C" fn close_surface(userdata: *mut c_void, _process_alive: bool) {
    // SAFETY: userdata は libghostty が surface の userdata として渡すもの（view_from を参照）
    let Some(view) = (unsafe { view_from(userdata) }) else {
        return;
    };
    let view = view.retain();
    later_on_main(view.mtm(), move || {
        let delegate = crate::window::controller_for_view(&view);
        view.destroy_surface();
        if let Some(delegate) = delegate {
            delegate.terminal_closed(&view);
        }
    });
}

#[derive(Default)]
pub struct TerminalIvars {
    surface: Cell<gt::ghostty_surface_t>,
    /// surface を作るたびに増やす番号（作り直す前のリクエストを見分けるため）
    surface_generation: Cell<u64>,
    /// IME で変換中の文字
    marked: RefCell<String>,
    /// keyDown の中で IME が確定した文字（keyDown の外では None）
    accumulator: RefCell<Option<Vec<String>>>,
    /// 中のプログラムが動いていると報告した期限（報告が途絶えたら、この時刻で動いていないとみなす）
    working_until: Cell<Option<Instant>>,
    /// シェルを起動するフォルダ（None ならホーム）
    working_directory: RefCell<Option<std::path::PathBuf>>,
    /// シェルに足す環境変数（名前と値）
    environment: RefCell<Vec<(CString, CString)>>,
}

/// 進み具合の報告が、この秒数途絶えたら動いていないとみなす（Ghostty と同じ）
const PROGRESS_TIMEOUT: Duration = Duration::from_secs(15);

define_class!(
    /// libghostty が描画するビュー（キー入力・マウス・IME を libghostty に渡す）。
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTerminalView"]
    #[ivars = TerminalIvars]
    pub struct TerminalView;

    unsafe impl NSObjectProtocol for TerminalView {}

    impl TerminalView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: NSView の becomeFirstResponder をそのまま呼ぶ（戻り値は BOOL）
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted {
                self.set_focus(true);
            }
            accepted
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: NSView の resignFirstResponder をそのまま呼ぶ（戻り値は BOOL）
            let accepted: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if accepted {
                self.set_focus(false);
            }
            accepted
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: NSView の setFrameSize: をそのまま呼ぶ（引数は NSSize）
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.update_size(size);
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: NSView の viewDidChangeBackingProperties をそのまま呼ぶ
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.update_scale();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn view_did_move_to_window(&self) {
            // SAFETY: NSView の viewDidMoveToWindow をそのまま呼ぶ
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            self.update_display();
            self.update_scale();
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::IBeamCursor());
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.handle_key_down(event);
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            self.send_key(gt::GHOSTTY_ACTION_RELEASE, event, None, false);
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let flags = event.modifierFlags();
            let flag = match event.keyCode() {
                0x38 | 0x3C => NSEventModifierFlags::Shift,
                0x3B | 0x3E => NSEventModifierFlags::Control,
                0x3A | 0x3D => NSEventModifierFlags::Option,
                0x37 | 0x36 => NSEventModifierFlags::Command,
                0x39 => NSEventModifierFlags::CapsLock,
                _ => return,
            };
            let action = if flags.contains(flag) {
                gt::GHOSTTY_ACTION_PRESS
            } else {
                gt::GHOSTTY_ACTION_RELEASE
            };
            self.send_key(action, event, None, false);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            self.mouse_button(event, gt::GHOSTTY_MOUSE_PRESS, gt::GHOSTTY_MOUSE_LEFT);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.mouse_button(event, gt::GHOSTTY_MOUSE_RELEASE, gt::GHOSTTY_MOUSE_LEFT);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.mouse_button(event, gt::GHOSTTY_MOUSE_PRESS, gt::GHOSTTY_MOUSE_RIGHT);
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.mouse_button(event, gt::GHOSTTY_MOUSE_RELEASE, gt::GHOSTTY_MOUSE_RIGHT);
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.mouse_button(event, gt::GHOSTTY_MOUSE_PRESS, gt::GHOSTTY_MOUSE_MIDDLE);
        }

        #[unsafe(method(otherMouseUp:))]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.mouse_button(event, gt::GHOSTTY_MOUSE_RELEASE, gt::GHOSTTY_MOUSE_MIDDLE);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.mouse_position(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.mouse_position(event);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.mouse_position(event);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let surface = self.ivars().surface.get();
            if surface.is_null() {
                return;
            }
            let mut x = event.scrollingDeltaX();
            let mut y = event.scrollingDeltaY();
            let precise = event.hasPreciseScrollingDeltas();
            if precise {
                // Ghostty の macOS 版と同じく、トラックパッドでは 2 倍の速さにする
                x *= 2.0;
                y *= 2.0;
            }
            let phase = event.momentumPhase();
            let momentum = if phase.contains(NSEventPhase::Began) {
                gt::GHOSTTY_MOUSE_MOMENTUM_BEGAN
            } else if phase.contains(NSEventPhase::Stationary) {
                gt::GHOSTTY_MOUSE_MOMENTUM_STATIONARY
            } else if phase.contains(NSEventPhase::Changed) {
                gt::GHOSTTY_MOUSE_MOMENTUM_CHANGED
            } else if phase.contains(NSEventPhase::Ended) {
                gt::GHOSTTY_MOUSE_MOMENTUM_ENDED
            } else if phase.contains(NSEventPhase::Cancelled) {
                gt::GHOSTTY_MOUSE_MOMENTUM_CANCELLED
            } else if phase.contains(NSEventPhase::MayBegin) {
                gt::GHOSTTY_MOUSE_MOMENTUM_MAY_BEGIN
            } else {
                gt::GHOSTTY_MOUSE_MOMENTUM_NONE
            };
            let mods = i32::from(precise) | (momentum.cast_signed() << 1);
            // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
            unsafe { gt::ghostty_surface_mouse_scroll(surface, x, y, mods) };
        }

        #[unsafe(method(copy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            self.binding_action("copy_to_clipboard");
        }

        #[unsafe(method(paste:))]
        fn paste(&self, _sender: Option<&AnyObject>) {
            self.binding_action("paste_from_clipboard");
        }

        #[unsafe(method(selectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            self.binding_action("select_all");
        }
    }

    unsafe impl NSTextInputClient for TerminalView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, _replacement: NSRange) {
            let text = text_of(string);
            self.ivars().marked.borrow_mut().clear();
            self.sync_preedit(true);
            if let Some(list) = self.ivars().accumulator.borrow_mut().as_mut() {
                list.push(text);
                return;
            }
            // keyDown の外（音声入力など）で確定した文字はそのまま送る
            let surface = self.ivars().surface.get();
            if !surface.is_null() && !text.is_empty() {
                // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ。text はこの呼び出しの間生きている
                unsafe { gt::ghostty_surface_text(surface, text.as_ptr().cast(), text.len()) };
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _selector: Sel) {
            // キーは keyDown で libghostty に送るので、ここでは何もしない
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, string: &AnyObject, _selected: NSRange, _replacement: NSRange) {
            *self.ivars().marked.borrow_mut() = text_of(string);
            // keyDown の中なら keyDown の最後にまとめて反映する
            if self.ivars().accumulator.borrow().is_none() {
                self.sync_preedit(true);
            }
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.ivars().marked.borrow_mut().clear();
            self.sync_preedit(true);
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange::new(0, 0)
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let marked = self.ivars().marked.borrow();
            if marked.is_empty() {
                NSRange::new(NSNotFound.cast_unsigned(), 0)
            } else {
                NSRange::new(0, marked.encode_utf16().count())
            }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            !self.ivars().marked.borrow().is_empty()
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring(
            &self,
            _range: NSRange,
            _actual: *mut NSRange,
        ) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSString>> {
            NSArray::new()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(&self, _range: NSRange, _actual: *mut NSRange) -> NSRect {
            self.ime_rect()
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> usize {
            NSNotFound.cast_unsigned()
        }
    }
);

impl TerminalView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TerminalIvars::default());
        // SAFETY: NSView の initWithFrame: を、alloc したばかりの自分に対して一度だけ呼ぶ
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // マウスの移動（リンクの強調やマウス操作対応のアプリ用）を受け取る
        // SAFETY: owner はこのビュー自身で、ビューが追跡領域を持つので owner より長く残らない
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseMoved
                    | NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&this),
                None,
            )
        };
        this.addTrackingArea(&tracking);
        this
    }

    pub fn has_surface(&self) -> bool {
        !self.ivars().surface.get().is_null()
    }

    /// シェルを起動して表示を始める（ウィンドウに載せ、大きさが決まってから呼ぶ）。
    pub fn ensure_surface(&self) -> bool {
        if self.has_surface() {
            return true;
        }
        let Some(app) = runtime_app() else {
            return false;
        };
        let home = match self.ivars().working_directory.borrow().as_ref() {
            Some(dir) => CString::new(dir.as_os_str().as_encoded_bytes()).ok(),
            None => std::env::var("HOME")
                .ok()
                .and_then(|h| CString::new(h).ok()),
        };
        let environment = self.ivars().environment.borrow();
        let mut env_vars: Vec<gt::ghostty_env_var_s> = environment
            .iter()
            .map(|(key, value)| gt::ghostty_env_var_s {
                key: key.as_ptr(),
                value: value.as_ptr(),
            })
            .collect();
        let scale = self.window().map_or(2.0, |w| w.backingScaleFactor());
        // SAFETY: config は ghostty_surface_config_new の既定値に必要な欄を入れたもの。nsview と userdata はこのビューで、surface を解放するまでビューは生きている。working_directory の CString（home）と、env_vars とその指す CString（environment の借用）はこの呼び出しの間生きている
        let surface = unsafe {
            let mut config = gt::ghostty_surface_config_new();
            config.platform_tag = gt::GHOSTTY_PLATFORM_MACOS;
            config.platform.macos.nsview = std::ptr::from_ref::<Self>(self) as *mut c_void;
            config.userdata = std::ptr::from_ref::<Self>(self) as *mut c_void;
            config.scale_factor = scale;
            config.working_directory = home.as_ref().map_or(ptr::null(), |h| h.as_ptr());
            if !env_vars.is_empty() {
                config.env_vars = env_vars.as_mut_ptr();
                config.env_var_count = env_vars.len();
            }
            config.context = gt::GHOSTTY_SURFACE_CONTEXT_WINDOW;
            gt::ghostty_surface_new(app, &raw const config)
        };
        if surface.is_null() {
            eprintln!("noctis: ターミナルを作れませんでした");
            return false;
        }
        self.ivars().surface.set(surface);
        let generation = &self.ivars().surface_generation;
        generation.set(generation.get() + 1);
        self.update_display();
        self.update_scale();
        let focused = self
            .window()
            .and_then(|w| w.firstResponder())
            .is_some_and(|r| {
                ptr::eq(
                    (&raw const *r).cast::<c_void>(),
                    std::ptr::from_ref::<Self>(self).cast::<c_void>(),
                )
            });
        self.set_focus(focused);
        true
    }

    /// シェルを起動するフォルダを決める（次に ensure_surface でシェルを起動するときに使う）
    pub fn set_working_directory(&self, dir: std::path::PathBuf) {
        self.ivars().working_directory.replace(Some(dir));
    }

    /// シェルに足す環境変数を決める（次に ensure_surface でシェルを起動するときに使う。NUL を含むものは捨てる）
    pub fn set_environment(&self, variables: Vec<(String, String)>) {
        let variables = variables
            .into_iter()
            .filter_map(|(key, value)| Some((CString::new(key).ok()?, CString::new(value).ok()?)))
            .collect();
        self.ivars().environment.replace(variables);
    }

    /// 中のプログラム（Claude Code など）が動いていると報告しているか
    pub fn is_working(&self) -> bool {
        self.has_surface()
            && self
                .ivars()
                .working_until
                .get()
                .is_some_and(|until| Instant::now() < until)
    }

    /// 進み具合の報告を受けた（`working` は動いているか）。タブの黄色い丸を出し入れし、
    /// 報告が途絶えたときのために、期限を過ぎたらもう一度確かめる
    fn set_working(&self, working: bool) {
        self.ivars()
            .working_until
            .set(working.then(|| Instant::now() + PROGRESS_TIMEOUT));
        self.notify_working_changed();
        if working {
            let view = self.retain();
            let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
                if view
                    .ivars()
                    .working_until
                    .get()
                    .is_some_and(|until| Instant::now() >= until)
                {
                    view.ivars().working_until.set(None);
                    view.notify_working_changed();
                }
            });
            // SAFETY: ブロックはメインスレッドのランループで一度だけ呼ばれる。繰り返さないタイマーはランループが持つ
            unsafe {
                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                    PROGRESS_TIMEOUT.as_secs_f64() + 0.1,
                    false,
                    &block,
                );
            }
        }
    }

    /// 動いているかが変わったことを、ウィンドウ（タブの黄色い丸）に伝える
    fn notify_working_changed(&self) {
        if let Some(controller) = crate::window::controller_for_view(self) {
            controller.refresh_busy_dots();
        }
    }

    pub fn destroy_surface(&self) {
        self.ivars().working_until.set(None);
        let surface = self.ivars().surface.replace(ptr::null_mut());
        if !surface.is_null() {
            // SAFETY: surface は null でないことを確認済みで、ivars から外したので二重に解放しない
            unsafe { gt::ghostty_surface_free(surface) };
        }
        self.ivars().marked.borrow_mut().clear();
    }

    fn set_focus(&self, focused: bool) {
        let surface = self.ivars().surface.get();
        if !surface.is_null() {
            // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
            unsafe { gt::ghostty_surface_set_focus(surface, focused) };
        }
    }

    fn update_size(&self, size: NSSize) {
        let surface = self.ivars().surface.get();
        if surface.is_null() || size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let backing = self.convertSizeToBacking(size);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "ビューの大きさ（ピクセル）は 0 以上で u32 に収まる"
        )]
        let (width, height) = (backing.width as u32, backing.height as u32);
        // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
        unsafe {
            gt::ghostty_surface_set_size(surface, width, height);
        };
    }

    fn update_scale(&self) {
        let Some(window) = self.window() else {
            return;
        };
        // 合成時に拡大縮小されないよう、libghostty が置いたレイヤーの倍率を合わせる
        // SAFETY: layer は NSView の layer（null なら何もしない）。CATransaction のクラスメソッドと setContentsScale: は宣言どおりの型で呼ぶ
        unsafe {
            let layer: *mut AnyObject = msg_send![self, layer];
            if let Some(layer) = layer.as_ref() {
                let class = objc2::runtime::AnyClass::get(c"CATransaction");
                if let Some(class) = class {
                    let _: () = msg_send![class, begin];
                    let _: () = msg_send![class, setDisableActions: true];
                    let _: () = msg_send![layer, setContentsScale: window.backingScaleFactor()];
                    let _: () = msg_send![class, commit];
                } else {
                    let _: () = msg_send![layer, setContentsScale: window.backingScaleFactor()];
                }
            }
        }
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let frame = self.frame();
        if frame.size.width <= 0.0 || frame.size.height <= 0.0 {
            return;
        }
        let backing = self.convertSizeToBacking(frame.size);
        // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
        unsafe {
            gt::ghostty_surface_set_content_scale(
                surface,
                backing.width / frame.size.width,
                backing.height / frame.size.height,
            );
        };
        self.update_size(frame.size);
    }

    /// 表示しているディスプレイ（リフレッシュレートに合わせて描画するため）
    fn update_display(&self) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let Some(screen) = self.window().and_then(|w| w.screen()) else {
            return;
        };
        let description = screen.deviceDescription();
        let id = description
            .objectForKey(&NSString::from_str("NSScreenNumber"))
            .and_then(|n| n.downcast::<NSNumber>().ok())
            .map_or(0, |n| n.unsignedIntValue());
        // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
        unsafe { gt::ghostty_surface_set_display_id(surface, id) };
    }

    fn binding_action(&self, action: &str) {
        let surface = self.ivars().surface.get();
        if !surface.is_null() {
            // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ。action はこの呼び出しの間生きている
            unsafe {
                gt::ghostty_surface_binding_action(surface, action.as_ptr().cast(), action.len())
            };
        }
    }

    fn handle_key_down(&self, event: &NSEvent) {
        if !self.has_surface() {
            return;
        }
        let ivars = self.ivars();
        let marked_before = !ivars.marked.borrow().is_empty();
        *ivars.accumulator.borrow_mut() = Some(Vec::new());
        // IME（日本語入力など）に渡す。確定した文字は insertText で accumulator に入る
        self.interpretKeyEvents(&NSArray::from_slice(&[event]));
        let committed = ivars.accumulator.borrow_mut().take().unwrap_or_default();

        self.sync_preedit(marked_before);
        let composing = !ivars.marked.borrow().is_empty() || marked_before;
        let action = if event.isARepeat() {
            gt::GHOSTTY_ACTION_REPEAT
        } else {
            gt::GHOSTTY_ACTION_PRESS
        };

        if marked_before && !committed.is_empty() {
            // 変換の確定（Enter など）。確定した文字だけを送り、キー自体は送らない
            // IME の処理の中でシェルが終了して surface が解放されることもあるので、取り直して確かめる
            let surface = ivars.surface.get();
            if surface.is_null() {
                return;
            }
            for text in committed {
                if is_control_text(&text) {
                    continue;
                }
                // SAFETY: surface は直前に null でないことを確かめた。text はこの呼び出しの間生きている
                unsafe { gt::ghostty_surface_text(surface, text.as_ptr().cast(), text.len()) };
            }
            return;
        }
        if !committed.is_empty() {
            for text in committed {
                if composing && is_control_text(&text) {
                    continue;
                }
                self.send_key(action, event, Some(&text), false);
            }
            return;
        }
        // 変換中の Backspace などは IME のもの（端末には送らない）
        if composing
            && event
                .characters()
                .is_some_and(|c| is_control_text(&c.to_string()))
        {
            return;
        }
        let text = key_text(event);
        self.send_key(action, event, text.as_deref(), composing);
    }

    fn send_key(
        &self,
        action: gt::ghostty_input_action_e,
        event: &NSEvent,
        text: Option<&str>,
        composing: bool,
    ) -> bool {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return false;
        }
        let flags = event.modifierFlags();
        // 文字の変換に使われる修飾キー（Ghostty の macOS 版と同じく、Control と Command は含めない）
        let consumed = flags & !(NSEventModifierFlags::Control | NSEventModifierFlags::Command);
        let unshifted = event
            .charactersByApplyingModifiers(NSEventModifierFlags::empty())
            .and_then(|s| s.to_string().chars().next())
            .map_or(0, |c| c as u32);
        let text = text.and_then(|t| CString::new(t).ok());
        let key = gt::ghostty_input_key_s {
            action,
            mods: ghostty_mods(flags),
            consumed_mods: ghostty_mods(consumed),
            keycode: u32::from(event.keyCode()),
            text: text.as_ref().map_or(ptr::null(), |t| t.as_ptr()),
            unshifted_codepoint: unshifted,
            composing,
        };
        // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ。key.text の CString はこの呼び出しの間生きている
        unsafe { gt::ghostty_surface_key(surface, key) }
    }

    /// 変換中の文字を libghostty に表示させる
    fn sync_preedit(&self, clear_if_needed: bool) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let marked = self.ivars().marked.borrow();
        if !marked.is_empty() {
            // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ。marked はこの呼び出しの間借りている
            unsafe { gt::ghostty_surface_preedit(surface, marked.as_ptr().cast(), marked.len()) };
        } else if clear_if_needed {
            // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
            unsafe { gt::ghostty_surface_preedit(surface, ptr::null(), 0) };
        }
    }

    /// IME の候補ウィンドウを出す位置（画面座標）
    fn ime_rect(&self) -> NSRect {
        let surface = self.ivars().surface.get();
        let (mut x, mut y, mut w, mut h) = (0.0, 0.0, 0.0, 0.0);
        if !surface.is_null() {
            // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ。結果を書き込む先はこの関数のローカル変数
            unsafe {
                gt::ghostty_surface_ime_point(
                    surface, &raw mut x, &raw mut y, &raw mut w, &raw mut h,
                );
            }
        }
        let frame = self.frame();
        // libghostty は左上原点なので、AppKit の左下原点に直す
        let rect = NSRect::new(NSPoint::new(x, frame.size.height - y), NSSize::new(w, h));
        let in_window = self.convertRect_toView(rect, None);
        self.window()
            .map_or(in_window, |window| window.convertRectToScreen(in_window))
    }

    fn mouse_position(&self, event: &NSEvent) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
        unsafe {
            gt::ghostty_surface_mouse_pos(
                surface,
                point.x,
                self.frame().size.height - point.y,
                ghostty_mods(event.modifierFlags()),
            );
        };
    }

    fn mouse_button(
        &self,
        event: &NSEvent,
        state: gt::ghostty_input_mouse_state_e,
        button: gt::ghostty_input_mouse_button_e,
    ) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        self.mouse_position(event);
        // SAFETY: surface は null でないことを確認済みで、TerminalView が持っている間は有効（解放は destroy_surface と Drop だけ）。メインスレッドで呼ぶ
        unsafe {
            gt::ghostty_surface_mouse_button(
                surface,
                state,
                button,
                ghostty_mods(event.modifierFlags()),
            )
        };
    }
}

impl Drop for TerminalIvars {
    fn drop(&mut self) {
        let surface = self.surface.replace(ptr::null_mut());
        if !surface.is_null() {
            // SAFETY: surface は null でないことを確認済みで、ivars から外したので二重に解放しない
            unsafe { gt::ghostty_surface_free(surface) };
        }
    }
}

/// insertText / setMarkedText に渡される文字（NSString か NSAttributedString）
fn text_of(string: &AnyObject) -> String {
    // NSTextInputClient の insertText / setMarkedText には NSString か NSAttributedString が渡される
    if let Some(attributed) = string.downcast_ref::<NSAttributedString>() {
        attributed.string().to_string()
    } else if let Some(string) = string.downcast_ref::<NSString>() {
        string.to_string()
    } else {
        String::new()
    }
}

fn is_control_text(text: &str) -> bool {
    let mut chars = text.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if (c as u32) < 0x20 || c == '\u{7f}')
}

/// キーに対応する文字。制御文字は Control を外した文字にし（制御コードは libghostty が作る）、
/// 矢印などの機能キー（私用領域の文字）は送らない
fn key_text(event: &NSEvent) -> Option<String> {
    let characters = event.characters()?.to_string();
    let mut chars = characters.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if (c as u32) < 0x20 {
            return event
                .charactersByApplyingModifiers(
                    event.modifierFlags() & !NSEventModifierFlags::Control,
                )
                .map(|s| s.to_string());
        }
        if (0xF700..=0xF8FF).contains(&(c as u32)) {
            return None;
        }
    }
    Some(characters)
}

fn ghostty_mods(flags: NSEventModifierFlags) -> gt::ghostty_input_mods_e {
    let mut mods = gt::GHOSTTY_MODS_NONE;
    if flags.contains(NSEventModifierFlags::Shift) {
        mods |= gt::GHOSTTY_MODS_SHIFT;
    }
    if flags.contains(NSEventModifierFlags::Control) {
        mods |= gt::GHOSTTY_MODS_CTRL;
    }
    if flags.contains(NSEventModifierFlags::Option) {
        mods |= gt::GHOSTTY_MODS_ALT;
    }
    if flags.contains(NSEventModifierFlags::Command) {
        mods |= gt::GHOSTTY_MODS_SUPER;
    }
    if flags.contains(NSEventModifierFlags::CapsLock) {
        mods |= gt::GHOSTTY_MODS_CAPS;
    }
    // 右側の修飾キー（NX_DEVICER*KEYMASK）
    let raw = flags.bits();
    if raw & 0x0004 != 0 {
        mods |= gt::GHOSTTY_MODS_SHIFT_RIGHT;
    }
    if raw & 0x2000 != 0 {
        mods |= gt::GHOSTTY_MODS_CTRL_RIGHT;
    }
    if raw & 0x0040 != 0 {
        mods |= gt::GHOSTTY_MODS_ALT_RIGHT;
    }
    if raw & 0x0010 != 0 {
        mods |= gt::GHOSTTY_MODS_SUPER_RIGHT;
    }
    mods
}

define_class!(
    /// ターミナルの上端の境界線。上下にドラッグして高さを変える
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTerminalDivider"]
    struct TerminalDivider;

    impl TerminalDivider {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::rowResizeCursor());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let Some(root) = self.window().and_then(|w| w.contentView()) else {
                return;
            };
            let point = root.convertPoint_fromView(event.locationInWindow(), None);
            if let Some(delegate) = crate::window::controller_for_view(self) {
                delegate.resize_terminal(point.y);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let Some(root) = self.window().and_then(|w| w.contentView()) else {
                return;
            };
            let point = root.convertPoint_fromView(event.locationInWindow(), None);
            if let Some(delegate) = crate::window::controller_for_view(self) {
                delegate.finish_terminal_resize(point.y);
            }
        }
    }
);

/// 下部ターミナルの枠（上端の境界線と、libghostty が描画するビュー）を作る。
/// noctis の中だけで Ghostty の設定を上書きする内容（ユーザーの設定ファイルは変えない）
const CONFIG_OVERRIDES: &str = "background-opacity = 0\n";

/// 上書きする設定を一時ファイルに書き、そのパスを返す
fn write_overrides() -> Option<std::ffi::CString> {
    let path = std::env::temp_dir().join(format!("noctis-ghostty-{}.conf", std::process::id()));
    std::fs::write(&path, CONFIG_OVERRIDES).ok()?;
    std::ffi::CString::new(path.to_str()?).ok()
}

/// ターミナルの背面に重ねる色の濃さ（アクティブのとき）。非アクティブより少し濃くして、透ける割合を 5% にする
const BACKDROP_ACTIVE_TINT_ALPHA: f64 = 0.95;

/// 同じく、非アクティブのときの濃さ（透ける割合 10%）
const BACKDROP_INACTIVE_TINT_ALPHA: f64 = 0.9;

/// ターミナルの枠の背面に敷くぼかし。テーマによらずダークの見た目にする
/// （ターミナルの配色は Ghostty の設定のもので、暗い背景を前提にしているため）
fn make_backdrop(
    mtm: MainThreadMarker,
    frame: NSRect,
) -> Retained<objc2_app_kit::NSVisualEffectView> {
    let backdrop = crate::ui::chrome_backdrop(mtm);
    backdrop.setFrame(frame);
    backdrop.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    // SAFETY: AppKit の定数の名前を渡すだけ
    let dark = unsafe {
        objc2_app_kit::NSAppearance::appearanceNamed(objc2_app_kit::NSAppearanceNameDarkAqua)
    };
    objc2_app_kit::NSAppearanceCustomization::setAppearance(&*backdrop, dark.as_deref());
    crate::ui::set_translucent_backdrop_active(
        &backdrop,
        true,
        BACKDROP_ACTIVE_TINT_ALPHA,
        BACKDROP_INACTIVE_TINT_ALPHA,
    );
    backdrop
}

/// ターミナルの枠の背面のぼかし（make_panel で最初に入れた子ビュー）を、ウィンドウがアクティブかに合わせる
pub fn set_panel_active(panel: &NSView, active: bool) {
    if let Some(backdrop) = panel
        .subviews()
        .firstObject()
        .and_then(|view| view.downcast::<objc2_app_kit::NSVisualEffectView>().ok())
    {
        crate::ui::set_translucent_backdrop_active(
            &backdrop,
            active,
            BACKDROP_ACTIVE_TINT_ALPHA,
            BACKDROP_INACTIVE_TINT_ALPHA,
        );
    }
}

/// 下部ターミナルの枠（背面のぼかしと、高さを変える境界線）を作る。ターミナルは `add_terminal_view` で入れる
pub fn make_panel(mtm: MainThreadMarker, frame: NSRect) -> Retained<NSView> {
    let panel = NSView::initWithFrame(NSView::alloc(mtm), frame);
    // ページと同じ角丸の板にする
    crate::ui::round_corners(&panel, crate::window::PAGE_CORNER_RADIUS);
    let width = frame.size.width;
    let height = frame.size.height;
    let backdrop = make_backdrop(mtm, NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
    panel.addSubview(&backdrop);
    // 枠の四辺に制約で付ける。開閉で枠の高さが 0 との間を行き来すると、自動の伸縮では大きさがずれて
    // 背面が縮んだままになるため
    backdrop.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        backdrop
            .topAnchor()
            .constraintEqualToAnchor(&panel.topAnchor()),
        backdrop
            .bottomAnchor()
            .constraintEqualToAnchor(&panel.bottomAnchor()),
        backdrop
            .leadingAnchor()
            .constraintEqualToAnchor(&panel.leadingAnchor()),
        backdrop
            .trailingAnchor()
            .constraintEqualToAnchor(&panel.trailingAnchor()),
    ] {
        constraint.setActive(true);
    }

    // SAFETY: TerminalDivider は NSView の子クラスで、initWithFrame: で使える状態になる
    let divider: Retained<TerminalDivider> = unsafe {
        msg_send![
            TerminalDivider::alloc(mtm),
            initWithFrame: NSRect::new(
                NSPoint::new(0.0, height - DIVIDER_HIT_HEIGHT),
                NSSize::new(width, DIVIDER_HIT_HEIGHT),
            )
        ]
    };
    panel.addSubview(&divider);
    // 境界線も、枠の上端に制約で付ける（背面と同じ理由）
    divider.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        divider
            .topAnchor()
            .constraintEqualToAnchor(&panel.topAnchor()),
        divider
            .leadingAnchor()
            .constraintEqualToAnchor(&panel.leadingAnchor()),
        divider
            .trailingAnchor()
            .constraintEqualToAnchor(&panel.trailingAnchor()),
        divider
            .heightAnchor()
            .constraintEqualToConstant(DIVIDER_HIT_HEIGHT),
    ] {
        constraint.setActive(true);
    }
    panel
}

/// 枠 `panel` に、ターミナル（タブ 1 つ分）を入れる。背面のぼかしの上、境界線の下に置く
pub fn add_terminal_view(mtm: MainThreadMarker, panel: &NSView) -> Retained<TerminalView> {
    let size = panel.bounds().size;
    let terminal = TerminalView::new(
        mtm,
        NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(size.width, (size.height - 1.0).max(0.0)),
        ),
    );
    // 高さは layout_content が決める。開閉のアニメーション中は枠の高さだけが変わり、
    // ターミナルは上端に付いたまま大きさを変えない（シェルに大きさの変化を何度も送らないため）
    // （位置と大きさは layout_content が毎回決めるので、自動の伸縮はしない）
    terminal.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
    // 閉じかけのときにはみ出す部分は、枠の角丸の切り取り（round_corners）で隠れる
    let backdrop = panel.subviews().firstObject();
    panel.addSubview_positioned_relativeTo(
        &terminal,
        objc2_app_kit::NSWindowOrderingMode::Above,
        backdrop.as_deref(),
    );
    terminal
}
