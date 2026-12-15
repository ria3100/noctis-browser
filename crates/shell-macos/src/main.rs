// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS（AppKit + WebKit）版のブラウザ。
//!
//! タブごとに WKWebView を 1 つ持ち、表示中のタブ以外は非表示にする。
//! キー入力・IME・スクロール・カーソル・コンテキストメニュー・`<select>` などは WKWebView が処理する。

mod prompts;

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSEventModifierFlags, NSMenu, NSMenuItem, NSSegmentDistribution,
    NSSegmentSwitchTracking, NSSegmentedControl, NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{
    NSBundle, NSError, NSKeyValueObservingOptions, NSNotification, NSNumber, NSObject,
    NSObjectNSKeyValueCoding, NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint,
    NSRect, NSSize, NSString, NSURL, NSURLRequest,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationDelegate, WKUIDelegate, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore, WKWindowFeatures,
};
use url::Url;

const INITIAL_WIDTH: f64 = 1200.0;
const INITIAL_HEIGHT: f64 = 800.0;
const TOOLBAR_HEIGHT: f64 = 36.0;
const TAB_BAR_HEIGHT: f64 = 28.0;
const ADDRESS_BAR_HEIGHT: f64 = 24.0;
const MARGIN: f64 = 8.0;

/// KVO で監視する WKWebView のプロパティ
const OBSERVED_KEYS: [&str; 2] = ["title", "URL"];

/// ページの拡大率の段階（Safari と同じ）
const ZOOM_LEVELS: [f64; 13] = [
    0.5, 0.63, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0,
];

thread_local! {
    static APP_DELEGATE: RefCell<Option<Retained<AppDelegate>>> = const { RefCell::new(None) };
}

type TabId = u64;

struct Tab {
    id: TabId,
    web_view: Retained<WKWebView>,
}

#[derive(Default)]
struct Ivars {
    window: OnceCell<Retained<NSWindow>>,
    address_bar: OnceCell<Retained<NSTextField>>,
    tab_bar: OnceCell<Retained<NSSegmentedControl>>,
    /// WKWebView を並べる領域（ツールバーとタブバーの下）
    container: OnceCell<Retained<NSView>>,
    /// 全タブで共有する設定（Cookie などの保存先を含む）
    configuration: OnceCell<Retained<WKWebViewConfiguration>>,
    /// タブ（表示順）
    tabs: RefCell<Vec<Tab>>,
    active_tab: Cell<Option<TabId>>,
    next_tab_id: Cell<TabId>,
    /// 表示中のシート（ページからのダイアログ）。タブを閉じるときに応答する
    sheets: RefCell<Vec<Retained<NSWindow>>>,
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

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl WKNavigationDelegate for AppDelegate {
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            show_error_page(web_view, error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            show_error_page(web_view, error);
        }

        /// Web コンテンツのプロセスが落ちた。タブを残したまま再読み込みする。
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, web_view: &WKWebView) {
            unsafe { web_view.reload() };
        }
    }

    unsafe impl WKUIDelegate for AppDelegate {
        /// target=_blank や window.open。渡された設定で WKWebView を作り、新しいタブとして前面に開く。
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            _web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            _navigation_action: &WKNavigationAction,
            _window_features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let web_view = self.add_tab(configuration, None);
            Some(web_view)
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

    impl AppDelegate {
        /// WKWebView のタイトル・URL の変化（KVO）
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            _key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            let Some(object) = object else { return };
            let tab = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| std::ptr::eq(&*t.web_view as *const WKWebView as *const AnyObject, object))
                .map(|t| t.id);
            if let Some(tab) = tab {
                self.refresh_tab_bar();
                if self.ivars().active_tab.get() == Some(tab) {
                    self.refresh_active_tab_info(false);
                }
            }
        }

        #[unsafe(method(addressEntered:))]
        fn address_entered(&self, sender: &NSTextField) {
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
                    window.makeFirstResponder(Some(&web_view));
                }
            }
        }

        #[unsafe(method(newTab:))]
        fn new_tab(&self, _sender: Option<&AnyObject>) {
            self.open_blank_tab();
            self.select_address_bar();
        }

        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            if let Some(tab) = self.ivars().active_tab.get() {
                self.close_tab_by_id(tab);
            }
        }

        #[unsafe(method(tabSelected:))]
        fn tab_selected(&self, sender: &NSSegmentedControl) {
            self.activate_tab_at(sender.selectedSegment());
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
        }

        #[unsafe(method(showWebInspector:))]
        fn show_web_inspector(&self, _sender: Option<&AnyObject>) {
            if let Some(web_view) = self.active_web_view() {
                show_inspector(&web_view);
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

        // WKWebView を並べる領域（残りすべて）
        let container = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(
                    bounds.size.width,
                    bounds.size.height - TOOLBAR_HEIGHT - TAB_BAR_HEIGHT,
                ),
            ),
        );
        container.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        root.addSubview(&container);

        let _ = ivars.window.set(window.clone());
        let _ = ivars.address_bar.set(address_bar);
        let _ = ivars.tab_bar.set(tab_bar);
        let _ = ivars.container.set(container);
        let configuration = make_configuration(mtm);
        let _ = ivars.configuration.set(configuration.clone());

        window.makeKeyAndOrderFront(None);

        let initial_url = std::env::args()
            .nth(1)
            .and_then(|arg| noctis_core::resolve_location(&arg))
            .unwrap_or_else(|| Url::parse(noctis_core::DEFAULT_HOME).expect("valid default URL"));
        let web_view = self.add_tab(&configuration, Some(&initial_url));
        window.makeFirstResponder(Some(&web_view));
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

        let id = self.ivars().next_tab_id.get() + 1;
        self.ivars().next_tab_id.set(id);
        self.ivars().tabs.borrow_mut().push(Tab {
            id,
            web_view: web_view.clone(),
        });
        if let Some(url) = url {
            load(&web_view, url);
        }
        self.activate_tab(id);
        web_view
    }

    fn close_tab_by_id(&self, id: TabId) {
        let (index, tab) = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(index) = tabs.iter().position(|t| t.id == id) else {
                return;
            };
            (index, tabs.remove(index))
        };
        unsafe {
            for key in OBSERVED_KEYS {
                tab.web_view
                    .removeObserver_forKeyPath(self, &NSString::from_str(key));
            }
            tab.web_view.setNavigationDelegate(None);
            tab.web_view.setUIDelegate(None);
        }
        tab.web_view.removeFromSuperview();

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
        self.refresh_tab_bar();

        // 最後のタブを閉じたらウィンドウを閉じる（アプリも終了する）
        if self.ivars().tabs.borrow().is_empty()
            && let Some(window) = self.ivars().window.get()
        {
            window.performClose(None);
        }
    }

    fn activate_tab(&self, id: TabId) {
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
        self.refresh_tab_bar();
        // タブを切り替えたら、入力中でもアドレスバーをそのタブの URL にする
        self.refresh_active_tab_info(true);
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

    fn refresh_tab_bar(&self) {
        let Some(tab_bar) = self.ivars().tab_bar.get() else {
            return;
        };
        let tabs = self.ivars().tabs.borrow();
        tab_bar.setSegmentCount(tabs.len() as isize);
        for (i, tab) in tabs.iter().enumerate() {
            let label = NSString::from_str(&tab_label(&tab.web_view));
            tab_bar.setLabel_forSegment(&label, i as isize);
            tab_bar.setToolTip_forSegment(Some(&label), i as isize);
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
    }
}

/// 全タブで共有する WKWebView の設定。
fn make_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        // NOCTIS_TEMPORARY_PROFILE=1 なら Cookie などを保存しない一時プロファイル
        let store = if std::env::var_os("NOCTIS_TEMPORARY_PROFILE").is_some() {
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

/// 読み込みに失敗したときの簡易エラーページ。
fn show_error_page(web_view: &WKWebView, error: &NSError) {
    // 利用者やページによる中断（NSURLErrorCancelled）、ダウンロードへの切り替え（WebKitErrorFrameLoadInterruptedByPolicyChange）は除く
    let code = error.code();
    if code == -999 || code == 102 {
        return;
    }
    let failing_url = error
        .userInfo()
        .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
        .and_then(|value| value.downcast::<NSURL>().ok());
    let description = escape_html(&error.localizedDescription().to_string());
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>ページを開けません</title>\
         <style>body{{font:15px -apple-system,sans-serif;color:#555;max-width:560px;margin:15vh auto;padding:0 24px}}\
         h1{{font-size:22px;color:#222}}@media(prefers-color-scheme:dark){{body{{background:#1e1e1e;color:#aaa}}h1{{color:#eee}}}}</style>\
         <h1>ページを開けません</h1><p>{description}</p>"
    );
    unsafe { web_view.loadHTMLString_baseURL(&NSString::from_str(&html), failing_url.as_deref()) };
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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

fn app_delegate() -> Option<Retained<AppDelegate>> {
    APP_DELEGATE.with(|d| d.borrow().clone())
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
            item(mtm, "noctis を終了", Some(sel!(terminate:)), "q"),
        ],
    ));

    let mut file_items = vec![
        item(mtm, "新規タブ", Some(sel!(newTab:)), "t"),
        item(mtm, "タブを閉じる", Some(sel!(closeTab:)), "w"),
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
            NSMenuItem::separatorItem(mtm),
            item(mtm, "拡大", Some(sel!(zoomIn:)), "+"),
            item(mtm, "縮小", Some(sel!(zoomOut:)), "-"),
            item(mtm, "実際のサイズ", Some(sel!(actualSize:)), "0"),
        ],
    ));
    main.addItem(&submenu(
        mtm,
        "開発",
        &[with_modifiers(
            item(
                mtm,
                "Web インスペクタを表示",
                Some(sel!(showWebInspector:)),
                "i",
            ),
            command_option,
        )],
    ));
    main
}

fn main() {
    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&build_main_menu(mtm)));

    let delegate = AppDelegate::new(mtm);
    APP_DELEGATE.with(|d| *d.borrow_mut() = Some(delegate.clone()));
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    app.run();
}
