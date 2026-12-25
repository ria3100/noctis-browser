// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Bottom terminal panel embedding libghostty.
//!
//! libghostty handles rendering, terminal emulation and the shell; this module provides the view
//! and forwards keys (including IME), mouse and clipboard. It follows libghostty's macOS host
//! (macos/Sources/Ghostty/Surface View/SurfaceView_AppKit.swift).

use crate::cocoa::pasteboard_string_type;
use crate::ui::tokens::radius;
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
    NSAutoresizingMaskOptions, NSCursor, NSEvent, NSEventModifierFlags, NSEventPhase, NSPasteboard,
    NSPasteboardTypeString, NSResponder, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions,
    NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSNotFound, NSNumber, NSObject, NSObjectProtocol,
    NSOperationQueue, NSPoint, NSRange, NSRect, NSSize, NSString, NSTimer,
};

const DIVIDER_HIT_HEIGHT: f64 = 5.0;

/// Folder in Resources holding Ghostty's shell integration; terminfo is next to it.
const BUNDLED_GHOSTTY_RESOURCES: &str = "ghostty";

/// How often, and how many times, to look for a new shell's terminal device to show restored text.
const RESTORE_POLL_SECONDS: f64 = 0.01;
const RESTORE_TRIES: u32 = 200;
const TAB_KEY_CODE: u16 = 48;

/// Characters of pasted text shown in the paste confirmation.
const PASTE_PREVIEW_CHARS: usize = 600;
/// Characters shown of the end of a paste longer than the preview.
const PASTE_TAIL_CHARS: usize = 200;

/// libghostty app (config and state shared by all terminals), created on first use.
struct Runtime {
    app: gt::ghostty_app_t,
}

thread_local! {
    static RUNTIME: OnceCell<Option<Runtime>> = const { OnceCell::new() };
    /// Config the app uses; replaced and freed when settings change.
    static CONFIG: Cell<gt::ghostty_config_t> = const { Cell::new(ptr::null_mut()) };
    /// Bottom terminal panels, re-themed when settings change.
    static PANELS: RefCell<Vec<objc2::rc::Weak<NSView>>> =
        const { RefCell::new(Vec::new()) };
}

/// Kept here so `wakeup`, which may run on any thread, can reach it for ghostty_app_tick.
static APP: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(ptr::null_mut());

/// Points libghostty at shell integration and terminfo (found at `../terminfo` from it): the
/// copies in the app (scripts/bundle.sh), or the libghostty build for debug builds run outside
/// the app. Call at the start of `main`, before any threads exist.
pub fn prepare_environment() {
    if std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some() {
        return;
    }
    let bundled = app_resources().map(|dir| dir.join(BUNDLED_GHOSTTY_RESOURCES));
    let build = gt::RESOURCES_DIR.map(std::path::PathBuf::from);
    if let Some(dir) = [bundled, build]
        .into_iter()
        .flatten()
        .find(|dir| dir.join("shell-integration").is_dir())
    {
        // SAFETY: No other threads exist yet (called at the start of `main`).
        unsafe { std::env::set_var("GHOSTTY_RESOURCES_DIR", dir) };
    }
}

/// The app's Resources folder (the executable's folder when run outside the app).
pub(crate) fn app_resources() -> Option<std::path::PathBuf> {
    objc2_foundation::NSBundle::mainBundle()
        .resourcePath()
        .map(|path| std::path::PathBuf::from(path.to_string()))
}

fn runtime_app() -> Option<gt::ghostty_app_t> {
    RUNTIME.with(|cell| cell.get_or_init(create_runtime).as_ref().map(|r| r.app))
}

fn create_runtime() -> Option<Runtime> {
    // SAFETY: argv holds NUL-terminated strings and a null terminator and outlives the call.
    // config and app are used as libghostty returned them; diagnostics are null-checked.
    unsafe {
        let mut program_name = *b"noctis\0";
        let mut argv = [program_name.as_mut_ptr().cast::<c_char>(), ptr::null_mut()];
        if gt::ghostty_init(1, argv.as_mut_ptr()) != gt::GHOSTTY_SUCCESS.cast_signed() {
            eprintln!("noctis: could not initialize libghostty");
            return None;
        }
        let config = load_config();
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
            eprintln!("noctis: could not create the libghostty app");
            return None;
        }
        APP.store(app, std::sync::atomic::Ordering::Release);
        CONFIG.with(|c| c.set(config));
        apply_color_scheme(app);
        Some(Runtime { app })
    }
}

/// The user's Ghostty config files (~/.config/ghostty/config, ...) followed by Noctis settings.
fn load_config() -> gt::ghostty_config_t {
    // SAFETY: Uses the config as libghostty returned it; the override path is NUL-terminated and
    // outlives the call; diagnostics are null-checked.
    unsafe {
        let config = gt::ghostty_config_new();
        gt::ghostty_config_load_default_files(config);
        gt::ghostty_config_load_recursive_files(config);
        if let Some(path) = write_overrides() {
            gt::ghostty_config_load_file(config, path.as_ptr());
            let _ = std::fs::remove_file(path.to_string_lossy().as_ref());
        }
        gt::ghostty_config_finalize(config);
        for i in 0..gt::ghostty_config_diagnostics_count(config) {
            let diagnostic = gt::ghostty_config_get_diagnostic(config, i);
            if !diagnostic.message.is_null() {
                eprintln!(
                    "noctis: Ghostty configuration: {}",
                    CStr::from_ptr(diagnostic.message).to_string_lossy()
                );
            }
        }
        config
    }
}

/// Applies changed terminal settings to running terminals.
pub fn apply_settings() {
    let app = RUNTIME.with(|cell| cell.get().and_then(|r| r.as_ref().map(|r| r.app)));
    if let Some(app) = app {
        let config = load_config();
        // SAFETY: `app` is live; the previous config is no longer used once the new one is set.
        unsafe {
            gt::ghostty_app_update_config(app, config);
            let old = CONFIG.with(|c| c.replace(config));
            if !old.is_null() {
                gt::ghostty_config_free(old);
            }
        }
        apply_color_scheme(app);
    }
    PANELS.with(|list| {
        list.borrow_mut().retain(|weak| {
            weak.load()
                .inspect(|panel| set_panel_appearance(panel))
                .is_some()
        });
    });
}

/// Which side of `light:…,dark:…` themes to use; `appearance` decides for the System setting.
fn color_scheme(appearance: &objc2_app_kit::NSAppearance) -> gt::ghostty_color_scheme_e {
    let dark = match crate::terminal_settings::theme() {
        crate::terminal_settings::Theme::Dark => true,
        crate::terminal_settings::Theme::Light => false,
        crate::terminal_settings::Theme::System => crate::ui::is_dark(appearance),
    };
    if dark {
        gt::GHOSTTY_COLOR_SCHEME_DARK
    } else {
        gt::GHOSTTY_COLOR_SCHEME_LIGHT
    }
}

fn apply_color_scheme(app: gt::ghostty_app_t) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let appearance = objc2_app_kit::NSApplication::sharedApplication(mtm).effectiveAppearance();
    // SAFETY: `app` is live.
    unsafe { gt::ghostty_app_set_color_scheme(app, color_scheme(&appearance)) };
}

/// Dark or light per the setting; inherited from the window for System.
fn set_panel_appearance(panel: &NSView) {
    // SAFETY: Reads AppKit-defined constants.
    let (aqua, dark) = unsafe {
        (
            objc2_app_kit::NSAppearanceNameAqua,
            objc2_app_kit::NSAppearanceNameDarkAqua,
        )
    };
    let name = match crate::terminal_settings::theme() {
        crate::terminal_settings::Theme::Dark => Some(dark),
        crate::terminal_settings::Theme::Light => Some(aqua),
        crate::terminal_settings::Theme::System => None,
    };
    let appearance = name.and_then(objc2_app_kit::NSAppearance::appearanceNamed);
    objc2_app_kit::NSAppearanceCustomization::setAppearance(panel, appearance.as_deref());
    // The tint color is resolved when set, so set it again for the new appearance.
    let active = panel.window().is_none_or(|window| window.isMainWindow());
    set_panel_active(panel, active);
}

/// Runs `work` later on the main thread, keeping AppKit out of libghostty callbacks.
/// Callable from any thread, so `work` must be `Send`.
fn on_main(work: impl Fn() + Send + 'static) {
    enqueue_on_main(work);
}

/// Runs `work` on the main thread after the current event (`mtm` proves we're on it), so
/// `work` may hold main-thread-only objects.
fn later_on_main(_mtm: MainThreadMarker, work: impl Fn() + 'static) {
    enqueue_on_main(work);
}

fn enqueue_on_main(work: impl Fn() + 'static) {
    let block = RcBlock::new(work);
    // SAFETY: The main queue runs blocks on the main thread; blocks from other threads are
    // restricted to `Send` by `on_main`.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// Called from any thread; advances the app state on the main thread.
unsafe extern "C" fn wakeup(_userdata: *mut c_void) {
    on_main(|| {
        let app = APP.load(std::sync::atomic::Ordering::Acquire);
        if !app.is_null() {
            // SAFETY: `app` is non-null from ghostty_app_new and never freed; main thread.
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
        // Progress report (OSC 9;4), sent by agents while working; drives the tab's yellow dot.
        gt::GHOSTTY_ACTION_PROGRESS_REPORT => {
            let Some(view) = target_view(target) else {
                return false;
            };
            // SAFETY: The tag is GHOSTTY_ACTION_PROGRESS_REPORT, so `progress_report` is active.
            let state = unsafe { action.action.progress_report }.state;
            let working = state == gt::GHOSTTY_PROGRESS_STATE_SET
                || state == gt::GHOSTTY_PROGRESS_STATE_INDETERMINATE;
            later_on_main(view.mtm(), move || view.set_working(working));
            true
        }
        // Command finished (shell integration); long commands notify if the user isn't looking.
        gt::GHOSTTY_ACTION_COMMAND_FINISHED => {
            let Some(view) = target_view(target) else {
                return false;
            };
            // SAFETY: The tag is GHOSTTY_ACTION_COMMAND_FINISHED, so `command_finished` is active.
            let finished = unsafe { action.action.command_finished };
            let duration = std::time::Duration::from_nanos(finished.duration);
            later_on_main(view.mtm(), move || {
                crate::window::terminal_command_finished(&view, finished.exit_code, duration);
            });
            true
        }
        gt::GHOSTTY_ACTION_SET_TITLE | gt::GHOSTTY_ACTION_PWD => {
            if target.tag != gt::GHOSTTY_TARGET_SURFACE {
                return false;
            }
            // SAFETY: The tag selects the active union field; both hold one C string pointer.
            let text = unsafe {
                if action.tag == gt::GHOSTTY_ACTION_SET_TITLE {
                    action.action.set_title.title
                } else {
                    action.action.pwd.pwd
                }
            };
            if text.is_null() {
                return false;
            }
            // SAFETY: `text` is a non-null NUL-terminated string valid for this callback.
            let text = unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned();
            // SAFETY: The target is GHOSTTY_TARGET_SURFACE, so `surface` is active; its userdata is
            // the TerminalView (see `view_from`).
            let view = unsafe {
                let userdata = gt::ghostty_surface_userdata(target.target.surface);
                view_from(userdata)
            };
            let Some(view) = view else {
                return false;
            };
            let view = view.retain();
            let is_title = action.tag == gt::GHOSTTY_ACTION_SET_TITLE;
            later_on_main(view.mtm(), move || view.set_shell_text(is_title, &text));
            true
        }
        // Bell and OSC 9 / 777 notifications mark a terminal nobody is watching.
        gt::GHOSTTY_ACTION_RING_BELL | gt::GHOSTTY_ACTION_DESKTOP_NOTIFICATION => {
            let Some(view) = target_view(target) else {
                return false;
            };
            later_on_main(view.mtm(), move || {
                crate::window::terminal_attention::mark(&view);
            });
            true
        }
        // ⌘-click previews web links in Peek and ⌘⇧-click opens them in a new tab; existing
        // files are shown in Finder; other links are neither opened nor searched for.
        gt::GHOSTTY_ACTION_OPEN_URL => {
            // SAFETY: The tag is GHOSTTY_ACTION_OPEN_URL, so `open_url` is the active union field.
            let open = unsafe { action.action.open_url };
            if open.url.is_null() {
                return false;
            }
            // SAFETY: `url` is non-null and libghostty passes `len` bytes valid for this callback.
            let bytes = unsafe { std::slice::from_raw_parts(open.url.cast::<u8>(), open.len) };
            let url = String::from_utf8_lossy(bytes).into_owned();
            let new_tab = objc2_app_kit::NSEvent::modifierFlags_class()
                .contains(objc2_app_kit::NSEventModifierFlags::Shift);
            on_main(move || open_link(&url, new_tab));
            true
        }
        _ => false,
    }
}

/// Opens a ⌘-clicked terminal link: see GHOSTTY_ACTION_OPEN_URL in `action`.
fn open_link(url: &str, new_tab: bool) {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match terminal_link(url, home.as_deref()) {
        TerminalLink::Web(web) => {
            let Some(delegate) = crate::window::front_controller() else {
                return;
            };
            if new_tab {
                delegate.add_tab(delegate.current_scope(), Some(&web));
            } else if let Some(web) =
                objc2_foundation::NSURL::URLWithString(&NSString::from_str(web.as_str()))
            {
                delegate.show_peek(&objc2_foundation::NSURLRequest::requestWithURL(&web));
            }
        }
        TerminalLink::File(path) => {
            let Some(path) = file_candidates(&path).into_iter().find(|p| p.exists()) else {
                return;
            };
            let url = objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(
                &path.to_string_lossy(),
            ));
            objc2_app_kit::NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(
                &objc2_foundation::NSArray::from_retained_slice(&[url]),
            );
        }
        TerminalLink::Other => {}
    }
}

/// The TerminalView of a surface action target.
fn target_view(target: gt::ghostty_target_s) -> Option<Retained<TerminalView>> {
    if target.tag != gt::GHOSTTY_TARGET_SURFACE {
        return None;
    }
    // SAFETY: The target is GHOSTTY_TARGET_SURFACE, so `surface` is active; its userdata is the
    // TerminalView (see `view_from`).
    let view = unsafe { view_from(gt::ghostty_surface_userdata(target.target.surface)) };
    view.map(Message::retain)
}

unsafe fn view_from<'a>(userdata: *mut c_void) -> Option<&'a TerminalView> {
    MainThreadMarker::new()?;
    // SAFETY: `userdata` is the TerminalView from ensure_surface, valid until the surface is
    // freed. Main thread is checked above.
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
    // SAFETY: `userdata` is the surface userdata libghostty passes (see `view_from`).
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
        // SAFETY: libghostty passes `mimes` as an array of `mimes_len` elements.
        let mime = unsafe { *mimes.add(i) };
        // SAFETY: `mime` is non-null and a NUL-terminated string from libghostty.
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

fn complete_clipboard(
    surface: gt::ghostty_surface_t,
    state: *mut c_void,
    text: Option<&str>,
    available: &[&str],
    confirmed: bool,
) {
    let mime = c"text/plain";
    // Strip NULs, which can't be sent.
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
    // SAFETY: `surface` and `state` come from libghostty; `complete` and the arrays it points to
    // (contents, available_ptrs and their CStrings) outlive the call.
    unsafe { gt::ghostty_surface_complete_clipboard_request(surface, &raw const complete, state) };
}

/// Confirms pastes that are risky as is, e.g. containing newlines.
unsafe extern "C" fn confirm_read_clipboard(
    userdata: *mut c_void,
    confirm: *const gt::ghostty_clipboard_confirm_s,
    state: *mut c_void,
    request: gt::ghostty_clipboard_request_e,
) {
    // SAFETY: `userdata` is the surface userdata libghostty passes (see `view_from`).
    let Some(view) = (unsafe { view_from(userdata) }) else {
        return;
    };
    let surface = view.ivars().surface.get();
    if surface.is_null() {
        return;
    }
    // SAFETY: `confirm` comes from libghostty; null yields None.
    let Some(confirm) = (unsafe { confirm.as_ref() }) else {
        // SAFETY: `surface` is non-null; `state` came from libghostty with this request.
        unsafe { gt::ghostty_surface_deny_clipboard_request(surface, state) };
        return;
    };
    let mut text = None;
    for i in 0..confirm.contents_len {
        // SAFETY: libghostty passes `contents` as an array of `contents_len` elements.
        let content = unsafe { &*confirm.contents.add(i) };
        // SAFETY: `mime` is a NUL-terminated string from libghostty.
        if unsafe { CStr::from_ptr(content.mime) }.to_bytes() == b"text/plain" {
            // SAFETY: libghostty passes `len` bytes of data, valid for this callback.
            let bytes =
                unsafe { std::slice::from_raw_parts(content.data.cast::<u8>(), content.len) };
            text = Some(String::from_utf8_lossy(bytes).into_owned());
        }
    }
    let Some(text) = text else {
        // SAFETY: `surface` is non-null; `state` came from libghostty with this request.
        unsafe { gt::ghostty_surface_deny_clipboard_request(surface, state) };
        return;
    };
    // Show the dialog after the callback returns. If the surface is recreated meanwhile, the old
    // request died with the old surface, so do nothing.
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
        // A program asking for the clipboard (OSC 52, OSC 5522) gets it sent, not pasted.
        let program_reads = matches!(
            request,
            gt::GHOSTTY_CLIPBOARD_REQUEST_OSC_52_READ
                | gt::GHOSTTY_CLIPBOARD_REQUEST_KITTY_READ
                | gt::GHOSTTY_CLIPBOARD_REQUEST_LIST
        );
        let confirmation = clipboard_confirmation(&text, program_reads);
        let paste = crate::sheet::ask_now(view.mtm(), &confirmation).confirmed;
        // The shell may have exited while the dialog was up; check again.
        if !is_same_surface() {
            return;
        }
        if paste {
            complete_clipboard(surface, state, Some(&text), &[], true);
        } else {
            // SAFETY: `surface` received this request and is still alive; `state` is still pending.
            unsafe { gt::ghostty_surface_deny_clipboard_request(surface, state) };
        }
    });
}

/// Pasting `text`, or with `program_reads` sending it to a program that asked for the clipboard;
/// either takes choosing the button, as Return and Esc cancel.
fn clipboard_confirmation(text: &str, program_reads: bool) -> crate::sheet::Confirmation {
    let (title, warning, confirm, cancel) = if program_reads {
        (
            tr!("terminal-clipboard-read-title"),
            tr!("terminal-clipboard-read-warning"),
            tr!("terminal-clipboard-read-allow"),
            tr!("terminal-clipboard-read-deny"),
        )
    } else {
        (
            tr!("terminal-paste-title"),
            tr!("terminal-paste-warning"),
            tr!("terminal-paste"),
            tr!("terminal-cancel"),
        )
    };
    crate::sheet::Confirmation::new(crate::sheet::Kind::Destructive, title, confirm, cancel)
        .message(warning)
        .lines(vec![paste_preview(text)])
}

unsafe extern "C" fn write_clipboard(
    userdata: *mut c_void,
    location: gt::ghostty_clipboard_e,
    content: *const gt::ghostty_clipboard_content_s,
    len: usize,
    confirm: bool,
) {
    // libghostty asks to confirm a write only when its clipboard-write setting is "ask"; those
    // are refused. With its default ("allow"), OSC 52 writes arrive unconfirmed and are written.
    if confirm || location != gt::GHOSTTY_CLIPBOARD_STANDARD || content.is_null() {
        return;
    }
    // SAFETY: `userdata` is the surface userdata libghostty passes (see `view_from`).
    if unsafe { view_from(userdata) }.is_none() {
        return;
    }
    for i in 0..len {
        // SAFETY: `content` is non-null and libghostty passes it as an array of `len` elements.
        let item = unsafe { &*content.add(i) };
        // SAFETY: `mime` is non-null and a NUL-terminated string from libghostty.
        if item.mime.is_null() || unsafe { CStr::from_ptr(item.mime) }.to_bytes() != b"text/plain" {
            continue;
        }
        // SAFETY: libghostty passes `len` bytes of data, valid for this callback.
        let bytes = unsafe { std::slice::from_raw_parts(item.data.cast::<u8>(), item.len) };
        let text = String::from_utf8_lossy(bytes);
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: Reads a constant defined by AppKit.
        pasteboard.setString_forType(&NSString::from_str(&text), unsafe {
            NSPasteboardTypeString
        });
        return;
    }
}

/// The shell exited.
unsafe extern "C" fn close_surface(userdata: *mut c_void, _process_alive: bool) {
    // SAFETY: `userdata` is the surface userdata libghostty passes (see `view_from`).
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
    /// Unique within this run; commands name the terminal by it.
    id: Cell<u64>,
    surface: Cell<gt::ghostty_surface_t>,
    /// Incremented per surface, to recognize requests from a replaced surface.
    surface_generation: Cell<u64>,
    marked: RefCell<String>,
    /// Text committed by the IME during keyDown; `None` outside keyDown.
    accumulator: RefCell<Option<Vec<String>>>,
    /// Deadline of the latest "working" progress report; past it, the program counts as idle.
    working_until: Cell<Option<Instant>>,
    /// Something happened while nobody was watching (see `window::terminal_attention`).
    attention: Cell<bool>,
    /// Shell start directory; home when `None`.
    working_directory: RefCell<Option<std::path::PathBuf>>,
    environment: RefCell<Vec<(CString, CString)>>,
    /// Typed into the next shell once it starts.
    initial_input: RefCell<Option<CString>>,
    /// Previous content shown above the new shell once it starts.
    restore: RefCell<Option<crate::terminal_restore::Restore>>,
    /// Set by the shell (with shell integration, the running command or the folder).
    title: RefCell<String>,
    /// Reported by the shell (OSC 7).
    pwd: RefCell<Option<std::path::PathBuf>>,
}

fn next_terminal_id() -> u64 {
    thread_local! {
        static NEXT: Cell<u64> = const { Cell::new(1) };
    }
    NEXT.with(|next| next.replace(next.get() + 1))
}

/// Without a progress report for this long, the program counts as idle.
const PROGRESS_TIMEOUT: Duration = Duration::from_secs(15);

define_class!(
    /// View rendered by libghostty; forwards keys, mouse and IME to it.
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
            // SAFETY: Calls NSView's becomeFirstResponder, which returns BOOL.
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted {
                self.set_focus(true);
                crate::window::terminal_attention::clear_if_watched(self);
            }
            accepted
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: Calls NSView's resignFirstResponder, which returns BOOL.
            let accepted: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if accepted {
                self.set_focus(false);
            }
            accepted
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: Calls NSView's setFrameSize: with an NSSize.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.update_size(size);
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Calls NSView's viewDidChangeBackingProperties.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.update_scale();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn view_did_change_effective_appearance(&self) {
            // SAFETY: Calls NSView's viewDidChangeEffectiveAppearance.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.update_color_scheme();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn view_did_move_to_window(&self) {
            // SAFETY: Calls NSView's viewDidMoveToWindow.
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

        /// AppKit uses ⌃⇥ / ⌃⇧⇥ to move focus and never sends them to keyDown:, so the focused
        /// terminal takes them here.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let flags = event.modifierFlags();
            let other = NSEventModifierFlags::Command | NSEventModifierFlags::Option;
            let control_tab = event.r#type() == objc2_app_kit::NSEventType::KeyDown
                && event.keyCode() == TAB_KEY_CODE
                && flags.contains(NSEventModifierFlags::Control)
                && !flags.intersects(other)
                && self.window().and_then(|w| w.firstResponder()).is_some_and(|r| {
                    crate::ui::is_same_object(&*r, self)
                });
            if control_tab {
                self.handle_key_down(event);
            }
            control_tab
                // SAFETY: Calls NSView's performKeyEquivalent: with the same event; returns BOOL.
                || unsafe { msg_send![super(self), performKeyEquivalent: event] }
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
                // Double the speed for trackpads.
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
            // SAFETY: `surface` is non-null and owned by this view; main thread.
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
            // Text committed outside keyDown (dictation, ...) is sent directly.
            let surface = self.ivars().surface.get();
            if !surface.is_null() && !text.is_empty() {
                // SAFETY: Non-null `surface` owned by this view; main thread; `text` outlives it.
                unsafe { gt::ghostty_surface_text(surface, text.as_ptr().cast(), text.len()) };
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _selector: Sel) {
            // Keys are sent to libghostty from keyDown.
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, string: &AnyObject, _selected: NSRange, _replacement: NSRange) {
            *self.ivars().marked.borrow_mut() = text_of(string);
            // Inside keyDown, applied once at the end of keyDown.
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
    pub(crate) fn id(&self) -> u64 {
        self.ivars().id.get()
    }

    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TerminalIvars::default());
        // SAFETY: Calls NSView's initWithFrame: once on a freshly allocated instance.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.ivars().id.set(next_terminal_id());
        // Track mouse movement for link highlighting and mouse-aware programs.
        // SAFETY: The view owns the tracking area, so the area can't outlive its owner.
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
        // Keeps the visible rect, and with it the tracked area, inside the terminal.
        this.setClipsToBounds(true);
        this
    }

    pub fn has_surface(&self) -> bool {
        !self.ivars().surface.get().is_null()
    }

    /// Whether a program other than the shell is running, so closing would end it.
    pub fn is_running_program(&self) -> bool {
        let surface = self.ivars().surface.get();
        // SAFETY: A non-null surface is alive until destroy_surface frees it and resets the field.
        !surface.is_null() && unsafe { gt::ghostty_surface_needs_confirm_quit(surface) }
    }

    /// Starts the shell and rendering. Call after the view is in a window and sized.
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
        let initial_input = self.ivars().initial_input.take();
        let scale = self.window().map_or(2.0, |w| w.backingScaleFactor());
        // SAFETY: config is ghostty_surface_config_new's defaults plus required fields; nsview and
        // userdata are this view, which outlives the surface; `home`, `env_vars`, `initial_input`
        // and the CStrings they point to outlive the call.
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
            if let Some(input) = &initial_input {
                config.initial_input = input.as_ptr();
            }
            config.context = gt::GHOSTTY_SURFACE_CONTEXT_WINDOW;
            gt::ghostty_surface_new(app, &raw const config)
        };
        if surface.is_null() {
            eprintln!("noctis: could not create the terminal");
            return false;
        }
        self.ivars().surface.set(surface);
        let generation = &self.ivars().surface_generation;
        generation.set(generation.get() + 1);
        self.show_restore();
        self.update_display();
        self.update_scale();
        self.update_color_scheme();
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

    /// Follows the view's own appearance, so terminals in private (dark) windows match them.
    fn update_color_scheme(&self) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let view: &NSView = self;
        let scheme =
            color_scheme(&objc2_app_kit::NSAppearanceCustomization::effectiveAppearance(view));
        // SAFETY: The surface is live while stored in the ivar.
        unsafe { gt::ghostty_surface_set_color_scheme(surface, scheme) };
    }

    pub fn set_working_directory(&self, dir: std::path::PathBuf) {
        self.ivars().working_directory.replace(Some(dir));
    }

    /// Used the next time ensure_surface starts a shell. Variables containing NUL are dropped.
    pub fn set_environment(&self, variables: Vec<(String, String)>) {
        let variables = variables
            .into_iter()
            .filter_map(|(key, value)| Some((CString::new(key).ok()?, CString::new(value).ok()?)))
            .collect();
        self.ivars().environment.replace(variables);
    }

    /// Starts the shell in `restore`'s folder and shows its text above it. Call before the shell
    /// starts.
    pub fn set_restore(&self, restore: crate::terminal_restore::Restore) {
        if let Some(dir) = restore.folder().filter(|d| d.is_dir()) {
            self.set_working_directory(dir);
        }
        self.ivars().restore.replace(Some(restore));
    }

    /// Drops the text of a restore still waiting for the shell, keeping its folder.
    pub fn forget_pending_text(&self) {
        if let Some(restore) = self.ivars().restore.borrow_mut().as_mut() {
            restore.text.clear();
        }
    }

    /// Content waiting for the shell to start, to save again if it never did.
    pub fn pending_restore(&self) -> Option<crate::terminal_restore::Restore> {
        self.ivars().restore.borrow().clone()
    }

    /// All text in the terminal, scrollback included.
    pub fn screen_text(&self) -> Option<String> {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return None;
        }
        let point = |coord| gt::ghostty_point_s {
            tag: gt::GHOSTTY_POINT_SCREEN,
            coord,
            x: 0,
            y: 0,
        };
        let selection = gt::ghostty_selection_s {
            top_left: point(gt::GHOSTTY_POINT_COORD_TOP_LEFT),
            bottom_right: point(gt::GHOSTTY_POINT_COORD_BOTTOM_RIGHT),
            rectangle: false,
        };
        let mut text = gt::ghostty_text_s {
            tl_px_x: 0.0,
            tl_px_y: 0.0,
            offset_start: 0,
            offset_len: 0,
            text: ptr::null(),
            text_len: 0,
        };
        // SAFETY: `surface` is alive (non-null field); `text` is freed below with the same surface.
        if !unsafe { gt::ghostty_surface_read_text(surface, selection, &raw mut text) } {
            return None;
        }
        let result = (!text.text.is_null()).then(|| {
            // SAFETY: libghostty returns `text_len` bytes at `text`, valid until freed.
            let bytes =
                unsafe { std::slice::from_raw_parts(text.text.cast::<u8>(), text.text_len) };
            String::from_utf8_lossy(bytes).into_owned()
        });
        // SAFETY: Frees the text returned by ghostty_surface_read_text above, once.
        unsafe { gt::ghostty_surface_free_text(surface, &raw mut text) };
        result
    }

    /// Path of the shell's terminal device, once the shell has started.
    fn tty_path(&self) -> Option<std::path::PathBuf> {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return None;
        }
        // SAFETY: `surface` is alive; the returned string is freed below.
        let name = unsafe { gt::ghostty_surface_tty_name(surface) };
        if name.ptr.is_null() || name.len == 0 {
            return None;
        }
        // SAFETY: libghostty returns `len` bytes at `ptr`, valid until freed.
        let bytes = unsafe { std::slice::from_raw_parts(name.ptr.cast::<u8>(), name.len) };
        let path = std::path::PathBuf::from(String::from_utf8_lossy(bytes).into_owned());
        // SAFETY: Frees the string returned by ghostty_surface_tty_name, once.
        unsafe { gt::ghostty_string_free(name) };
        Some(path)
    }

    fn columns(&self) -> usize {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return 0;
        }
        // SAFETY: `surface` is alive.
        usize::from(unsafe { gt::ghostty_surface_size(surface) }.columns)
    }

    /// Writes the pending restore text to the shell's terminal device once it exists (the shell
    /// starts on libghostty's IO thread), so it shows as output before the first prompt.
    fn show_restore(&self) {
        let Some(restore) = self.ivars().restore.borrow().clone() else {
            return;
        };
        let view = self.retain();
        let generation = self.ivars().surface_generation.get();
        let tries = Cell::new(0u32);
        let block = RcBlock::new(move |timer: NonNull<NSTimer>| {
            tries.set(tries.get() + 1);
            let current = view.ivars().surface_generation.get() == generation;
            let path = current.then(|| view.tty_path()).flatten();
            if path.is_none() && current && tries.get() < RESTORE_TRIES {
                return;
            }
            // SAFETY: The timer passed to its own block is valid.
            unsafe { timer.as_ref() }.invalidate();
            view.ivars().restore.replace(None);
            if let Some(path) = path {
                crate::terminal_restore::write(&path, &restore.text, view.columns());
            }
        });
        // SAFETY: Scheduled on the main run loop, which retains the repeating timer until invalidated.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                RESTORE_POLL_SECONDS,
                true,
                &block,
            );
        }
    }

    /// Typed into the shell the next time ensure_surface starts one. Text containing NUL is dropped.
    pub fn set_initial_input(&self, text: &str) {
        self.ivars().initial_input.replace(CString::new(text).ok());
    }

    /// Whether the program inside (Claude Code, ...) reports that it is working.
    pub fn is_working(&self) -> bool {
        self.has_surface()
            && self
                .ivars()
                .working_until
                .get()
                .is_some_and(|until| Instant::now() < until)
    }

    /// Handles a progress report: updates the tab's yellow dot, and rechecks after the deadline in
    /// case reports stop arriving.
    fn set_working(&self, working: bool) {
        let was_working = self
            .ivars()
            .working_until
            .replace(working.then(|| Instant::now() + PROGRESS_TIMEOUT))
            .is_some();
        self.notify_working_changed();
        // A program that stops reporting progress is usually waiting for input.
        if was_working && !working {
            crate::window::terminal_attention::mark(self);
        }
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
                    crate::window::terminal_attention::mark(&view);
                }
            });
            // SAFETY: The block runs once on the main run loop, which retains the one-shot timer.
            unsafe {
                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                    PROGRESS_TIMEOUT.as_secs_f64() + 0.1,
                    false,
                    &block,
                );
            }
        }
    }

    fn set_shell_text(&self, is_title: bool, text: &str) {
        let changed = if is_title {
            self.ivars().title.replace(text.trim().to_owned()) != text.trim()
        } else {
            let path = std::path::PathBuf::from(text);
            self.ivars().pwd.replace(Some(path.clone())).as_ref() != Some(&path)
        };
        if changed && let Some(controller) = crate::window::controller_for_view(self) {
            controller.refresh_terminal_strip();
        }
    }

    /// The shell's title, else the name of its current folder.
    pub fn shell_title(&self) -> Option<String> {
        let title = self.ivars().title.borrow();
        if !title.is_empty() {
            return Some(title.clone());
        }
        self.ivars()
            .pwd
            .borrow()
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
    }

    pub fn shell_directory(&self) -> Option<std::path::PathBuf> {
        self.ivars().pwd.borrow().clone()
    }

    pub fn needs_attention(&self) -> bool {
        self.ivars().attention.get()
    }

    /// Returns whether the mark changed.
    pub fn set_attention(&self, on: bool) -> bool {
        self.ivars().attention.replace(on) != on
    }

    fn notify_working_changed(&self) {
        if let Some(controller) = crate::window::controller_for_view(self) {
            controller.refresh_busy_dots();
        }
    }

    pub fn destroy_surface(&self) {
        self.ivars().working_until.set(None);
        self.ivars().attention.set(false);
        self.ivars().title.borrow_mut().clear();
        self.ivars().pwd.replace(None);
        let surface = self.ivars().surface.replace(ptr::null_mut());
        if !surface.is_null() {
            // SAFETY: `surface` is non-null and was taken out of ivars, so it can't be freed twice.
            unsafe { gt::ghostty_surface_free(surface) };
        }
        self.ivars().marked.borrow_mut().clear();
    }

    fn set_focus(&self, focused: bool) {
        let surface = self.ivars().surface.get();
        if !surface.is_null() {
            // SAFETY: `surface` is non-null and owned by this view; main thread.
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
            reason = "view size in pixels is non-negative and fits in u32"
        )]
        let (width, height) = (backing.width as u32, backing.height as u32);
        // SAFETY: `surface` is non-null and owned by this view; main thread.
        unsafe {
            gt::ghostty_surface_set_size(surface, width, height);
        };
    }

    fn update_scale(&self) {
        let Some(window) = self.window() else {
            return;
        };
        // Match the scale of libghostty's layer so it isn't resampled when composited.
        // SAFETY: `layer` is null-checked; CATransaction methods and setContentsScale: are called
        // with their declared types.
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
        // SAFETY: `surface` is non-null and owned by this view; main thread.
        unsafe {
            gt::ghostty_surface_set_content_scale(
                surface,
                backing.width / frame.size.width,
                backing.height / frame.size.height,
            );
        };
        self.update_size(frame.size);
    }

    /// Tells libghostty the current display, to render at its refresh rate.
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
        // SAFETY: `surface` is non-null and owned by this view; main thread.
        unsafe { gt::ghostty_surface_set_display_id(surface, id) };
    }

    fn binding_action(&self, action: &str) {
        let surface = self.ivars().surface.get();
        if !surface.is_null() {
            // SAFETY: `surface` is non-null and owned by this view; main thread.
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
        // Pass to the IME; committed text arrives in `accumulator` via insertText.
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
            // IME commit (Enter, ...): send only the committed text, not the key. The shell may
            // have exited during IME handling, so re-read the surface.
            let surface = ivars.surface.get();
            if surface.is_null() {
                return;
            }
            for text in committed {
                if is_control_text(&text) {
                    continue;
                }
                // SAFETY: `surface` was just checked to be non-null; `text` outlives the call.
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
        // Backspace and the like during composition belong to the IME, not the terminal.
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
        // Modifiers that took part in producing the text; Control and Command never do.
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
        // SAFETY: Non-null `surface` owned by this view; main thread; `key.text` outlives the call.
        unsafe { gt::ghostty_surface_key(surface, key) }
    }

    fn sync_preedit(&self, clear_if_needed: bool) {
        let surface = self.ivars().surface.get();
        if surface.is_null() {
            return;
        }
        let marked = self.ivars().marked.borrow();
        if !marked.is_empty() {
            // SAFETY: Non-null `surface` owned by this view; main thread; `marked` stays borrowed.
            unsafe { gt::ghostty_surface_preedit(surface, marked.as_ptr().cast(), marked.len()) };
        } else if clear_if_needed {
            // SAFETY: `surface` is non-null and owned by this view; main thread.
            unsafe { gt::ghostty_surface_preedit(surface, ptr::null(), 0) };
        }
    }

    /// Where the IME candidate window goes, in screen coordinates.
    fn ime_rect(&self) -> NSRect {
        let surface = self.ivars().surface.get();
        let (mut x, mut y, mut w, mut h) = (0.0, 0.0, 0.0, 0.0);
        if !surface.is_null() {
            // SAFETY: Non-null `surface` owned by this view; main thread; outputs are locals.
            unsafe {
                gt::ghostty_surface_ime_point(
                    surface, &raw mut x, &raw mut y, &raw mut w, &raw mut h,
                );
            }
        }
        let frame = self.frame();
        // libghostty uses a top-left origin; AppKit uses bottom-left.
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
        // SAFETY: `surface` is non-null and owned by this view; main thread.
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
        // SAFETY: `surface` is non-null and owned by this view; main thread.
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
            // SAFETY: `surface` is non-null and was taken out of ivars, so it can't be freed twice.
            unsafe { gt::ghostty_surface_free(surface) };
        }
    }
}

/// Text passed to insertText / setMarkedText, which is an NSString or NSAttributedString.
fn text_of(string: &AnyObject) -> String {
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

/// Text for a key. Control characters become the character without Control (libghostty builds
/// the control code); function keys such as arrows (private-use characters) send no text.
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
    // Right-hand modifiers (NX_DEVICER*KEYMASK).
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
    /// Divider at the top of the terminal; drag vertically to resize.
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

/// Writes the settings overrides to a temporary file for libghostty to load; the user's config
/// file is untouched.
fn write_overrides() -> Option<std::ffi::CString> {
    let path = std::env::temp_dir().join(format!("noctis-ghostty-{}.conf", std::process::id()));
    std::fs::write(&path, crate::terminal_settings::config_overrides()).ok()?;
    std::ffi::CString::new(path.to_str()?).ok()
}

/// Backdrop tint opacity while active (5% shows through), slightly denser than inactive.
const BACKDROP_ACTIVE_TINT_ALPHA: f64 = 0.95;

/// Backdrop tint opacity while inactive (10% shows through).
const BACKDROP_INACTIVE_TINT_ALPHA: f64 = 0.9;

/// Blurred backdrop behind the terminal.
fn make_backdrop(
    mtm: MainThreadMarker,
    frame: NSRect,
) -> Retained<objc2_app_kit::NSVisualEffectView> {
    let backdrop = crate::ui::chrome_backdrop(mtm);
    backdrop.setFrame(frame);
    backdrop.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    crate::ui::set_translucent_backdrop_active(
        &backdrop,
        true,
        BACKDROP_ACTIVE_TINT_ALPHA,
        BACKDROP_INACTIVE_TINT_ALPHA,
    );
    backdrop
}

/// Updates the backdrop (first subview from make_panel) for the window's active state.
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

/// Creates the bottom terminal panel (backdrop and resize divider). Terminals are added with
/// `add_terminal_view`.
pub fn make_panel(mtm: MainThreadMarker, frame: NSRect) -> Retained<NSView> {
    let panel = NSView::initWithFrame(NSView::alloc(mtm), frame);
    crate::ui::round_corners(&panel, radius::PANEL);
    let width = frame.size.width;
    let height = frame.size.height;
    let backdrop = make_backdrop(mtm, NSRect::new(NSPoint::new(0.0, 0.0), frame.size));
    panel.addSubview(&backdrop);
    set_panel_appearance(&panel);
    PANELS.with(|list| list.borrow_mut().push(objc2::rc::Weak::from(&*panel)));
    // Pin to all four edges with constraints: autoresizing drifts when the panel height goes to 0
    // and back while toggling, leaving the backdrop shrunk.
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

    // SAFETY: TerminalDivider is an NSView subclass, made usable by initWithFrame:.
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
    // Pin the divider to the top with constraints too, for the same reason.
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

/// Adds a terminal to `panel`, above the backdrop and below the divider.
pub fn add_terminal_view(mtm: MainThreadMarker, panel: &NSView) -> Retained<TerminalView> {
    let size = panel.bounds().size;
    let terminal = TerminalView::new(
        mtm,
        NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(size.width, (size.height - 1.0).max(0.0)),
        ),
    );
    // layout_content sets the frame every time, so no autoresizing. During the open/close animation
    // only the panel height changes and the terminal keeps its size pinned to the top, so the shell
    // isn't sent repeated resizes.
    terminal.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
    // The part that overflows while closing is clipped by the panel's rounded corners.
    let backdrop = panel.subviews().firstObject();
    panel.addSubview_positioned_relativeTo(
        &terminal,
        objc2_app_kit::NSWindowOrderingMode::Above,
        backdrop.as_deref(),
    );
    terminal
}

/// What a ⌘-clicked link in the terminal is.
#[derive(Debug, PartialEq, Eq)]
enum TerminalLink {
    Web(url::Url),
    /// An absolute path (also `~/…` and `file://`), which may not exist.
    File(std::path::PathBuf),
    Other,
}

fn terminal_link(text: &str, home: Option<&std::path::Path>) -> TerminalLink {
    if let Ok(url) = url::Url::parse(text) {
        return match url.scheme() {
            "http" | "https" => TerminalLink::Web(url),
            "file" => url
                .to_file_path()
                .map_or(TerminalLink::Other, TerminalLink::File),
            _ => TerminalLink::Other,
        };
    }
    if text.starts_with('/') {
        return TerminalLink::File(text.into());
    }
    match (text.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => TerminalLink::File(home.join(rest)),
        _ => TerminalLink::Other,
    }
}

/// Where a file link may point: the path itself, then without a `:line` or `:line:column` at
/// its end (as compilers print them).
fn file_candidates(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut candidates = vec![path.to_path_buf()];
    let Some(text) = path.to_str() else {
        return candidates;
    };
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let mut base = text;
    for _ in 0..2 {
        match base.rsplit_once(':') {
            Some((head, tail)) if is_number(tail) && !head.is_empty() => base = head,
            _ => break,
        }
    }
    if base != text {
        candidates.push(base.into());
    }
    candidates
}

/// The text a paste confirmation shows: all of it when short, else its start, how much more
/// there is, and its end.
fn paste_preview(text: &str) -> String {
    let total = text.chars().count();
    if total <= PASTE_PREVIEW_CHARS + PASTE_TAIL_CHARS {
        return text.to_owned();
    }
    let head_end = text
        .char_indices()
        .nth(PASTE_PREVIEW_CHARS)
        .map_or(text.len(), |(i, _)| i);
    let tail_start = text
        .char_indices()
        .nth(total - PASTE_TAIL_CHARS)
        .map_or(text.len(), |(i, _)| i);
    let rest = &text[head_end..];
    format!(
        "{}\n\n{}\n\n{}",
        &text[..head_end],
        tr!(
            "terminal-paste-more",
            chars = total - PASTE_PREVIEW_CHARS,
            lines = rest.matches('\n').count()
        ),
        &text[tail_start..]
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn risky_pastes_show_the_text_and_default_to_cancel() {
        let c = super::clipboard_confirmation("rm -rf build\nls", false);
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert_eq!(c.lines, vec!["rm -rf build\nls".to_owned()]);
        let read = super::clipboard_confirmation("secret", true);
        assert_eq!(read.title, tr!("terminal-clipboard-read-title"));
    }

    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn terminal_links_open_by_kind() {
        let home = Some(Path::new("/Users/me"));
        assert!(matches!(
            terminal_link("https://example.com/", home),
            TerminalLink::Web(_)
        ));
        assert_eq!(
            terminal_link("/tmp/a.txt", home),
            TerminalLink::File(PathBuf::from("/tmp/a.txt"))
        );
        assert_eq!(
            terminal_link("~/src/main.rs", home),
            TerminalLink::File(PathBuf::from("/Users/me/src/main.rs"))
        );
        assert_eq!(
            terminal_link("file:///tmp/b", home),
            TerminalLink::File(PathBuf::from("/tmp/b"))
        );
        for other in [
            "mailto:a@example.com",
            "ssh://host",
            "src/main.rs",
            "noctis://downloads",
            "words",
        ] {
            assert_eq!(terminal_link(other, home), TerminalLink::Other, "{other}");
        }
        assert_eq!(terminal_link("~/a", None), TerminalLink::Other);
    }

    #[test]
    fn file_links_with_line_numbers_also_name_the_file() {
        let candidates = |text: &str| file_candidates(Path::new(text));
        assert_eq!(candidates("/a/b.rs"), vec![PathBuf::from("/a/b.rs")]);
        assert_eq!(
            candidates("/a/b.rs:12"),
            vec![PathBuf::from("/a/b.rs:12"), PathBuf::from("/a/b.rs")]
        );
        assert_eq!(
            candidates("/a/b.rs:12:5"),
            vec![PathBuf::from("/a/b.rs:12:5"), PathBuf::from("/a/b.rs")]
        );
        assert_eq!(candidates("/a/b.rs:x"), vec![PathBuf::from("/a/b.rs:x")]);
        assert_eq!(
            candidates("/a/b:1:2:3"),
            vec![PathBuf::from("/a/b:1:2:3"), PathBuf::from("/a/b:1")]
        );
    }

    #[test]
    fn long_pastes_show_how_much_more_and_the_end() {
        let short = "echo hi\n".repeat(10);
        assert_eq!(paste_preview(&short), short);
        let long = format!("{}{}END", "a".repeat(700), "\nb".repeat(300));
        let preview = paste_preview(&long);
        assert!(preview.starts_with(&"a".repeat(600)));
        assert!(preview.ends_with("END"));
        assert!(preview.contains(&tr!(
            "terminal-paste-more",
            chars = long.chars().count() - 600,
            lines = 300
        )));
    }
}
