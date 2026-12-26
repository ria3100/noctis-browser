// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! App-wide handling: launch, quit, opening windows, saving tabs.

use std::cell::{Cell, OnceCell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegate, NSApplicationTerminateReply, NSEvent, NSMenu,
    NSMenuDelegate, NSResponder,
};
use objc2_foundation::{NSArray, NSNotification, NSObject, NSObjectProtocol, NSURL};
use url::Url;

use crate::session;
use crate::window::{
    Theme, WindowController, WindowKind, all_controllers, front_controller, register,
};

/// The app name as shown to the user (menus, window titles).
pub(crate) const APP_NAME: &str = "Noctis";

define_class!(
    /// The application object. Drops key events the agent sent to a page that WebKit passes back
    /// unhandled, so they do not reach the menus or the focused view of the window.
    #[unsafe(super(NSApplication, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisApplication"]
    pub(crate) struct Application;

    impl Application {
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            if !crate::agent::is_agent_key_event(event) {
                // SAFETY: Forwards the event to NSApplication's sendEvent:.
                let () = unsafe { msg_send![super(self), sendEvent: event] };
            }
        }

        /// Hides targets behind a browser window's sheet (see `sheet_gate`); this also disables
        /// their menu items.
        #[unsafe(method(targetForAction:to:from:))]
        fn target_for_action(
            &self,
            action: Option<Sel>,
            to: *mut AnyObject,
            from: *mut AnyObject,
        ) -> *mut AnyObject {
            // SAFETY: Calls NSApplication's implementation with the same arguments; returns an
            // unretained object or null.
            let found: *mut AnyObject =
                unsafe { msg_send![super(self), targetForAction: action, to: to, from: from] };
            if to.is_null() {
                crate::sheet_gate::filter_target(action, found)
            } else {
                found
            }
        }

        /// Drops actions with no target that only a responder behind a browser window's sheet
        /// would receive.
        #[unsafe(method(sendAction:to:from:))]
        fn send_action(&self, action: Sel, to: *mut AnyObject, from: *mut AnyObject) -> bool {
            let blocked = to.is_null() && {
                // SAFETY: As above, on NSApplication's implementation.
                let found: *mut AnyObject = unsafe {
                    msg_send![super(self), targetForAction: Some(action), to: to, from: from]
                };
                !found.is_null() && crate::sheet_gate::filter_target(Some(action), found).is_null()
            };
            // SAFETY: Calls NSApplication's sendAction:to:from: with the same arguments.
            !blocked && unsafe { msg_send![super(self), sendAction: action, to: to, from: from] }
        }
    }
);

/// Creates the shared application as an [`Application`]; call before anything else creates it.
pub(crate) fn shared_application(mtm: MainThreadMarker) -> Retained<NSApplication> {
    // SAFETY: sharedApplication on the subclass creates NSApp with that class and returns it.
    let app: Retained<Application> = unsafe {
        msg_send![
            <Application as objc2::ClassType>::class(),
            sharedApplication
        ]
    };
    let _ = mtm;
    Retained::into_super(app)
}

define_class!(
    /// App delegate and bookmarks menu delegate; per-window handling lives in WindowController.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAppController"]
    pub(crate) struct AppController;

    unsafe impl NSObjectProtocol for AppController {}

    unsafe impl NSApplicationDelegate for AppController {
        /// Restores the previous windows and tabs; a URL argument opens in a new tab of the last window.
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = self.mtm();
            // Purge removed extensions' data before WebKit starts using the data stores.
            crate::extensions::purge::run();
            crate::profile_removal::resume(mtm);
            crate::space::secure_working_root();
            crate::sleep_guard::start();
            // Apply the saved theme before any window opens.
            Theme::load().apply(mtm);
            let url = location_argument()
                .and_then(|arg| noctis_core::resolve_location(&arg, crate::window::search_engine()))
                .or_else(|| PENDING_URLS.with_borrow_mut(|urls| (!urls.is_empty()).then(|| urls.remove(0))));
            let saved = session::load();
            crate::agent::load_sessions();
            crate::chat::install();
            // Reads the extension list before any web view configuration is created.
            crate::extensions::init(mtm);
            // Compiles content blocker rules and installs them into every web view when ready.
            crate::content_blocker::rebuild_all();
            crate::window::tab_sleep::start();
            crate::window::tab_switcher::install();
            crate::window::user_activity::install();
            crate::window::start_recipe_scheduler();
            // Adds missing template files (e.g. AGENTS.md) to existing space folders.
            crate::window::terminals::fill_space_folders();
            crate::agent::start_debug_session();
            LAUNCHED.with(|l| l.set(true));
            if saved.is_empty() {
                if crate::tour::should_show_at_launch() {
                    crate::tour::show(mtm, crate::tour::Launch::First { url });
                } else {
                    open_first_window(mtm, url);
                }
                return;
            }
            let last = saved.len() - 1;
            for (index, window) in saved.into_iter().enumerate() {
                let url = if index == last { url.clone() } else { None };
                open_browser_window(mtm, Some(window), url, WindowKind::Normal);
            }
            open_pending_urls(mtm);
            show_debug_chat();
            show_debug_settings();
            crate::ui::gallery::show_if_requested(mtm);
        }

        /// Asks first while a terminal runs a program, then saves every window's tabs before
        /// windows start closing.
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            let mtm = self.mtm();
            if crate::window::terminal_close::app_may_quit(mtm) && crate::downloads::may_quit(mtm) {
                // Sheets left open do not keep the app from quitting; what they ask is denied.
                crate::swift_ui::deny_all();
                crate::terminal_restore::begin_capture();
                save_all_sessions();
                crate::terminal_restore::end_capture();
                crate::agent::shutdown();
                TERMINATING.with(|t| t.set(true));
                if RELAUNCH.take() {
                    spawn_relaunch();
                }
                let waiting = crate::downloads::manager(mtm).pause_for_quit(move || {
                    NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(true);
                });
                if waiting {
                    NSApplicationTerminateReply::TerminateLater
                } else {
                    NSApplicationTerminateReply::TerminateNow
                }
            } else {
                RELAUNCH.set(false);
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        /// Links and files from other apps (as the default browser) open in new tabs.
        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
            let urls = urls.iter().filter_map(|url| {
                let url = Url::parse(&url.absoluteString()?.to_string()).ok()?;
                matches!(url.scheme(), "http" | "https" | "file").then_some(url)
            });
            PENDING_URLS.with_borrow_mut(|pending| pending.extend(urls));
            // Before launch finishes or during the first-launch tour, the first window takes them.
            if LAUNCHED.with(Cell::get) && !crate::tour::first_launch_active() {
                open_pending_urls(self.mtm());
            }
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &NSNotification) {
            crate::defaults::discard_temporary();
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }

        /// Opens a browser window when the Dock icon is clicked and none exists (the first-launch
        /// tour comes forward instead).
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
            if crate::tour::first_launch_active() {
                crate::tour::bring_forward();
            } else if all_controllers().is_empty() {
                open_browser_window(self.mtm(), None, None, WindowKind::Normal);
            }
            true
        }
    }

    unsafe impl NSMenuDelegate for AppController {
        /// Also runs for accessibility clients and key equivalents, unlike menuWillOpen:.
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            if crate::menu::is_closed_terminals_menu(menu) {
                crate::terminal_restore::fill_menu(menu, self.mtm());
            }
        }

        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            if crate::menu::is_recently_closed_menu(menu) {
                crate::window::recently_closed::fill_menu(menu, self.mtm());
                return;
            }
            // Filled in menuNeedsUpdate:.
            if crate::menu::is_closed_terminals_menu(menu) {
                return;
            }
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

        /// ⌘W in a window that is not a browser window closes that window (the tour ends as with
        /// Esc); in a browser window it closes what is in front (see `close_front_item`).
        #[unsafe(method(closeTab:))]
        fn close_tab(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            match NSApplication::sharedApplication(mtm).keyWindow() {
                Some(key) => {
                    if let Some(controller) = crate::window::controller_for_window(&key) {
                        controller.close_front_item();
                    } else if crate::tour::is_tour_window(&key) {
                        crate::tour::end_tour();
                    } else {
                        key.performClose(None);
                    }
                }
                None => {
                    if let Some(controller) = front_controller() {
                        controller.close_front_item();
                    }
                }
            }
        }

        #[unsafe(method(showTour:))]
        fn show_tour(&self, _sender: Option<&AnyObject>) {
            crate::tour::show(self.mtm(), crate::tour::Launch::Later);
        }

        /// Opens the licenses bundled by scripts/bundle.sh in a new tab.
        #[unsafe(method(showLicenses:))]
        fn show_licenses(&self, _sender: Option<&AnyObject>) {
            if let Some(url) = licenses_url() {
                PENDING_URLS.with_borrow_mut(|pending| pending.push(url));
                open_pending_urls(self.mtm());
            }
        }

        /// No new windows while the first-launch tour is shown; the browser window opens after it.
        /// Commands are validated by the window they are forwarded to, and are off without one.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &objc2_app_kit::NSMenuItem) -> bool {
            let opens_window = [sel!(newWindow:), sel!(newPrivateWindow:)]
                .iter()
                .any(|a| item.action() == Some(*a));
            if item.action() == Some(sel!(performCommand:)) {
                front_controller().is_some_and(|c| c.validate_command_item(item))
            } else {
                !(opens_window && crate::tour::first_launch_active())
            }
        }

        /// Routes menu actions (⌘T etc.) to the front browser window even when a history or settings
        /// window is key; this object sits at the end of the responder chain.
        #[unsafe(method(respondsToSelector:))]
        fn responds_to_selector(&self, selector: Sel) -> bool {
            // SAFETY: NSObject's respondsToSelector: takes a SEL and returns BOOL.
            let responds: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            responds
                || (is_menu_action(selector)
                    && front_controller().is_some_and(|c| c.respondsToSelector(selector)))
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target_for_selector(&self, selector: Sel) -> *mut AnyObject {
            match front_controller() {
                Some(controller) if is_menu_action(selector) => {
                    // CONTROLLERS keeps it alive after returning.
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
        // SAFETY: Initializes a freshly allocated object with ivars set via NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

/// A menu action: one argument, and not a delegate method (e.g. `newTab:`).
pub(crate) fn is_menu_action(selector: Sel) -> bool {
    let name = selector.name().to_string_lossy();
    name.matches(':').count() == 1
        && name.ends_with(':')
        && !name.starts_with("application")
        && !name.starts_with("menu")
}

/// Opens a browser window, restoring `saved` and/or opening `url` in a new tab; home otherwise.
pub(crate) fn open_browser_window(
    mtm: MainThreadMarker,
    saved: Option<session::SavedWindow>,
    url: Option<Url>,
    kind: WindowKind,
) -> Retained<WindowController> {
    // A new window starts in the current space of the front window.
    let start = (saved.is_none() && kind == WindowKind::Normal)
        .then(crate::window::front_normal_controller)
        .flatten()
        .and_then(|front| front.current_space());
    open_window_starting_in(mtm, saved, url, kind, start)
}

/// A normal window that starts in `space`, with `url` as its first tab.
pub(crate) fn open_browser_window_in_space(
    mtm: MainThreadMarker,
    space: &crate::space::SpaceId,
    url: Option<Url>,
) -> Retained<WindowController> {
    open_window_starting_in(mtm, None, url, WindowKind::Normal, Some(space.clone()))
}

fn open_window_starting_in(
    mtm: MainThreadMarker,
    saved: Option<session::SavedWindow>,
    url: Option<Url>,
    kind: WindowKind,
    start: Option<crate::space::SpaceId>,
) -> Retained<WindowController> {
    let controller = WindowController::new(mtm, kind);
    register(&controller);
    if let Some(space) = start {
        controller.start_in_space(&space);
    }
    controller.open_window(saved, url);
    WindowController::notify_extension_window(
        &controller,
        crate::window::extension_bridge::WindowEvent::Opened,
    );
    controller
}

/// The window opened at launch when there are no saved tabs (after the tour on first launch).
pub(crate) fn open_first_window(mtm: MainThreadMarker, url: Option<Url>) {
    open_browser_window(mtm, None, url, WindowKind::Normal);
    open_pending_urls(mtm);
    show_debug_chat();
    show_debug_settings();
    crate::ui::gallery::show_if_requested(mtm);
}

fn licenses_url() -> Option<Url> {
    let path = objc2_foundation::NSBundle::mainBundle().pathForResource_ofType(
        Some(objc2_foundation::ns_string!("ThirdPartyLicenses")),
        Some(objc2_foundation::ns_string!("html")),
    )?;
    Url::from_file_path(path.to_string()).ok()
}

/// Opens URLs received from other apps in new tabs of the front normal window (a new window if
/// there is none) and brings it forward.
fn open_pending_urls(mtm: MainThreadMarker) {
    let urls = PENDING_URLS.with_borrow_mut(std::mem::take);
    let mut urls = urls.into_iter();
    let Some(first) = urls.next() else {
        return;
    };
    let front = crate::window::front_normal_controller();
    let controller = if let Some(controller) = front {
        controller.add_tab(controller.current_scope(), Some(&first));
        controller
    } else {
        open_browser_window(mtm, None, Some(first), WindowKind::Normal)
    };
    for url in urls {
        controller.add_tab(controller.current_scope(), Some(&url));
    }
    if let Some(window) = controller.window() {
        window.makeKeyAndOrderFront(None);
    }
    NSApplication::sharedApplication(mtm).activate();
}

/// Quits and opens the app again once this process has exited (e.g. to apply a language change).
/// The relaunch is arranged only once quitting is confirmed, so cancelling it leaves nothing behind.
pub(crate) fn restart(mtm: MainThreadMarker) {
    RELAUNCH.set(true);
    NSApplication::sharedApplication(mtm).terminate(None);
}

/// Starts a shell that opens the app again after this process exits.
fn spawn_relaunch() {
    let bundle = objc2_foundation::NSBundle::mainBundle()
        .bundlePath()
        .to_string();
    let pid = std::process::id().to_string();
    // The script gets the values as arguments, so no quoting is needed.
    let spawned = std::process::Command::new("/bin/sh")
        .args([
            "-c",
            "while kill -0 \"$0\" 2>/dev/null; do sleep 0.2; done; exec /usr/bin/open \"$1\"",
            &pid,
            &bundle,
        ])
        .spawn();
    if let Err(error) = spawned {
        eprintln!("noctis: could not arrange the relaunch: {error}");
    }
}

/// Saves every window's tabs for the next launch; skipped while terminating.
///
/// With nothing left to save (the last window closed, which also quits, or only private windows
/// remain) the previous session is kept, so closing the last window restores it like quitting.
pub(crate) fn save_all_sessions() {
    if TERMINATING.with(Cell::get) {
        return;
    }
    let windows: Vec<session::SavedWindow> = all_controllers()
        .iter()
        .filter_map(|c| c.saved_window())
        .collect();
    if windows.is_empty() {
        return;
    }
    session::save(&windows);
}

/// URL given on the command line, skipping `-key value` pairs (NSUserDefaults overrides).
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
    /// URLs from other apps waiting for a browser window.
    static PENDING_URLS: RefCell<Vec<Url>> = const { RefCell::new(Vec::new()) };
    /// Set once launch has opened (or deferred to the tour) the first windows.
    static LAUNCHED: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// Prevents windows closed during termination from erasing the saved tabs.
    pub(crate) static TERMINATING: Cell<bool> = const { Cell::new(false) };
    /// Set by `restart` until quitting is confirmed or cancelled.
    static RELAUNCH: Cell<bool> = const { Cell::new(false) };
}

/// Debug aid: `NOCTIS_DEBUG_SETTINGS=<pane>` (as in `noctis://settings/<pane>`) opens settings at launch.
fn show_debug_settings() {
    let Ok(pane) = std::env::var("NOCTIS_DEBUG_SETTINGS") else {
        return;
    };
    let pane =
        crate::window::settings_window::parse_settings_url(&format!("noctis://settings/{pane}"));
    // After the first tab's page view is in place, so it does not cover the settings.
    let block = block2::RcBlock::new(
        move |_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
            if let Some(controller) = crate::window::front_controller() {
                if let Some(location) = &pane {
                    controller.open_settings_location(location);
                }
                // Bring the window forward without activating the app; occluded windows are not redrawn.
                if let Some(window) = controller.window() {
                    window.orderFrontRegardless();
                }
            }
        },
    );
    // SAFETY: The block runs once on the main run loop, which retains the non-repeating timer.
    unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0, false, &block);
    }
}

/// Debug aid: with `NOCTIS_AGENT_DEBUG_SHOW_CHAT`, opens the chat in the front window.
fn show_debug_chat() {
    if std::env::var_os("NOCTIS_AGENT_DEBUG_SHOW_CHAT").is_some()
        && let Some(controller) = crate::window::front_controller()
    {
        controller.show_chat();
        // Bring the window forward without activating the app; WebKit doesn't draw hidden windows.
        if let Some(window) = controller.window() {
            window.orderFrontRegardless();
        }
    }
}
