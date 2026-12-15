// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS（AppKit）版のシェル。

mod cursor;
mod display_link;
mod keymap;
mod prompts;

use std::cell::{Cell, OnceCell, Ref, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use dispatch2::{DispatchObject, DispatchQueue, DispatchSource};
use display_link::DisplayLinkClock;
use noctis_engine::keyboard::{Code, Key, Location, Modifiers};
use noctis_engine::{
    Browser, BrowserConfig, BrowserEvents, CursorKind, EditAction, ImeComposition, KeyInput,
    MouseButton, PhysicalSize, Point, Prompt, PromptId, Rect, ScrollUnit, TabId, Url, Waker,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSCursor, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem,
    NSSegmentDistribution, NSSegmentSwitchTracking, NSSegmentedControl, NSTextField,
    NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSNotification, NSObject,
    NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString, NSUInteger,
};
use raw_window_handle::{
    AppKitDisplayHandle, AppKitWindowHandle, DisplayHandle, RawDisplayHandle, RawWindowHandle,
    WindowHandle,
};

const INITIAL_WIDTH: f64 = 1200.0;
const INITIAL_HEIGHT: f64 = 800.0;
const TOOLBAR_HEIGHT: f64 = 36.0;
const TAB_BAR_HEIGHT: f64 = 28.0;
const ADDRESS_BAR_HEIGHT: f64 = 24.0;
const MARGIN: f64 = 8.0;

thread_local! {
    /// Servo からの wake をメインスレッドで受け取るための参照。
    static APP_DELEGATE: RefCell<Option<Retained<AppDelegate>>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Ivars {
    window: OnceCell<Retained<NSWindow>>,
    address_bar: OnceCell<Retained<NSTextField>>,
    tab_bar: OnceCell<Retained<NSSegmentedControl>>,
    /// タブの表示順と、タブバー・アドレスバーに出す情報
    tabs: RefCell<Vec<TabInfo>>,
    active_tab: Cell<Option<TabId>>,
    content_view: OnceCell<Retained<ContentView>>,
    browser: RefCell<Option<Browser>>,
    /// ページが最後に要求したカーソル
    cursor: Cell<CursorKind>,
    /// NSCursor::hide を呼んだ状態か（hide / unhide は対にする必要がある）
    cursor_hidden: Cell<bool>,
    /// マウスが描画領域の中にあるか
    mouse_inside: Cell<bool>,
    /// 編集可能な要素にフォーカスがあるときの要素の位置（IME の有効化と候補ウィンドウの位置に使う）
    input_method_area: Cell<Option<Rect>>,
    /// ポップアップメニューで選ばれた項目の tag
    menu_choice: Cell<Option<isize>>,
    /// 表示中のシート（ページ側から取り消されたときに閉じる）
    sheets: RefCell<HashMap<PromptId, Retained<NSWindow>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAppDelegate"]
    #[ivars = Ivars]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            self.open_window();
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &NSNotification) {
            // Servo の終了処理（Cookie などの書き出し）を完了させる
            let browser = self.ivars().browser.borrow_mut().take();
            if let Some(browser) = browser {
                browser.shutdown();
            }
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for AppDelegate {
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            self.sync_size();
        }

        #[unsafe(method(windowDidChangeBackingProperties:))]
        fn window_did_change_backing_properties(&self, _notification: &NSNotification) {
            if let (Some(browser), Some(window)) = (self.browser(), self.ivars().window.get()) {
                browser.set_hidpi_scale(window.backingScaleFactor() as f32);
            }
            self.sync_size();
        }
    }

    impl AppDelegate {
        #[unsafe(method(addressEntered:))]
        fn address_entered(&self, sender: &NSTextField) {
            let input = sender.stringValue().to_string();
            if let (Some(url), Some(browser)) =
                (noctis_core::resolve_location(&input), self.browser())
            {
                sender.setStringValue(&NSString::from_str(url.as_str()));
                browser.load(url);
                if let (Some(window), Some(view)) = (self.ivars().window.get(), self.ivars().content_view.get()) {
                    window.makeFirstResponder(Some(view));
                }
            }
        }

        #[unsafe(method(newTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(browser) = self.browser() {
                browser.open_tab(Url::parse("about:blank").expect("valid URL"));
            }
            if let Some(field) = self.ivars().address_bar.get() {
                // SAFETY: メインスレッドから、ウィンドウに追加済みのテキストフィールドに対して呼ぶ。
                unsafe { field.selectText(None) };
            }
        }

        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            let active = self.ivars().active_tab.get();
            if let (Some(browser), Some(tab)) = (self.browser(), active) {
                browser.close_tab(tab);
            }
        }

        #[unsafe(method(tabSelected:))]
        fn tab_selected(&self, sender: &NSSegmentedControl) {
            let index = sender.selectedSegment();
            self.activate_tab_at(index);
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

        #[unsafe(method(promptMenuItemChosen:))]
        fn prompt_menu_item_chosen(&self, sender: &NSMenuItem) {
            self.ivars().menu_choice.set(Some(sender.tag()));
        }

        #[unsafe(method(focusAddressBar:))]
        fn focus_address_bar(&self, _sender: Option<&AnyObject>) {
            if let Some(field) = self.ivars().address_bar.get() {
                // SAFETY: メインスレッドから、ウィンドウに追加済みのテキストフィールドに対して呼ぶ。
                unsafe { field.selectText(None) };
            }
        }

        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            if let Some(browser) = self.browser() {
                browser.go_back();
            }
        }

        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if let Some(browser) = self.browser() {
                browser.go_forward();
            }
        }

        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            if let Some(browser) = self.browser() {
                browser.reload();
            }
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        unsafe { msg_send![super(this), init] }
    }

    fn open_window(&self) {
        let mtm = self.mtm();
        let ivars = self.ivars();

        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(INITIAL_WIDTH, INITIAL_HEIGHT),
                ),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str("noctis"));
        window.setDelegate(Some(ProtocolObject::from_ref(self)));
        window.center();

        let root = window.contentView().expect("window has a content view");
        let bounds = root.bounds();

        // アドレスバー（上端に固定、横方向に伸縮）
        let address_bar = NSTextField::textFieldWithString(&NSString::from_str(""), mtm);
        address_bar.setFrame(NSRect::new(
            NSPoint::new(
                MARGIN,
                bounds.size.height - TOOLBAR_HEIGHT + (TOOLBAR_HEIGHT - ADDRESS_BAR_HEIGHT) / 2.0,
            ),
            NSSize::new(bounds.size.width - MARGIN * 2.0, ADDRESS_BAR_HEIGHT),
        ));
        address_bar.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        address_bar.setPlaceholderString(Some(&NSString::from_str("URL を入力、または検索")));
        unsafe {
            address_bar.setTarget(Some(self));
            address_bar.setAction(Some(sel!(addressEntered:)));
        }
        root.addSubview(&address_bar);

        // タブバー（アドレスバーの下）
        let tab_bar = NSSegmentedControl::new(mtm);
        tab_bar.setFrame(NSRect::new(
            NSPoint::new(
                MARGIN,
                bounds.size.height - TOOLBAR_HEIGHT - TAB_BAR_HEIGHT + 2.0,
            ),
            NSSize::new(bounds.size.width - MARGIN * 2.0, TAB_BAR_HEIGHT - 4.0),
        ));
        tab_bar.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        tab_bar.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
        tab_bar.setSegmentDistribution(NSSegmentDistribution::FillEqually);
        unsafe {
            tab_bar.setTarget(Some(self));
            tab_bar.setAction(Some(sel!(tabSelected:)));
        }
        root.addSubview(&tab_bar);
        let _ = ivars.tab_bar.set(tab_bar);

        // Servo の描画先（残りの領域すべて）
        let content_view = ContentView::new(
            mtm,
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(
                    bounds.size.width,
                    bounds.size.height - TOOLBAR_HEIGHT - TAB_BAR_HEIGHT,
                ),
            ),
        );
        content_view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        root.addSubview(&content_view);

        window.makeKeyAndOrderFront(None);

        let initial_url = std::env::args()
            .nth(1)
            .and_then(|arg| noctis_core::resolve_location(&arg))
            .unwrap_or_else(|| Url::parse(noctis_core::DEFAULT_HOME).expect("valid default URL"));
        address_bar.setStringValue(&NSString::from_str(initial_url.as_str()));

        let _ = ivars.window.set(window.clone());
        let _ = ivars.address_bar.set(address_bar.clone());
        let events = Rc::new(UiEvents);

        // SAFETY: content_view はウィンドウに追加済みで、self（ひいては Browser）より長く生存する。
        let display_handle = unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::AppKit(AppKitDisplayHandle::new()))
        };
        let window_handle = unsafe {
            WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(
                NonNull::from(&*content_view).cast(),
            )))
        };

        let browser = Browser::new(
            display_handle,
            window_handle,
            BrowserConfig {
                size: backing_size(&content_view),
                hidpi_scale: window.backingScaleFactor() as f32,
                waker: Arc::new(MainQueueWaker::default()),
                frame_clock: Some(DisplayLinkClock::new(&content_view, pump_app)),
                events,
                url: initial_url,
                data_dir: data_dir(),
                devtools: devtools_address(),
            },
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let _ = ivars.content_view.set(content_view);
        *ivars.browser.borrow_mut() = Some(browser);
        // 起動時はページにフォーカスを置く（アドレスバーにあると「入力中」扱いで URL が更新されない）
        if let Some(view) = ivars.content_view.get() {
            window.makeFirstResponder(Some(view));
        }
        self.refresh_active_tab_info(true);

        self.pump();
    }

    // --- タブ ---

    fn activate_tab_at(&self, index: isize) {
        let tab = usize::try_from(index)
            .ok()
            .and_then(|i| self.ivars().tabs.borrow().get(i).map(|t| t.id));
        if let (Some(tab), Some(browser)) = (tab, self.browser()) {
            browser.activate_tab(tab);
        }
    }

    fn activate_relative_tab(&self, offset: isize) {
        let tabs = self.ivars().tabs.borrow();
        let count = tabs.len() as isize;
        let current = self
            .ivars()
            .active_tab
            .get()
            .and_then(|id| tabs.iter().position(|t| t.id == id));
        drop(tabs);
        if let Some(current) = current
            && count > 0
        {
            self.activate_tab_at((current as isize + offset).rem_euclid(count));
        }
    }

    fn tab_opened(&self, tab: TabId) {
        self.ivars().tabs.borrow_mut().push(TabInfo {
            id: tab,
            title: None,
            url: None,
        });
        self.refresh_tab_bar();
    }

    fn tab_closed(&self, tab: TabId) {
        self.ivars().tabs.borrow_mut().retain(|t| t.id != tab);
        if self.ivars().active_tab.get() == Some(tab) {
            self.ivars().active_tab.set(None);
        }
        self.refresh_tab_bar();
        // 最後のタブを閉じたらウィンドウを閉じる（アプリも終了する）
        if self.ivars().tabs.borrow().is_empty()
            && let Some(window) = self.ivars().window.get()
        {
            window.performClose(None);
        }
    }

    fn tab_activated(&self, tab: TabId) {
        self.ivars().active_tab.set(Some(tab));
        self.refresh_tab_bar();
        // タブを切り替えたら、入力中でもアドレスバーをそのタブの URL にする
        self.refresh_active_tab_info(true);
    }

    fn tab_url_changed(&self, tab: TabId, url: &Url) {
        if let Some(info) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
        {
            info.url = Some(url.clone());
        }
        if self.ivars().active_tab.get() == Some(tab) {
            self.refresh_active_tab_info(false);
        }
    }

    fn tab_title_changed(&self, tab: TabId, title: Option<&str>) {
        if let Some(info) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
        {
            info.title = title.filter(|t| !t.is_empty()).map(str::to_owned);
        }
        self.refresh_tab_bar();
        if self.ivars().active_tab.get() == Some(tab) {
            self.refresh_active_tab_info(false);
        }
    }

    fn refresh_tab_bar(&self) {
        let Some(tab_bar) = self.ivars().tab_bar.get() else {
            return;
        };
        let tabs = self.ivars().tabs.borrow();
        tab_bar.setSegmentCount(tabs.len() as isize);
        for (i, info) in tabs.iter().enumerate() {
            let label = info.label();
            tab_bar.setLabel_forSegment(&NSString::from_str(&label), i as isize);
            tab_bar.setToolTip_forSegment(Some(&NSString::from_str(&label)), i as isize);
        }
        if let Some(index) = self
            .ivars()
            .active_tab
            .get()
            .and_then(|id| tabs.iter().position(|t| t.id == id))
        {
            tab_bar.setSelectedSegment(index as isize);
        }
    }

    /// 表示中のタブの URL とタイトルをアドレスバーとウィンドウタイトルに反映する。
    /// `force` が false のときは、入力中のアドレスバーを上書きしない。
    fn refresh_active_tab_info(&self, force: bool) {
        let Some(active) = self.ivars().active_tab.get() else {
            return;
        };
        let (url, title) = {
            let tabs = self.ivars().tabs.borrow();
            let Some(info) = tabs.iter().find(|t| t.id == active) else {
                return;
            };
            (info.url.clone(), info.title.clone())
        };
        // ページから開かれたタブは、最初の読み込みで URL 変更が通知されないことがあるため WebView に問い合わせる
        let url = self
            .browser()
            .and_then(|browser| browser.tab_url(active))
            .or(url);
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(title.as_deref().unwrap_or("noctis")));
        }
        if let Some(address_bar) = self.ivars().address_bar.get()
            && (force || address_bar.currentEditor().is_none())
        {
            let text = url
                .as_ref()
                .filter(|u| u.as_str() != "about:blank")
                .map(|u| u.to_string())
                .unwrap_or_default();
            address_bar.setStringValue(&NSString::from_str(&text));
        }
    }

    fn set_cursor(&self, kind: CursorKind) {
        self.ivars().cursor.set(kind);
        if self.ivars().mouse_inside.get() {
            self.apply_cursor();
        }
    }

    fn apply_cursor(&self) {
        let ivars = self.ivars();
        match cursor::ns_cursor(ivars.cursor.get()) {
            Some(cursor) => {
                if ivars.cursor_hidden.replace(false) {
                    NSCursor::unhide();
                }
                cursor.set();
            }
            None => {
                if !ivars.cursor_hidden.replace(true) {
                    NSCursor::hide();
                }
            }
        }
    }

    fn set_mouse_inside(&self, inside: bool) {
        self.ivars().mouse_inside.set(inside);
        if !inside && self.ivars().cursor_hidden.replace(false) {
            NSCursor::unhide();
        }
    }

    fn set_input_method_area(&self, area: Option<Rect>) {
        self.ivars().input_method_area.set(area);
        if area.is_none()
            && let Some(view) = self.ivars().content_view.get()
        {
            // フォーカスが外れたら変換中の文字列を破棄する
            view.ivars().marked_text.borrow_mut().clear();
            if let Some(context) = view.inputContext() {
                context.discardMarkedText();
            }
        }
    }

    fn browser(&self) -> Option<Ref<'_, Browser>> {
        Ref::filter_map(self.ivars().browser.borrow(), Option::as_ref).ok()
    }

    fn sync_size(&self) {
        if let (Some(browser), Some(view)) = (self.browser(), self.ivars().content_view.get()) {
            browser.resize(backing_size(view));
        }
    }

    fn pump(&self) {
        if let Some(browser) = self.browser() {
            browser.pump();
        }
    }
}

define_class!(
    /// Servo の描画先。マウス・スクロール入力を Servo へ渡す。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisContentView"]
    #[ivars = ContentIvars]
    struct ContentView;

    impl ContentView {
        /// 左上原点にして Servo の座標系と揃える
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        /// 非アクティブなウィンドウでも最初のクリックをページへ渡す
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            self.send_button(event, MouseButton::Primary, true);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.send_button(event, MouseButton::Primary, false);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.send_button(event, MouseButton::Secondary, true);
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.send_button(event, MouseButton::Secondary, false);
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.send_button(event, other_button(event), true);
        }

        #[unsafe(method(otherMouseUp:))]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.send_button(event, other_button(event), false);
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            with_browser(|browser| browser.set_focused(true));
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            with_browser(|browser| browser.set_focused(false));
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let ivars = self.ivars();
            ivars.suppress_key_up.set(false);
            if ime_enabled() {
                // IME に渡し、変換・確定に使われたかを insertText: / setMarkedText: で記録する
                let was_composing = !ivars.marked_text.borrow().is_empty();
                ivars.ime_handled.set(false);
                *ivars.current_key_event.borrow_mut() = Some(event.retain());
                self.interpretKeyEvents(&NSArray::from_slice(&[event]));
                ivars.current_key_event.borrow_mut().take();
                let composing = !ivars.marked_text.borrow().is_empty();
                if ivars.ime_handled.get() || was_composing || composing {
                    // 変換中のキー操作はページへ送らない（キーアップも送らない）
                    ivars.suppress_key_up.set(was_composing || composing);
                    return;
                }
            }
            self.send_key(event, true);
        }

        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            if self.ivars().suppress_key_up.replace(false) {
                return;
            }
            self.send_key(event, false);
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            if let Some((key, pressed)) = keymap::modifier_key_state(event) {
                let key_code = event.keyCode();
                let input = KeyInput {
                    pressed,
                    key,
                    code: keymap::code(key_code),
                    location: keymap::location(key_code),
                    modifiers: keymap::modifiers(event.modifierFlags()),
                    repeat: false,
                };
                with_browser(|browser| browser.key(input));
            }
        }

        // 編集メニュー（レスポンダチェーン経由で呼ばれる）
        #[unsafe(method(copy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            with_browser(|browser| browser.edit(EditAction::Copy));
        }

        #[unsafe(method(cut:))]
        fn cut(&self, _sender: Option<&AnyObject>) {
            with_browser(|browser| browser.edit(EditAction::Cut));
        }

        #[unsafe(method(paste:))]
        fn paste(&self, _sender: Option<&AnyObject>) {
            with_browser(|browser| browser.edit(EditAction::Paste));
        }

        // Servo 0.6 の EditingAction は Copy / Cut / Paste のみのため、
        // 全選択・取り消し・やり直しは対応するショートカットキーとして送る
        #[unsafe(method(selectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            send_shortcut("a", Code::KeyA, Modifiers::META);
        }

        #[unsafe(method(undo:))]
        fn undo(&self, _sender: Option<&AnyObject>) {
            send_shortcut("z", Code::KeyZ, Modifiers::META);
        }

        #[unsafe(method(redo:))]
        fn redo(&self, _sender: Option<&AnyObject>) {
            send_shortcut("z", Code::KeyZ, Modifiers::META | Modifiers::SHIFT);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.send_move(event);
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            if let Some(delegate) = app_delegate() {
                delegate.set_mouse_inside(true);
            }
            self.send_move(event);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            if let Some(delegate) = app_delegate() {
                delegate.set_mouse_inside(false);
            }
            with_browser(|browser| browser.mouse_left());
        }

        /// トラッキング領域に入ったときなど、AppKit がカーソルの再設定を求めてくる
        #[unsafe(method(cursorUpdate:))]
        fn cursor_update(&self, _event: &NSEvent) {
            if let Some(delegate) = app_delegate() {
                delegate.apply_cursor();
            }
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify_with_event(&self, event: &NSEvent) {
            let point = self.device_point(event);
            let magnification = event.magnification() as f32;
            with_browser(|browser| browser.pinch_zoom(point, magnification));
        }

        #[unsafe(method(smartMagnifyWithEvent:))]
        fn smart_magnify_with_event(&self, event: &NSEvent) {
            let point = self.device_point(event);
            with_browser(|browser| browser.toggle_smart_zoom(point));
        }

        /// 3 本指スワイプ（トラックパッド）・Magic Mouse のスワイプで戻る / 進む
        #[unsafe(method(swipeWithEvent:))]
        fn swipe_with_event(&self, event: &NSEvent) {
            let dx = event.deltaX();
            with_browser(|browser| {
                if dx > 0.0 {
                    browser.go_back();
                } else if dx < 0.0 {
                    browser.go_forward();
                }
            });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.send_move(event);
        }

        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.send_move(event);
        }

        #[unsafe(method(otherMouseDragged:))]
        fn other_mouse_dragged(&self, event: &NSEvent) {
            self.send_move(event);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let point = self.device_point(event);
            let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
            let (dx, dy, unit) = if event.hasPreciseScrollingDeltas() {
                // scrollingDelta はポイント単位なのでデバイスピクセルへ換算する
                let scale = self.scale();
                (dx * scale, dy * scale, ScrollUnit::Pixel)
            } else {
                (dx, dy, ScrollUnit::Line)
            };
            with_browser(|browser| browser.scroll(point, dx, dy, unit));
        }
    }

    /// IME とのやり取り。変換中の文字列は Servo の composition イベントとして送る。
    unsafe impl NSTextInputClient for ContentView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, string: &AnyObject, _replacement_range: NSRange) {
            let text = text_of(string);
            let ivars = self.ivars();
            let was_composing = !ivars.marked_text.borrow().is_empty();
            ivars.marked_text.borrow_mut().clear();
            ivars.ime_handled.set(true);

            if was_composing {
                with_browser(|browser| browser.ime(ImeComposition::End(text)));
            } else if let Some(event) = ivars.current_key_event.borrow().clone() {
                // 変換を経ない入力（直接入力・Option 併用の記号など）は、確定文字を持つキー入力として送る
                let key_code = event.keyCode();
                let input = KeyInput {
                    pressed: true,
                    key: Key::Character(text),
                    code: keymap::code(key_code),
                    location: keymap::location(key_code),
                    modifiers: keymap::modifiers(event.modifierFlags()),
                    repeat: event.isARepeat(),
                };
                with_browser(|browser| browser.key(input));
            } else {
                // 文字ビューアなど、キー入力を伴わない挿入
                with_browser(|browser| {
                    browser.ime(ImeComposition::Start);
                    browser.ime(ImeComposition::End(text));
                });
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command_by_selector(&self, _selector: Sel) {
            // Enter・矢印・Backspace など。ime_handled を立てないことで、keyDown: が通常のキー入力として送る
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(
            &self,
            string: &AnyObject,
            _selected_range: NSRange,
            _replacement_range: NSRange,
        ) {
            let text = text_of(string);
            let ivars = self.ivars();
            let was_composing = !ivars.marked_text.borrow().is_empty();
            ivars.ime_handled.set(true);
            if text.is_empty() {
                ivars.marked_text.borrow_mut().clear();
                if was_composing {
                    with_browser(|browser| browser.ime(ImeComposition::End(String::new())));
                }
                return;
            }
            *ivars.marked_text.borrow_mut() = text.clone();
            with_browser(|browser| {
                if !was_composing {
                    browser.ime(ImeComposition::Start);
                }
                browser.ime(ImeComposition::Update(text));
            });
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            let text = std::mem::take(&mut *self.ivars().marked_text.borrow_mut());
            if !text.is_empty() {
                with_browser(|browser| browser.ime(ImeComposition::End(text)));
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            let len = self.ivars().marked_text.borrow().encode_utf16().count();
            NSRange::new(len, 0)
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let len = self.ivars().marked_text.borrow().encode_utf16().count();
            if len == 0 {
                NSRange::new(NSNotFound as usize, 0)
            } else {
                NSRange::new(0, len)
            }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            !self.ivars().marked_text.borrow().is_empty()
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn attributed_substring(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        /// 変換候補ウィンドウの位置。編集中の要素の位置（スクリーン座標）を返す。
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect_for_character_range(
            &self,
            _range: NSRange,
            _actual_range: *mut NSRange,
        ) -> NSRect {
            let Some(area) = app_delegate().and_then(|d| d.ivars().input_method_area.get()) else {
                return NSRect::ZERO;
            };
            let scale = self.scale();
            let local = NSRect::new(
                NSPoint::new(area.x as f64 / scale, area.y as f64 / scale),
                NSSize::new(area.width as f64 / scale, area.height as f64 / scale),
            );
            let in_window = self.convertRect_toView(local, None);
            match self.window() {
                Some(window) => window.convertRectToScreen(in_window),
                None => NSRect::ZERO,
            }
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> NSUInteger {
            NSNotFound as NSUInteger
        }
    }
);

/// IME（NSTextInputClient）の状態。
#[derive(Default)]
struct ContentIvars {
    /// 変換中の文字列（空なら変換していない）
    marked_text: RefCell<String>,
    /// keyDown: の処理中に IME が文字の確定・変換を行ったか
    ime_handled: Cell<bool>,
    /// 変換に使われたキーの keyUp: を送らない
    suppress_key_up: Cell<bool>,
    /// interpretKeyEvents: に渡している keyDown: のイベント
    current_key_event: RefCell<Option<Retained<NSEvent>>>,
}

impl ContentView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ContentIvars::default());
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // ホバー（mouseMoved:）・出入り・カーソル更新を受け取る。
        // InVisibleRect によりリサイズしても領域を作り直す必要はない。
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::CursorUpdate
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                <NSTrackingArea as objc2::AnyThread>::alloc(),
                NSRect::ZERO,
                options,
                Some(&view),
                None,
            )
        };
        view.addTrackingArea(&area);
        view
    }

    fn scale(&self) -> f64 {
        self.window().map_or(1.0, |w| w.backingScaleFactor())
    }

    fn device_point(&self, event: &NSEvent) -> Point {
        let local = self.convertPoint_fromView(event.locationInWindow(), None);
        let scale = self.scale();
        Point {
            x: (local.x * scale) as f32,
            y: (local.y * scale) as f32,
        }
    }

    fn send_key(&self, event: &NSEvent, pressed: bool) {
        let key_code = event.keyCode();
        let input = KeyInput {
            pressed,
            key: keymap::key(event),
            code: keymap::code(key_code),
            location: keymap::location(key_code),
            modifiers: keymap::modifiers(event.modifierFlags()),
            repeat: pressed && event.isARepeat(),
        };
        with_browser(|browser| browser.key(input));
    }

    fn send_move(&self, event: &NSEvent) {
        let point = self.device_point(event);
        with_browser(|browser| browser.mouse_move(point));
    }

    fn send_button(&self, event: &NSEvent, button: MouseButton, pressed: bool) {
        let point = self.device_point(event);
        with_browser(|browser| {
            // Servo 側のホバー位置をクリック位置に合わせてからボタンを送る
            browser.mouse_move(point);
            browser.mouse_button(point, button, pressed);
        });
    }
}

fn other_button(event: &NSEvent) -> MouseButton {
    match event.buttonNumber() {
        2 => MouseButton::Auxiliary,
        3 => MouseButton::Back,
        4 => MouseButton::Forward,
        n => MouseButton::Other(n.clamp(0, u16::MAX as isize) as u16),
    }
}

/// メニュー操作を、対応するショートカットキーの押下・解放としてページへ送る。
fn send_shortcut(character: &str, code: Code, modifiers: Modifiers) {
    with_browser(|browser| {
        for pressed in [true, false] {
            browser.key(KeyInput {
                pressed,
                key: Key::Character(character.to_owned()),
                code,
                location: Location::Standard,
                modifiers,
                repeat: false,
            });
        }
    });
}

/// ページの編集可能な要素にフォーカスがあり、IME に入力を渡すべきか。
fn ime_enabled() -> bool {
    app_delegate().is_some_and(|d| d.ivars().input_method_area.get().is_some())
}

/// insertText: / setMarkedText: に渡される NSString または NSAttributedString の文字列。
fn text_of(object: &AnyObject) -> String {
    if let Some(attributed) = object.downcast_ref::<NSAttributedString>() {
        attributed.string().to_string()
    } else if let Some(string) = object.downcast_ref::<NSString>() {
        string.to_string()
    } else {
        String::new()
    }
}

fn app_delegate() -> Option<Retained<AppDelegate>> {
    APP_DELEGATE.with(|d| d.borrow().clone())
}

fn with_browser(f: impl FnOnce(&Browser)) {
    if let Some(delegate) = app_delegate()
        && let Some(browser) = delegate.browser()
    {
        f(&browser);
    }
}

/// 環境変数 `NOCTIS_DEVTOOLS` があれば devtools サーバーを起動する。
/// 値が空か `1` なら既定の 127.0.0.1:7000、それ以外は待ち受けアドレス（例: `127.0.0.1:6000`）。
fn devtools_address() -> Option<String> {
    let value = std::env::var("NOCTIS_DEVTOOLS").ok()?;
    Some(if value.is_empty() || value == "1" {
        String::new()
    } else {
        value
    })
}

/// プロファイルの保存先。バンドル ID が決まるまでは `noctis` ディレクトリを使う。
/// `NOCTIS_TEMPORARY_PROFILE=1` で一時プロファイル（終了時に破棄）になる。
fn data_dir() -> Option<PathBuf> {
    if std::env::var_os("NOCTIS_TEMPORARY_PROFILE").is_some() {
        return None;
    }
    std::env::home_dir().map(|home| home.join("Library/Application Support/noctis"))
}

fn backing_size(view: &NSView) -> PhysicalSize<u32> {
    let rect = view.convertRectToBacking(view.bounds());
    PhysicalSize::new(
        rect.size.width.max(1.0) as u32,
        rect.size.height.max(1.0) as u32,
    )
}

/// タブの表示用情報。
struct TabInfo {
    id: TabId,
    title: Option<String>,
    url: Option<Url>,
}

impl TabInfo {
    fn label(&self) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        match &self.url {
            Some(url) if url.as_str() != "about:blank" => {
                url.host_str().unwrap_or(url.as_str()).to_owned()
            }
            _ => "新しいタブ".to_owned(),
        }
    }
}

/// engine からの通知を AppDelegate へ渡す。
struct UiEvents;

impl BrowserEvents for UiEvents {
    fn url_changed(&self, tab: TabId, url: &Url) {
        if let Some(delegate) = app_delegate() {
            delegate.tab_url_changed(tab, url);
        }
    }

    fn title_changed(&self, tab: TabId, title: Option<&str>) {
        if let Some(delegate) = app_delegate() {
            delegate.tab_title_changed(tab, title);
        }
    }

    fn tab_opened(&self, tab: TabId) {
        if let Some(delegate) = app_delegate() {
            delegate.tab_opened(tab);
        }
    }

    fn tab_closed(&self, tab: TabId) {
        if let Some(delegate) = app_delegate() {
            delegate.tab_closed(tab);
        }
    }

    fn tab_activated(&self, tab: TabId) {
        if let Some(delegate) = app_delegate() {
            delegate.tab_activated(tab);
        }
    }

    fn devtools_started(&self, port: u16) {
        eprintln!("devtools: Firefox の about:debugging から localhost:{port} に接続できます");
    }

    fn show_prompt(&self, id: PromptId, prompt: Prompt) {
        // Servo の処理中にシートやメニュー（入れ子のランループ）を開かないよう、処理が戻ってから表示する
        DispatchQueue::main().exec_async(move || {
            if let Some(delegate) = app_delegate() {
                delegate.present_prompt(id, prompt);
            }
        });
    }

    fn input_method_changed(&self, area: Option<Rect>) {
        if let Some(delegate) = app_delegate() {
            delegate.set_input_method_area(area);
        }
    }

    fn hide_prompt(&self, id: PromptId) {
        DispatchQueue::main().exec_async(move || {
            if let Some(delegate) = app_delegate() {
                delegate.dismiss_prompt(id);
            }
        });
    }

    fn cursor_changed(&self, cursor: CursorKind) {
        if let Some(delegate) = app_delegate() {
            delegate.set_cursor(cursor);
        }
    }
}

/// Servo の wake をメインキューへ転送する。連続した wake は 1 回にまとめる。
#[derive(Default)]
struct MainQueueWaker {
    pending: Arc<AtomicBool>,
}

impl Waker for MainQueueWaker {
    fn wake(&self) {
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = self.pending.clone();
        DispatchQueue::main().exec_async(move || {
            pending.store(false, Ordering::Release);
            pump_app();
        });
    }
}

/// メインスレッドで Servo のイベント処理と描画を進める。
fn pump_app() {
    let delegate = APP_DELEGATE.with(|d| d.borrow().clone());
    if let Some(delegate) = delegate {
        delegate.pump();
    }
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

    let main = NSMenu::new(mtm);
    main.addItem(&submenu(
        mtm,
        "noctis",
        &[item(mtm, "noctis を終了", Some(sel!(terminate:)), "q")],
    ));
    let next_tab = item(mtm, "次のタブを表示", Some(sel!(selectNextTab:)), "]");
    next_tab
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    let previous_tab = item(mtm, "前のタブを表示", Some(sel!(selectPreviousTab:)), "[");
    previous_tab
        .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    let mut tab_items = vec![
        item(mtm, "新規タブ", Some(sel!(newTab:)), "t"),
        item(mtm, "タブを閉じる", Some(sel!(closeTab:)), "w"),
        NSMenuItem::separatorItem(mtm),
        next_tab,
        previous_tab,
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
        tab_items.push(entry);
    }
    main.addItem(&submenu(mtm, "ファイル", &tab_items));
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
        ],
    ));
    main.addItem(&submenu(
        mtm,
        "表示",
        &[
            item(mtm, "場所を開く", Some(sel!(focusAddressBar:)), "l"),
            item(mtm, "再読み込み", Some(sel!(reloadPage:)), "r"),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "戻る", Some(sel!(goBack:)), "["),
            item(mtm, "進む", Some(sel!(goForward:)), "]"),
        ],
    ));
    main
}

/// SIGTERM / SIGINT を受けたら通常のアプリ終了（applicationWillTerminate: を経由）に回す。
/// 直接プロセスが終わると Servo の終了処理が走らず、Cookie などが保存されないため。
fn install_termination_signal_handlers() {
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    const SIG_IGN: usize = 1;
    unsafe extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }

    extern "C" fn on_signal(_context: *mut std::ffi::c_void) {
        if let Some(mtm) = MainThreadMarker::new() {
            if let Some(delegate) = app_delegate() {
                delegate.dismiss_all_prompts();
            }
            NSApplication::sharedApplication(mtm).terminate(None);
        }
    }

    for signum in [SIGINT, SIGTERM] {
        // SAFETY: 既定の動作（即時終了）を無効にし、dispatch source で受け取る。
        unsafe { signal(signum, SIG_IGN) };
        let source = unsafe {
            DispatchSource::new(
                (&raw const dispatch2::_dispatch_source_type_signal).cast_mut(),
                signum as usize,
                0,
                Some(DispatchQueue::main()),
            )
        };
        source.set_event_handler_f(on_signal);
        source.resume();
        // アプリの生存期間中ずっと使うため解放しない
        std::mem::forget(source);
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    install_termination_signal_handlers();
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&build_main_menu(mtm)));

    let delegate = AppDelegate::new(mtm);
    APP_DELEGATE.with(|d| *d.borrow_mut() = Some(delegate.clone()));
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    app.activate();
    app.run();
}
