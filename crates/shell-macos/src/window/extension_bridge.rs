// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Web 拡張機能と、noctis のタブ・ウィンドウをつなぐ。
//!
//! WebKit は拡張の API（tabs・windows）に答えるため、ブラウザにタブとウィンドウを
//! WKWebExtensionTab / WKWebExtensionWindow の形で尋ねる。ここでは、タブの ID と
//! ウィンドウ（WindowController の弱参照）だけを持つ代理のオブジェクトを作って渡す。
//!
//! 拡張から見えるのは、その拡張のコントローラのスペースのタブだけにする
//! （スペースごとにコントローラを分けているため）。プライベートのコントローラには、
//! プライベートウィンドウのタブだけを見せる。

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;

use block2::DynBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSWindowStyleMask};
use objc2_foundation::{
    NSArray, NSDate, NSError, NSObject, NSObjectProtocol, NSRect, NSSet, NSString, NSURL,
};
use objc2_web_kit::{
    WKWebExtensionAction, WKWebExtensionContext, WKWebExtensionController,
    WKWebExtensionControllerDelegate, WKWebExtensionMatchPattern, WKWebExtensionPermission,
    WKWebExtensionTab, WKWebExtensionTabChangedProperties, WKWebExtensionTabConfiguration,
    WKWebExtensionWindow, WKWebExtensionWindowConfiguration, WKWebExtensionWindowState,
    WKWebExtensionWindowType, WKWebView,
};

use super::{TabId, WindowController, WindowKind, all_controllers, front_controller};
use crate::cocoa::WebViewExt;
use crate::extensions::{self, PRIVATE_KEY};

/// 拡張に渡すタブ（タブの ID だけを持つ）
pub(crate) struct TabIvars {
    id: TabId,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisExtensionTab"]
    #[ivars = TabIvars]
    pub(crate) struct ExtensionTab;

    unsafe impl NSObjectProtocol for ExtensionTab {}

    unsafe impl WKWebExtensionTab for ExtensionTab {
        #[unsafe(method_id(windowForWebExtensionContext:))]
        fn window_for_context(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            owner_of(self.ivars().id).map(|c| window_object(&c))
        }

        #[unsafe(method(indexInWindowForWebExtensionContext:))]
        fn index_in_window(&self, context: &WKWebExtensionContext) -> usize {
            let id = self.ivars().id;
            let key = key_of_context(context);
            owner_of(id)
                .and_then(|c| {
                    c.extension_tab_ids(key.as_deref())
                        .iter()
                        .position(|t| *t == id)
                })
                .unwrap_or(0)
        }

        #[unsafe(method_id(webViewForWebExtensionContext:))]
        fn web_view_for_context(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<WKWebView>> {
            let id = self.ivars().id;
            owner_of(id).and_then(|c| c.extension_tab_web_view(id))
        }

        #[unsafe(method_id(titleForWebExtensionContext:))]
        fn title_for_context(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<NSString>> {
            let id = self.ivars().id;
            owner_of(id).map(|c| NSString::from_str(&c.extension_tab_title(id)))
        }

        #[unsafe(method_id(urlForWebExtensionContext:))]
        fn url_for_context(&self, _context: &WKWebExtensionContext) -> Option<Retained<NSURL>> {
            let id = self.ivars().id;
            owner_of(id).and_then(|c| c.extension_tab_url(id))
        }

        #[unsafe(method(isPinnedForWebExtensionContext:))]
        fn is_pinned(&self, _context: &WKWebExtensionContext) -> bool {
            let id = self.ivars().id;
            owner_of(id).is_some_and(|c| c.with_tab(id, |t| t.pinned).unwrap_or(false))
        }

        #[unsafe(method(isSelectedForWebExtensionContext:))]
        fn is_selected(&self, _context: &WKWebExtensionContext) -> bool {
            let id = self.ivars().id;
            owner_of(id).is_some_and(|c| c.ivars().active_tab.get() == Some(id))
        }

        #[unsafe(method(isLoadingCompleteForWebExtensionContext:))]
        fn is_loading_complete(&self, _context: &WKWebExtensionContext) -> bool {
            let id = self.ivars().id;
            owner_of(id)
                .and_then(|c| c.extension_tab_web_view(id))
                // SAFETY: メインスレッドで Web ビューの状態を読むだけ
                .is_none_or(|w| unsafe { !w.isLoading() })
        }

        /// 拡張のボタンを押したタブには、activeTab の権限を一時的に渡す
        #[unsafe(method(shouldGrantPermissionsOnUserGestureForWebExtensionContext:))]
        fn should_grant_on_gesture(&self, _context: &WKWebExtensionContext) -> bool {
            true
        }

        #[unsafe(method(activateForWebExtensionContext:completionHandler:))]
        fn activate(
            &self,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let id = self.ivars().id;
            if let Some(controller) = owner_of(id) {
                controller.activate_tab(id);
                if let Some(window) = controller.window() {
                    window.makeKeyAndOrderFront(None);
                }
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(closeForWebExtensionContext:completionHandler:))]
        fn close(&self, _context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            let id = self.ivars().id;
            if let Some(controller) = owner_of(id) {
                controller.close_tab_by_id(id);
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(loadURL:forWebExtensionContext:completionHandler:))]
        fn load_url(
            &self,
            url: &NSURL,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let id = self.ivars().id;
            if let Some(web_view) = owner_of(id).and_then(|c| c.extension_tab_web_view(id)) {
                web_view.load_request(&objc2_foundation::NSURLRequest::requestWithURL(url));
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(reloadFromOrigin:forWebExtensionContext:completionHandler:))]
        fn reload(
            &self,
            from_origin: bool,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let id = self.ivars().id;
            if let Some(web_view) = owner_of(id).and_then(|c| c.extension_tab_web_view(id)) {
                // SAFETY: メインスレッドで Web ビューを読み込み直すだけ
                unsafe {
                    if from_origin {
                        web_view.reloadFromOrigin();
                    } else {
                        web_view.reload();
                    }
                }
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(goBackForWebExtensionContext:completionHandler:))]
        fn go_back(&self, _context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            let id = self.ivars().id;
            if let Some(web_view) = owner_of(id).and_then(|c| c.extension_tab_web_view(id)) {
                // SAFETY: メインスレッドで履歴を戻るだけ
                unsafe { web_view.goBack() };
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(goForwardForWebExtensionContext:completionHandler:))]
        fn go_forward(
            &self,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let id = self.ivars().id;
            if let Some(web_view) = owner_of(id).and_then(|c| c.extension_tab_web_view(id)) {
                // SAFETY: メインスレッドで履歴を進むだけ
                unsafe { web_view.goForward() };
            }
            done.call((std::ptr::null_mut(),));
        }
    }
);

/// 拡張に渡すウィンドウ（WindowController の弱参照だけを持つ）
pub(crate) struct WindowIvars {
    owner: Weak<WindowController>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisExtensionWindow"]
    #[ivars = WindowIvars]
    pub(crate) struct ExtensionWindow;

    unsafe impl NSObjectProtocol for ExtensionWindow {}

    unsafe impl WKWebExtensionWindow for ExtensionWindow {
        #[unsafe(method_id(tabsForWebExtensionContext:))]
        fn tabs_for_context(
            &self,
            context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionTab>>> {
            let key = key_of_context(context);
            let tabs: Vec<_> = self
                .ivars()
                .owner
                .load()
                .map_or_default(|c| c.extension_tab_ids(key.as_deref()))
                .into_iter()
                .map(tab_object)
                .collect();
            NSArray::from_retained_slice(&tabs)
        }

        #[unsafe(method_id(activeTabForWebExtensionContext:))]
        fn active_tab_for_context(
            &self,
            context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
            let key = key_of_context(context);
            let owner = self.ivars().owner.load();
            let active = owner.as_ref().and_then(|o| o.ivars().active_tab.get());
            owner.zip(active).and_then(|(owner, active)| {
                owner
                    .extension_tab_ids(key.as_deref())
                    .contains(&active)
                    .then(|| tab_object(active))
            })
        }

        #[unsafe(method(windowTypeForWebExtensionContext:))]
        fn window_type(&self, _context: &WKWebExtensionContext) -> WKWebExtensionWindowType {
            WKWebExtensionWindowType::Normal
        }

        #[unsafe(method(windowStateForWebExtensionContext:))]
        fn window_state(&self, _context: &WKWebExtensionContext) -> WKWebExtensionWindowState {
            let owner = self.ivars().owner.load();
            let Some(window) = owner.as_ref().and_then(|c| c.window()) else {
                return WKWebExtensionWindowState::Normal;
            };
            if window.isMiniaturized() {
                WKWebExtensionWindowState::Minimized
            } else if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
                WKWebExtensionWindowState::Fullscreen
            } else {
                WKWebExtensionWindowState::Normal
            }
        }

        #[unsafe(method(isPrivateForWebExtensionContext:))]
        fn is_private(&self, _context: &WKWebExtensionContext) -> bool {
            self.ivars().owner.load().is_some_and(|c| c.is_private())
        }

        #[unsafe(method(frameForWebExtensionContext:))]
        fn frame(&self, _context: &WKWebExtensionContext) -> NSRect {
            let owner = self.ivars().owner.load();
            owner
                .as_ref()
                .and_then(|c| c.window())
                .map_or(NSRect::ZERO, objc2_app_kit::NSWindow::frame)
        }

        #[unsafe(method(screenFrameForWebExtensionContext:))]
        fn screen_frame(&self, _context: &WKWebExtensionContext) -> NSRect {
            let owner = self.ivars().owner.load();
            owner
                .as_ref()
                .and_then(|c| c.window())
                .and_then(objc2_app_kit::NSWindow::screen)
                .map_or(NSRect::ZERO, |s| s.frame())
        }

        #[unsafe(method(focusForWebExtensionContext:completionHandler:))]
        fn focus(&self, _context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if let Some(window) = self.ivars().owner.load().as_ref().and_then(|c| c.window()) {
                window.makeKeyAndOrderFront(None);
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(closeForWebExtensionContext:completionHandler:))]
        fn close(&self, _context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if let Some(window) = self.ivars().owner.load().as_ref().and_then(|c| c.window()) {
                window.performClose(None);
            }
            done.call((std::ptr::null_mut(),));
        }
    }
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisExtensionDelegate"]
    pub(crate) struct ExtensionDelegate;

    unsafe impl NSObjectProtocol for ExtensionDelegate {}

    unsafe impl WKWebExtensionControllerDelegate for ExtensionDelegate {
        #[unsafe(method_id(webExtensionController:openWindowsForExtensionContext:))]
        fn open_windows(
            &self,
            controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionWindow>>> {
            let windows: Vec<_> = windows_for(controller).iter().map(window_object).collect();
            NSArray::from_retained_slice(&windows)
        }

        #[unsafe(method_id(webExtensionController:focusedWindowForExtensionContext:))]
        fn focused_window(
            &self,
            controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            windows_for(controller).first().map(window_object)
        }

        #[unsafe(method(webExtensionController:openNewTabUsingConfiguration:forExtensionContext:completionHandler:))]
        fn open_new_tab(
            &self,
            controller: &WKWebExtensionController,
            configuration: &WKWebExtensionTabConfiguration,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionTab>, *mut NSError)>,
        ) {
            // SAFETY: WebKit が渡した設定を読むだけ
            let (url, active) = unsafe { (configuration.url(), configuration.shouldBeActive()) };
            let tab = open_tab(controller, url.as_deref(), active);
            let pointer = tab
                .as_ref()
                .map_or(std::ptr::null_mut(), |t| Retained::as_ptr(t).cast_mut());
            done.call((pointer, std::ptr::null_mut()));
        }

        #[unsafe(method(webExtensionController:openNewWindowUsingConfiguration:forExtensionContext:completionHandler:))]
        fn open_new_window(
            &self,
            controller: &WKWebExtensionController,
            configuration: &WKWebExtensionWindowConfiguration,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionWindow>, *mut NSError)>,
        ) {
            let window = open_window(controller, configuration);
            let pointer = window
                .as_ref()
                .map_or(std::ptr::null_mut(), |w| Retained::as_ptr(w).cast_mut());
            done.call((pointer, std::ptr::null_mut()));
        }

        #[unsafe(method(webExtensionController:openOptionsPageForExtensionContext:completionHandler:))]
        fn open_options_page(
            &self,
            controller: &WKWebExtensionController,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            // SAFETY: 読み込んだコンテキストの値を読むだけ
            if let Some(url) = unsafe { context.optionsPageURL() } {
                open_tab(controller, Some(&url), true);
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(webExtensionController:promptForPermissions:inTab:forExtensionContext:completionHandler:))]
        fn prompt_for_permissions(
            &self,
            _controller: &WKWebExtensionController,
            permissions: &NSSet<WKWebExtensionPermission>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionPermission>>, *mut NSDate)>,
        ) {
            let names: Vec<String> = permissions.iter().map(|p| p.to_string()).collect();
            let requested = permissions.retain();
            let done = done.copy();
            ask_permission(context, &names, move |granted| {
                let set = if granted {
                    requested.clone()
                } else {
                    NSSet::new()
                };
                done.call((NonNull::from(&*set), std::ptr::null_mut()));
            });
        }

        #[unsafe(method(webExtensionController:promptForPermissionToAccessURLs:inTab:forExtensionContext:completionHandler:))]
        fn prompt_for_urls(
            &self,
            _controller: &WKWebExtensionController,
            urls: &NSSet<NSURL>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(NonNull<NSSet<NSURL>>, *mut NSDate)>,
        ) {
            let names: Vec<String> = urls
                .iter()
                .filter_map(|u| u.host().map(|h| h.to_string()))
                .collect();
            let requested = urls.retain();
            let done = done.copy();
            ask_permission(context, &names, move |granted| {
                let set = if granted {
                    requested.clone()
                } else {
                    NSSet::new()
                };
                done.call((NonNull::from(&*set), std::ptr::null_mut()));
            });
        }

        #[unsafe(method(webExtensionController:promptForPermissionMatchPatterns:inTab:forExtensionContext:completionHandler:))]
        fn prompt_for_patterns(
            &self,
            _controller: &WKWebExtensionController,
            patterns: &NSSet<WKWebExtensionMatchPattern>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionMatchPattern>>, *mut NSDate)>,
        ) {
            // SAFETY: WebKit が渡した値を読むだけ
            let names: Vec<String> = patterns
                .iter()
                .map(|p| unsafe { p.string() }.to_string())
                .collect();
            let requested = patterns.retain();
            let done = done.copy();
            ask_permission(context, &names, move |granted| {
                let set = if granted {
                    requested.clone()
                } else {
                    NSSet::new()
                };
                done.call((NonNull::from(&*set), std::ptr::null_mut()));
            });
        }

        #[unsafe(method(webExtensionController:didUpdateAction:forExtensionContext:))]
        fn did_update_action(
            &self,
            _controller: &WKWebExtensionController,
            _action: &WKWebExtensionAction,
            _context: &WKWebExtensionContext,
        ) {
            for controller in all_controllers() {
                controller.refresh_extension_buttons();
            }
        }

        #[unsafe(method(webExtensionController:presentPopupForAction:forExtensionContext:completionHandler:))]
        fn present_popup(
            &self,
            _controller: &WKWebExtensionController,
            action: &WKWebExtensionAction,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if let Some(controller) = front_controller() {
                controller.present_extension_popup(action, &extensions::id_of_context(context));
            }
            done.call((std::ptr::null_mut(),));
        }
    }
);

thread_local! {
    static DELEGATE: RefCell<Option<Retained<ExtensionDelegate>>> = const { RefCell::new(None) };
    /// タブの代理（タブの ID ごと。同じタブには同じオブジェクトを渡す）
    static TABS: RefCell<HashMap<TabId, Retained<ExtensionTab>>> = RefCell::new(HashMap::new());
    /// ウィンドウの代理（WindowController のポインタごと）
    static WINDOWS: RefCell<Vec<(usize, Retained<ExtensionWindow>)>> = const { RefCell::new(Vec::new()) };
}

/// すべてのコントローラで共有するデリゲート
pub(crate) fn delegate(mtm: MainThreadMarker) -> Retained<ExtensionDelegate> {
    DELEGATE.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                // SAFETY: NSObject の子クラスを init するだけ
                unsafe { msg_send![ExtensionDelegate::alloc(mtm), init] }
            })
            .clone()
    })
}

/// タブ `id` の代理
pub(super) fn tab_object(id: TabId) -> Retained<ProtocolObject<dyn WKWebExtensionTab>> {
    let tab = TABS.with(|tabs| {
        tabs.borrow_mut()
            .entry(id)
            .or_insert_with(|| {
                let mtm = MainThreadMarker::new().expect("拡張の処理はメインスレッドで動く");
                let this = ExtensionTab::alloc(mtm).set_ivars(TabIvars { id });
                // SAFETY: ivars を入れた直後に NSObject の init を 1 回だけ呼ぶ
                unsafe { msg_send![super(this), init] }
            })
            .clone()
    });
    ProtocolObject::from_retained(tab)
}

/// ウィンドウの代理
fn window_object(
    controller: &Retained<WindowController>,
) -> Retained<ProtocolObject<dyn WKWebExtensionWindow>> {
    let key = Retained::as_ptr(controller) as usize;
    let window = WINDOWS.with(|windows| {
        let mut windows = windows.borrow_mut();
        if let Some((_, window)) = windows.iter().find(|(k, _)| *k == key) {
            return window.clone();
        }
        let this = ExtensionWindow::alloc(controller.mtm()).set_ivars(WindowIvars {
            owner: Weak::from_retained(controller),
        });
        // SAFETY: ivars を入れた直後に NSObject の init を 1 回だけ呼ぶ
        let window: Retained<ExtensionWindow> = unsafe { msg_send![super(this), init] };
        windows.push((key, window.clone()));
        window
    });
    ProtocolObject::from_retained(window)
}

/// タブ `id` を持つウィンドウ
fn owner_of(id: TabId) -> Option<Retained<WindowController>> {
    all_controllers()
        .into_iter()
        .find(|c| c.ivars().tabs.borrow().iter().any(|t| t.id == id))
}

/// コンテキストのコントローラのキー（スペースの ID か PRIVATE_KEY）
fn key_of_context(context: &WKWebExtensionContext) -> Option<String> {
    // SAFETY: 読み込んだコンテキストのコントローラを引くだけ
    let controller = unsafe { context.webExtensionController() }?;
    extensions::key_of_controller(&controller)
}

/// コントローラに見せるウィンドウ（手前から順に）
fn windows_for(controller: &WKWebExtensionController) -> Vec<Retained<WindowController>> {
    let private = extensions::key_of_controller(controller).as_deref() == Some(PRIVATE_KEY);
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let controllers = all_controllers();
    NSApplication::sharedApplication(mtm)
        .orderedWindows()
        .iter()
        .filter_map(|window| {
            controllers
                .iter()
                .find(|c| {
                    c.window()
                        .is_some_and(|w| std::ptr::eq(w, &raw const *window))
                })
                .cloned()
        })
        .filter(|c| c.is_private() == private)
        .collect()
}

/// 拡張から頼まれたタブを開く（コントローラのスペースに、手前のウィンドウで）
fn open_tab(
    controller: &WKWebExtensionController,
    url: Option<&NSURL>,
    active: bool,
) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
    let key = extensions::key_of_controller(controller)?;
    let window = windows_for(controller).into_iter().next()?;
    let space = (key != PRIVATE_KEY).then_some(key);
    let url = url
        .and_then(objc2_foundation::NSURL::absoluteString)
        .and_then(|s| url::Url::parse(&s.to_string()).ok());
    let configuration = window.configuration_for(space.as_deref());
    let activation = if active {
        crate::window::Activation::Foreground
    } else {
        crate::window::Activation::Background
    };
    let (id, _) = window.insert_tab(space, &configuration, url.as_ref(), None, activation);
    Some(tab_object(id))
}

/// 拡張から頼まれたウィンドウを開く（最初の URL を開いたウィンドウ）
fn open_window(
    controller: &WKWebExtensionController,
    configuration: &WKWebExtensionWindowConfiguration,
) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
    let mtm = MainThreadMarker::new()?;
    let kind = if extensions::key_of_controller(controller).as_deref() == Some(PRIVATE_KEY) {
        WindowKind::Private
    } else {
        WindowKind::Normal
    };
    // SAFETY: WebKit が渡した設定を読むだけ
    let urls = unsafe { configuration.tabURLs() };
    let mut urls = urls
        .iter()
        .filter_map(|u| u.absoluteString())
        .filter_map(|s| url::Url::parse(&s.to_string()).ok());
    let window = crate::app::open_browser_window(mtm, None, urls.next(), kind);
    for url in urls {
        let space = window.current_space();
        window.add_tab(space, Some(&url));
    }
    Some(window_object(&window))
}

/// 拡張が後から権限を求めたら、手前のウィンドウでシートを出して尋ねる
fn ask_permission(
    context: &WKWebExtensionContext,
    names: &[String],
    done: impl Fn(bool) + 'static,
) {
    let Some(controller) = front_controller() else {
        done(false);
        return;
    };
    // SAFETY: 読み込んだコンテキストの拡張の名前を読むだけ
    let name = unsafe { context.webExtension().displayName() }
        .map_or_else(|| "拡張機能".to_owned(), |n| n.to_string());
    let alert = NSAlert::new(controller.mtm());
    alert.setMessageText(&NSString::from_str(&format!("「{name}」に許可しますか")));
    alert.setInformativeText(&NSString::from_str(&names.join("\n")));
    alert.addButtonWithTitle(&NSString::from_str("許可"));
    alert
        .addButtonWithTitle(&NSString::from_str("許可しない"))
        .setKeyEquivalent(&NSString::from_str("\u{1b}"));
    controller.present_alert_sheet(&alert, move |response| {
        done(response == NSAlertFirstButtonReturn);
    });
}

impl WindowController {
    /// 拡張から見えるタブ（`key` のスペースのタブ。プライベートウィンドウなら全部）
    pub(crate) fn extension_tab_ids(&self, key: Option<&str>) -> Vec<TabId> {
        let private = self.is_private();
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| {
                if private {
                    key == Some(PRIVATE_KEY)
                } else {
                    t.space.as_deref() == key
                }
            })
            .map(|t| t.id)
            .collect()
    }

    /// タブの値を読む
    pub(crate) fn with_tab<R>(&self, id: TabId, read: impl FnOnce(&super::Tab) -> R) -> Option<R> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .map(read)
    }

    fn extension_tab_web_view(&self, id: TabId) -> Option<Retained<WKWebView>> {
        self.with_tab(id, |t| t.web_view.clone())
    }

    /// タブの題名（復元したまま読み込んでいなければ、保存した題名）
    fn extension_tab_title(&self, id: TabId) -> String {
        self.with_tab(id, |t| {
            t.pending.as_ref().map_or_else(
                // SAFETY: メインスレッドで Web ビューの題名を読むだけ
                || unsafe { t.web_view.title() }.map_or_else(String::new, |s| s.to_string()),
                |p| p.title.clone(),
            )
        })
        .unwrap_or_default()
    }

    /// タブの URL（復元したまま読み込んでいなければ、保存した URL）
    fn extension_tab_url(&self, id: TabId) -> Option<Retained<NSURL>> {
        self.with_tab(id, |t| match &t.pending {
            Some(p) => NSURL::URLWithString(&NSString::from_str(&p.url)),
            // SAFETY: メインスレッドで Web ビューの URL を読むだけ
            None => unsafe { t.web_view.URL() },
        })
        .flatten()
    }

    /// タブの拡張のコントローラのキー
    fn extension_key(&self, id: TabId) -> Option<String> {
        if self.is_private() {
            return Some(PRIVATE_KEY.to_owned());
        }
        self.with_tab(id, |t| t.space.clone()).flatten()
    }

    /// 拡張に、タブを開いたことを知らせる
    pub(crate) fn notify_extension_tab_opened(&self, id: TabId) {
        if let Some(controller) = self
            .extension_key(id)
            .and_then(|k| extensions::controller(&k))
        {
            // SAFETY: メインスレッドで、開いたタブの代理を渡すだけ
            unsafe { controller.didOpenTab(&tab_object(id)) };
        }
    }

    /// 拡張に、タブを閉じることを知らせる（タブを一覧から外す前に呼ぶ）
    pub(crate) fn notify_extension_tab_closing(&self, id: TabId, window_closing: bool) {
        if let Some(controller) = self
            .extension_key(id)
            .and_then(|k| extensions::controller(&k))
        {
            // SAFETY: メインスレッドで、閉じるタブの代理を渡すだけ
            unsafe { controller.didCloseTab_windowIsClosing(&tab_object(id), window_closing) };
        }
        TABS.with(|tabs| tabs.borrow_mut().remove(&id));
    }

    /// 拡張に、表示するタブが変わったことを知らせる
    pub(crate) fn notify_extension_tab_activated(&self, id: TabId, previous: Option<TabId>) {
        let Some(key) = self.extension_key(id) else {
            return;
        };
        let Some(controller) = extensions::controller(&key) else {
            return;
        };
        // 前のタブが別のスペースなら、前のタブは渡さない
        let previous = previous.filter(|p| self.extension_key(*p).as_deref() == Some(&key));
        // SAFETY: メインスレッドで、タブの代理を渡すだけ
        unsafe {
            controller.didActivateTab_previousActiveTab(
                &tab_object(id),
                previous.map(tab_object).as_deref(),
            );
        }
    }

    /// 拡張に、タブの URL・題名・読み込み中かが変わったことを知らせる
    pub(crate) fn notify_extension_tab_changed(
        &self,
        web_view: &WKWebView,
        properties: WKWebExtensionTabChangedProperties,
    ) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        if let Some(controller) = self
            .extension_key(id)
            .and_then(|k| extensions::controller(&k))
        {
            // SAFETY: メインスレッドで、タブの代理と変わったものを渡すだけ
            unsafe { controller.didChangeTabProperties_forTab(properties, &tab_object(id)) };
        }
    }

    /// 拡張に、ウィンドウを開いた / 前面に出した / 閉じたことを知らせる
    pub(crate) fn notify_extension_window(this: &Retained<Self>, event: WindowEvent) {
        let key = if this.is_private() {
            PRIVATE_KEY.to_owned()
        } else {
            this.current_space().unwrap_or_default()
        };
        let window = window_object(this);
        for (k, controller) in extensions::installed_controllers() {
            if (k == PRIVATE_KEY) != (key == PRIVATE_KEY) {
                continue;
            }
            // SAFETY: メインスレッドで、ウィンドウの代理を渡すだけ
            unsafe {
                match event {
                    WindowEvent::Opened => controller.didOpenWindow(&window),
                    WindowEvent::Focused => controller.didFocusWindow(Some(&window)),
                    WindowEvent::Closed => controller.didCloseWindow(&window),
                }
            }
        }
        if event == WindowEvent::Closed {
            let pointer = Retained::as_ptr(this) as usize;
            WINDOWS.with(|windows| windows.borrow_mut().retain(|(k, _)| *k != pointer));
        }
    }
}

/// ウィンドウの出来事
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowEvent {
    Opened,
    Focused,
    Closed,
}
