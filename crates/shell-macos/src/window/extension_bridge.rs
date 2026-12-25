// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Bridges web extensions to Noctis tabs and windows via proxies holding only a tab ID or a weak
//! WindowController. There is one extension controller per profile, so extensions see only the tabs
//! using that profile; the private controller sees only private window tabs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::NonNull;

use block2::DynBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem, NSWindowStyleMask};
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
use crate::extensions;
use crate::space::{self, DataScope};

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
                    c.extension_tab_ids(key.as_ref())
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
            owner_of(id).is_some_and(|c| c.active_tab() == Some(id))
        }

        #[unsafe(method(isLoadingCompleteForWebExtensionContext:))]
        fn is_loading_complete(&self, _context: &WKWebExtensionContext) -> bool {
            let id = self.ivars().id;
            owner_of(id)
                .and_then(|c| c.extension_tab_web_view(id))
                // SAFETY: Reads web view state on the main thread.
                .is_none_or(|w| unsafe { !w.isLoading() })
        }

        /// Grants activeTab temporarily to the tab where the extension button was pressed.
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
                // SAFETY: Reloads the web view on the main thread.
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
                // SAFETY: Navigates back on the main thread.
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
                // SAFETY: Navigates forward on the main thread.
                unsafe { web_view.goForward() };
            }
            done.call((std::ptr::null_mut(),));
        }
    }
);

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
                .map_or_default(|c| c.extension_tab_ids(key.as_ref()))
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
            let active = owner.as_ref().and_then(|o| o.active_tab());
            owner.zip(active).and_then(|(owner, active)| {
                owner
                    .extension_tab_ids(key.as_ref())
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
            // SAFETY: Reads the configuration WebKit passed in.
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
            match open_window(controller, configuration) {
                Ok(window) => {
                    done.call((Retained::as_ptr(&window).cast_mut(), std::ptr::null_mut()));
                }
                Err(reason) => {
                    let error = extension_error(reason);
                    done.call((std::ptr::null_mut(), Retained::as_ptr(&error).cast_mut()));
                }
            }
        }

        #[unsafe(method(webExtensionController:openOptionsPageForExtensionContext:completionHandler:))]
        fn open_options_page(
            &self,
            controller: &WKWebExtensionController,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            // SAFETY: Reads a value of a loaded context.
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
                .filter_map(|u| {
                    u.host()
                        .filter(|h| h.length() > 0)
                        .or_else(|| u.absoluteString())
                })
                .map(|name| name.to_string())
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
            // SAFETY: Reads values WebKit passed in.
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
    /// Tab proxies by tab ID, so the same tab always maps to the same object.
    static TABS: RefCell<HashMap<TabId, Retained<ExtensionTab>>> = RefCell::new(HashMap::new());
    static WINDOWS: RefCell<Vec<(usize, Retained<ExtensionWindow>)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn delegate(mtm: MainThreadMarker) -> Retained<ExtensionDelegate> {
    DELEGATE.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                // SAFETY: Initializes an NSObject subclass.
                unsafe { msg_send![ExtensionDelegate::alloc(mtm), init] }
            })
            .clone()
    })
}

pub(super) fn tab_object(id: TabId) -> Retained<ProtocolObject<dyn WKWebExtensionTab>> {
    let tab = TABS.with(|tabs| {
        tabs.borrow_mut()
            .entry(id)
            .or_insert_with(|| {
                let mtm =
                    MainThreadMarker::new().expect("extension callbacks run on the main thread");
                let this = ExtensionTab::alloc(mtm).set_ivars(TabIvars { id });
                // SAFETY: Calls NSObject's init exactly once, right after setting ivars.
                unsafe { msg_send![super(this), init] }
            })
            .clone()
    });
    ProtocolObject::from_retained(tab)
}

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
        // SAFETY: Calls NSObject's init exactly once, right after setting ivars.
        let window: Retained<ExtensionWindow> = unsafe { msg_send![super(this), init] };
        windows.push((key, window.clone()));
        window
    });
    ProtocolObject::from_retained(window)
}

fn owner_of(id: TabId) -> Option<Retained<WindowController>> {
    all_controllers()
        .into_iter()
        .find(|c| c.ivars().tabs.borrow().iter().any(|t| t.id == id))
}

/// Whose controller a context belongs to.
fn key_of_context(context: &WKWebExtensionContext) -> Option<DataScope> {
    // SAFETY: Reads the controller of a loaded context.
    let controller = unsafe { context.webExtensionController() }?;
    extensions::scope_of_controller(&controller)
}

fn windows_for(controller: &WKWebExtensionController) -> Vec<Retained<WindowController>> {
    let private = extensions::scope_of_controller(controller) == Some(DataScope::Private);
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

/// Opens a tab requested by an extension in the frontmost window, in its current space if that
/// uses the controller's profile.
fn open_tab(
    controller: &WKWebExtensionController,
    url: Option<&NSURL>,
    active: bool,
) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
    let key = extensions::scope_of_controller(controller)?;
    let window = windows_for(controller).into_iter().next()?;
    let scope = space::scope_for_data(&key, window.current_space().as_ref())?;
    let url = url
        .and_then(objc2_foundation::NSURL::absoluteString)
        .and_then(|s| url::Url::parse(&s.to_string()).ok());
    let configuration = window.configuration_for(&scope);
    let activation = if active {
        crate::window::Activation::Foreground
    } else {
        crate::window::Activation::Background
    };
    let (id, _) = window.insert_tab(
        scope,
        &configuration,
        url.as_ref(),
        None,
        activation,
        noctis_core::tab_layout::Placement::End,
    );
    Some(tab_object(id))
}

/// Opens a window requested by an extension (`windows.create`): private for the private windows'
/// extensions, else with its tabs in a space of the extension's own profile (the frontmost
/// window's current one when it is of that profile). Returns why not, for the extension, when it
/// can't.
fn open_window(
    controller: &WKWebExtensionController,
    configuration: &WKWebExtensionWindowConfiguration,
) -> Result<Retained<ProtocolObject<dyn WKWebExtensionWindow>>, &'static str> {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let key = extensions::scope_of_controller(controller).ok_or("no profile for the extension")?;
    // SAFETY: Reads the configuration WebKit passed in.
    let (urls, private) = unsafe { (configuration.tabURLs(), configuration.shouldBePrivate()) };
    let mut urls = urls
        .iter()
        .filter_map(|u| u.absoluteString())
        .filter_map(|s| url::Url::parse(&s.to_string()).ok());
    if key == DataScope::Private {
        let window = crate::app::open_browser_window(mtm, None, urls.next(), WindowKind::Private);
        for url in urls {
            window.add_tab(window.current_scope(), Some(&url));
        }
        return Ok(window_object(&window));
    }
    if private {
        return Err("this extension cannot open private windows");
    }
    let preferred = front_controller().and_then(|c| c.current_space());
    let scope = space::scope_for_data(&key, preferred.as_ref())
        .ok_or("the extension's profile has no space")?;
    let space = scope
        .space()
        .ok_or("the extension's profile has no space")?;
    let window = crate::app::open_browser_window_in_space(mtm, space, urls.next());
    for url in urls {
        window.add_tab(scope.clone(), Some(&url));
    }
    Ok(window_object(&window))
}

/// An error for an extension's API call; its text is for the extension, not the user.
fn extension_error(reason: &str) -> Retained<NSError> {
    let value: Retained<objc2::runtime::AnyObject> =
        Retained::into_super(Retained::into_super(NSString::from_str(reason)));
    // SAFETY: Reads a constant defined by Foundation.
    let key = unsafe { objc2_foundation::NSLocalizedDescriptionKey };
    let info = objc2_foundation::NSDictionary::from_retained_objects(&[key], &[value]);
    // SAFETY: The user info holds an NSString under NSLocalizedDescriptionKey, as expected.
    unsafe {
        NSError::errorWithDomain_code_userInfo(
            &NSString::from_str("NoctisWebExtension"),
            1,
            Some(&info),
        )
    }
}

/// Asks in a sheet on the frontmost window when an extension requests permissions later.
fn ask_permission(
    context: &WKWebExtensionContext,
    names: &[String],
    done: impl Fn(bool) + 'static,
) {
    let Some(controller) = front_controller() else {
        done(false);
        return;
    };
    // SAFETY: Reads the extension name of a loaded context.
    let name = unsafe { context.webExtension().displayName() }
        .map_or_else(|| tr!("extensions-unnamed"), |n| n.to_string());
    controller.confirm(&permission_confirmation(&name, names), move |reply| {
        done(reply.confirmed);
    });
}

/// Most characters of an extension's name, and of each permission, site or pattern it asks for.
const NAME_MAX_CHARS: usize = 60;
const ITEM_MAX_CHARS: usize = 100;

/// An extension asking for more permissions later; granting takes a deliberate click, Esc denies.
fn permission_confirmation(name: &str, names: &[String]) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Granting,
        tr!(
            "extensions-permission-title",
            name = crate::ui::untrusted_line(name, NAME_MAX_CHARS)
        ),
        tr!("extensions-permission-allow"),
        tr!("extensions-permission-deny"),
    )
    .lines(
        names
            .iter()
            .map(|n| crate::ui::untrusted_line(n, ITEM_MAX_CHARS))
            .collect(),
    )
}

impl WindowController {
    /// Tabs visible to the extensions of `key`: those using its data.
    pub(crate) fn extension_tab_ids(&self, key: Option<&DataScope>) -> Vec<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| key.is_some() && key == space::data_scope(&t.scope).as_ref())
            .map(|t| t.id)
            .collect()
    }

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

    fn extension_tab_title(&self, id: TabId) -> String {
        self.with_tab(id, |t| {
            t.pending.as_ref().map_or_else(
                // SAFETY: Reads the web view title on the main thread.
                || unsafe { t.web_view.title() }.map_or_else(String::new, |s| s.to_string()),
                |p| p.title.clone(),
            )
        })
        .unwrap_or_default()
    }

    fn extension_tab_url(&self, id: TabId) -> Option<Retained<NSURL>> {
        self.with_tab(id, |t| match &t.pending {
            Some(p) => NSURL::URLWithString(&NSString::from_str(&p.url)),
            None => crate::page_url::committed_url(&t.web_view),
        })
        .flatten()
    }

    /// Adds enabled extensions' context menu items (`contextMenus` API) for `tab` to the end of
    /// `menu`, one submenu per extension when it adds more than one item.
    pub(crate) fn add_extension_menu_items(&self, menu: &NSMenu, tab: TabId) {
        let Some(key) = self.extension_key(tab) else {
            return;
        };
        let tab_object = tab_object(tab);
        let mut groups = Vec::new();
        for (_, context) in extensions::contexts(&key) {
            // SAFETY: Asks a loaded context for its items for this window's tab on the main thread.
            let items = unsafe { context.menuItemsForTab(&tab_object) };
            if items.is_empty() {
                continue;
            }
            groups.push((context, items));
        }
        if groups.is_empty() {
            return;
        }
        menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        for (context, items) in groups {
            if items.len() == 1 {
                menu.addItem(&items.objectAtIndex(0));
                continue;
            }
            // SAFETY: Reads the loaded extension's name.
            let name = unsafe { context.webExtension().displayName() }
                .map_or_else(|| extensions::id_of_context(&context), |n| n.to_string());
            let holder = crate::cocoa::menu_item(self.mtm(), &name, None, "");
            let submenu =
                NSMenu::initWithTitle(NSMenu::alloc(self.mtm()), &NSString::from_str(&name));
            for item in &items {
                submenu.addItem(&item);
            }
            holder.setSubmenu(Some(&submenu));
            menu.addItem(&holder);
        }
    }

    fn extension_key(&self, id: TabId) -> Option<DataScope> {
        self.with_tab(id, |t| space::data_scope(&t.scope)).flatten()
    }

    pub(crate) fn notify_extension_tab_opened(&self, id: TabId) {
        if let Some(controller) = self
            .extension_key(id)
            .and_then(|k| extensions::controller(&k))
        {
            // SAFETY: Passes the opened tab's proxy on the main thread.
            unsafe { controller.didOpenTab(&tab_object(id)) };
        }
    }

    /// Must be called before the tab is removed from the list.
    pub(crate) fn notify_extension_tab_closing(&self, id: TabId, window_closing: bool) {
        if let Some(controller) = self
            .extension_key(id)
            .and_then(|k| extensions::controller(&k))
        {
            // SAFETY: Passes the closing tab's proxy on the main thread.
            unsafe { controller.didCloseTab_windowIsClosing(&tab_object(id), window_closing) };
        }
        TABS.with(|tabs| tabs.borrow_mut().remove(&id));
    }

    pub(crate) fn notify_extension_tab_activated(&self, id: TabId, previous: Option<TabId>) {
        let Some(key) = self.extension_key(id) else {
            return;
        };
        let Some(controller) = extensions::controller(&key) else {
            return;
        };
        // Omit the previous tab if it belongs to another profile.
        let previous = previous.filter(|p| self.extension_key(*p).as_ref() == Some(&key));
        // SAFETY: Passes tab proxies on the main thread.
        unsafe {
            controller.didActivateTab_previousActiveTab(
                &tab_object(id),
                previous.map(tab_object).as_deref(),
            );
        }
    }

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
            // SAFETY: Passes the tab proxy and changed properties on the main thread.
            unsafe { controller.didChangeTabProperties_forTab(properties, &tab_object(id)) };
        }
    }

    pub(crate) fn notify_extension_window(this: &Retained<Self>, event: WindowEvent) {
        let private = this.is_private();
        let window = window_object(this);
        for (k, controller) in extensions::installed_controllers() {
            if (k == DataScope::Private) != private {
                continue;
            }
            // SAFETY: Passes the window proxy on the main thread.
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowEvent {
    Opened,
    Focused,
    Closed,
}

#[cfg(test)]
mod tests {
    #[test]
    fn later_permission_requests_list_each_item_on_one_line() {
        let names = vec!["tabs".to_owned(), "https://a.example.com/*\nx".to_owned()];
        let c = super::permission_confirmation("Clipper", &names);
        assert_eq!(c.kind, crate::sheet::Kind::Granting);
        assert!(c.title.contains("Clipper"), "{}", c.title);
        assert_eq!(
            c.lines,
            vec!["tabs".to_owned(), "https://a.example.com/* x".to_owned()]
        );
    }
}
