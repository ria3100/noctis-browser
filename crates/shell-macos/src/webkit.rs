// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WKWebView configuration and small web view helpers, including WebKit private APIs.

use crate::cocoa::{NavigationActionExt, WebViewExt};
use objc2::runtime::Sel;
use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadMarker, Message, msg_send, sel};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSView};
use objc2_foundation::{
    NSBundle, NSError, NSNumber, NSObjectNSKeyValueCoding, NSString, NSURL, NSURLErrorCancelled,
    NSURLRequest, NSURLResponse, NSUUID,
};
use objc2_web_kit::{
    WKFrameInfo, WKNavigation, WKNavigationAction, WKNavigationType, WKPermissionDecision,
    WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use url::Url;

use crate::security;
use crate::window::Activation;

thread_local! {
    /// Per-space configurations (including the data store), shared by all windows.
    static CONFIGURATIONS: RefCell<HashMap<String, Retained<WKWebViewConfiguration>>> =
        RefCell::new(HashMap::new());
}

pub(crate) fn space_configuration(
    mtm: MainThreadMarker,
    space: &str,
) -> Retained<WKWebViewConfiguration> {
    CONFIGURATIONS.with(|configurations| {
        configurations
            .borrow_mut()
            .entry(space.to_owned())
            .or_insert_with(|| {
                let store = space_data_store(mtm, space);
                let configuration = make_configuration(mtm, &store);
                crate::extensions::attach(mtm, &configuration, space, &store);
                configuration
            })
            .clone()
    })
}

/// Call when deleting a space, before removing its data store.
pub(crate) fn forget_space_configuration(space: &str) {
    CONFIGURATIONS.with(|configurations| configurations.borrow_mut().remove(space));
}

/// Data store ID for a space; `None` for Personal, which uses the default store.
pub(crate) fn space_store_id(space: &str) -> Option<Retained<NSUUID>> {
    if space == crate::space::PERSONAL_ID {
        return None;
    }
    NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(space))
}

/// Personal uses the default data store; the temporary profile uses a non-persistent one.
pub(crate) fn space_data_store(mtm: MainThreadMarker, space: &str) -> Retained<WKWebsiteDataStore> {
    // SAFETY: Creates or fetches a data store on the main thread.
    let store = unsafe {
        if crate::profile::is_temporary() {
            WKWebsiteDataStore::nonPersistentDataStore(mtm)
        } else {
            match space_store_id(space) {
                Some(id) => WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm),
                None => WKWebsiteDataStore::defaultDataStore(mtm),
            }
        }
    };
    crate::notifications::attach_data_store(&store, space);
    store
}

pub(crate) fn private_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: Only creates a non-persistent data store.
    let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
    let configuration = make_configuration(mtm, &store);
    crate::extensions::attach(mtm, &configuration, crate::extensions::PRIVATE_KEY, &store);
    configuration
}

fn make_configuration(
    mtm: MainThreadMarker,
    store: &WKWebsiteDataStore,
) -> Retained<WKWebViewConfiguration> {
    // SAFETY: Sets values on a freshly created configuration on the main thread. Private preferences
    // are WKPreferences keys set to NSNumber (BOOL) via setValue:forKey:.
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(store);
        // Private preference required to open the Web Inspector (see show_inspector).
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("developerExtrasEnabled"),
        );
        // Private preference enabling getUserMedia (camera/microphone); off by default in WKWebView.
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("mediaDevicesEnabled"),
        );
        // Private preference allowing videos in Picture in Picture; off by default in WKWebView.
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(true)),
            &NSString::from_str("allowsPictureInPictureMediaPlayback"),
        );
        // Fullscreen API; off by default in WKWebView.
        configuration
            .preferences()
            .setElementFullscreenEnabled(true);
        // The default UA lacks the Safari token, and some sites then serve a reduced page.
        configuration.setApplicationNameForUserAgent(Some(&NSString::from_str(&format!(
            "Version/{} Safari/605.1.15",
            safari_version()
        ))));
        crate::window::passwords::install_password_watch(mtm, &configuration);
        crate::window::favicon::install_favicon_watch(mtm, &configuration);
        crate::window::downloads_page::install(mtm, &configuration);
        configuration
    }
}

pub(crate) fn safari_version() -> String {
    NSBundle::bundleWithPath(&NSString::from_str("/Applications/Safari.app"))
        .and_then(|bundle| {
            bundle.objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))
        })
        .and_then(|value| value.downcast::<NSString>().ok())
        .map_or_else(|| "18.0".to_owned(), |v| v.to_string())
}

pub(crate) fn load(web_view: &WKWebView, url: &Url) {
    if let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) {
        let request = NSURLRequest::requestWithURL(&ns_url);
        web_view.load_request(&request);
    }
}

pub(crate) fn tab_label(web_view: &WKWebView) -> String {
    if let Some(title) = web_view.page_title().map(|t| t.to_string())
        && !title.is_empty()
    {
        return title;
    }
    // Going back or forward, the page has no title until it loads, but its history entry has one.
    // SAFETY: Only reads the back-forward list's current item and its title.
    let history_title = unsafe {
        web_view
            .backForwardList()
            .currentItem()
            .and_then(|item| item.title())
    }
    .map(|t| t.to_string());
    if let Some(title) = history_title
        && !title.is_empty()
    {
        return title;
    }
    web_view
        .url()
        .and_then(|u| u.host())
        .map_or_else(|| tr!("window-new-tab-label"), |h| h.to_string())
}

/// Audio-muted bit of `_WKMediaMutedState`.
pub(crate) const MEDIA_AUDIO_MUTED: usize = 1 << 0;

/// Whether `object` implements `selector`. Private APIs may vanish in OS updates and calling a
/// missing one throws, so check first.
pub(crate) fn responds_to<T: Message>(object: &T, selector: Sel) -> bool {
    // SAFETY: respondsToSelector: is an NSObject method taking a SEL and returning BOOL.
    unsafe { msg_send![object, respondsToSelector: selector] }
}

/// Whether the page is playing audio (private `_isPlayingAudio`).
pub(crate) fn is_playing_audio(web_view: &WKWebView) -> bool {
    if !responds_to(web_view, sel!(_isPlayingAudio)) {
        return false;
    }
    // SAFETY: A private property checked above; a getter returning BOOL.
    unsafe { msg_send![web_view, _isPlayingAudio] }
}

fn media_muted_state(web_view: &WKWebView) -> Option<usize> {
    if !responds_to(web_view, sel!(_mediaMutedState))
        || !responds_to(web_view, sel!(_setPageMuted:))
    {
        return None;
    }
    // SAFETY: A private property checked above; a getter returning `_WKMediaMutedState` (NSUInteger bits).
    Some(unsafe { msg_send![web_view, _mediaMutedState] })
}

pub(crate) fn is_muted(web_view: &WKWebView) -> bool {
    media_muted_state(web_view).is_some_and(|state| state & MEDIA_AUDIO_MUTED != 0)
}

/// Mutes or unmutes page audio (private `_setPageMuted:`), leaving camera and other capture state alone.
pub(crate) fn set_muted(web_view: &WKWebView, muted: bool) {
    let Some(state) = media_muted_state(web_view) else {
        return;
    };
    let state = if muted {
        state | MEDIA_AUDIO_MUTED
    } else {
        state & !MEDIA_AUDIO_MUTED
    };
    // SAFETY: A private method checked in media_muted_state; takes `_WKMediaMutedState` (NSUInteger bits) and returns nothing.
    unsafe {
        let _: () = msg_send![web_view, _setPageMuted: state];
    }
}

/// Toggles private API settings for web views the agent operates in the background.
///
/// - Disabling `_setWindowOcclusionDetectionEnabled:` keeps work from being throttled while occluded.
/// - Enabling `_setShouldSuppressFirstResponderChanges:` keeps in-page focus changes from stealing
///   the window's first responder (e.g. a field the user is typing in).
///
/// Does nothing where unavailable (it still works, but slower while hidden and may steal focus).
pub(crate) fn set_agent_operating(web_view: &WKWebView, operating: bool) {
    // SAFETY: Checked with respondsToSelector:, then calls methods taking a single BOOL.
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setWindowOcclusionDetectionEnabled:)];
        if responds {
            let _: () = msg_send![web_view, _setWindowOcclusionDetectionEnabled: !operating];
        }
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setShouldSuppressFirstResponderChanges:)];
        if responds {
            let _: () = msg_send![web_view, _setShouldSuppressFirstResponderChanges: operating];
        }
    }
}

/// Opacity of the shadow along the edge of the page that slides during a swipe back or forward.
const SWIPE_SHADOW_OPACITY: f32 = 0.22;
/// WebKit's name for that shadow's layer.
const SWIPE_SHADOW_LAYER: &str = "Gesture Swipe Shadow Layer";
/// How deep below the web view's layer the swipe layers are looked for.
const SWIPE_LAYER_DEPTH: usize = 3;

/// Darkens the shadow WebKit draws beside the sliding page during swipe navigation (private
/// `_setDidMoveSwipeSnapshotCallback:`, called as the gesture moves). Does nothing where
/// unavailable, or if WebKit renames the layer; the default faint shadow remains.
pub(crate) fn darken_swipe_shadow(web_view: &WKWebView) {
    if !responds_to(web_view, sel!(_setDidMoveSwipeSnapshotCallback:)) {
        return;
    }
    let weak = objc2::rc::Weak::from_retained(&web_view.retain());
    let callback = block2::RcBlock::new(move |_rect: objc2_foundation::NSRect| {
        if let Some(web_view) = weak.load() {
            // SAFETY: NSView's `layer` returns its CALayer or nil.
            let layer: Option<Retained<AnyObject>> = unsafe { msg_send![&*web_view, layer] };
            if let Some(layer) = layer {
                darken_swipe_shadow_layer(&layer, SWIPE_LAYER_DEPTH);
            }
        }
    });
    // SAFETY: Checked with respondsToSelector:; takes a block of `void (^)(CGRect)`, which it
    // copies. The block holds the web view weakly, so there is no cycle.
    unsafe {
        let _: () = msg_send![web_view, _setDidMoveSwipeSnapshotCallback: &*callback];
    }
}

/// `layer` is a CALayer.
fn darken_swipe_shadow_layer(layer: &AnyObject, depth: usize) {
    // SAFETY: CALayer's `sublayers` returns an NSArray of CALayers or nil.
    let sublayers: Option<Retained<objc2_foundation::NSArray<AnyObject>>> =
        unsafe { msg_send![layer, sublayers] };
    for sublayer in sublayers.iter().flat_map(|s| s.iter()) {
        // SAFETY: CALayer's `name` returns an NSString or nil.
        let name: Option<Retained<NSString>> = unsafe { msg_send![&*sublayer, name] };
        if name.is_some_and(|name| name.to_string() == SWIPE_SHADOW_LAYER) {
            // SAFETY: CALayer's `opacity` is a float property; WebKit's swipe layers disable
            // implicit animations.
            unsafe {
                let opacity: f32 = msg_send![&*sublayer, opacity];
                if (opacity - SWIPE_SHADOW_OPACITY).abs() > f32::EPSILON {
                    let _: () = msg_send![&*sublayer, setOpacity: SWIPE_SHADOW_OPACITY];
                }
            }
        } else if depth > 0 {
            darken_swipe_shadow_layer(&sublayer, depth - 1);
        }
    }
}

/// Whether [`frame_tree`] is available (private `_frames:`).
pub(crate) fn can_list_frames(web_view: &WKWebView) -> bool {
    responds_to(web_view, sel!(_frames:))
}

/// Passes the page's frame tree (a `_WKFrameTreeNode` for the main frame, with `info` and
/// `childFrames`) to `done`; check [`can_list_frames`] first.
pub(crate) fn frame_tree(
    web_view: &WKWebView,
    done: impl FnOnce(Option<Retained<AnyObject>>) + 'static,
) {
    let done = std::cell::Cell::new(Some(done));
    let block = block2::RcBlock::new(move |node: *mut AnyObject| {
        if let Some(done) = done.take() {
            // SAFETY: WebKit passes a frame tree node or nil, valid during the call.
            done(unsafe { Retained::retain(node) });
        }
    });
    // SAFETY: The caller checked that the private method exists; it takes a block receiving
    // the root node, which WebKit calls once on the main thread.
    unsafe {
        let _: () = msg_send![web_view, _frames: &*block];
    }
}

/// WebKit's ID of a frame (private `_handle.frameID`), stable while the frame exists.
pub(crate) fn frame_id(info: &WKFrameInfo) -> Option<u64> {
    if !responds_to(info, sel!(_handle)) {
        return None;
    }
    // SAFETY: `_handle` returns a `_WKFrameHandle` or nil.
    let handle: Option<Retained<AnyObject>> = unsafe { msg_send![info, _handle] };
    let handle = handle.filter(|h| responds_to(&**h, sel!(frameID)))?;
    // SAFETY: `frameID` on a `_WKFrameHandle` returns an unsigned 64-bit integer.
    Some(unsafe { msg_send![&*handle, frameID] })
}

/// Whether [`simulate_mouse_move`] is available (private `_simulateMouseMove:`).
pub(crate) fn can_simulate_mouse_move(web_view: &WKWebView) -> bool {
    responds_to(web_view, sel!(_simulateMouseMove:))
}

/// Passes a mouse-moved event to the page. WKWebView gets these from its tracking area, not
/// through `mouseMoved:`. Does nothing where the private method is unavailable.
pub(crate) fn simulate_mouse_move(web_view: &WKWebView, event: &NSEvent) {
    if can_simulate_mouse_move(web_view) {
        // SAFETY: Checked above; `_simulateMouseMove:` takes an NSEvent and returns nothing.
        unsafe {
            let _: () = msg_send![web_view, _simulateMouseMove: event];
        }
    }
}

/// Whether [`after_pending_mouse_events`] is available (private `_doAfterProcessingAllPendingMouseEvents:`).
pub(crate) fn can_wait_for_mouse_events(web_view: &WKWebView) -> bool {
    responds_to(web_view, sel!(_doAfterProcessingAllPendingMouseEvents:))
}

/// Calls `f` once the page has handled the mouse events sent so far; check
/// [`can_wait_for_mouse_events`] first.
pub(crate) fn after_pending_mouse_events(web_view: &WKWebView, f: impl FnOnce() + 'static) {
    let f = std::cell::Cell::new(Some(f));
    let block = block2::RcBlock::new(move || {
        if let Some(f) = f.take() {
            f();
        }
    });
    // SAFETY: The caller checked that the private method exists; it takes a block with no
    // arguments or result, which WebKit calls once on the main thread.
    unsafe {
        let _: () = msg_send![web_view, _doAfterProcessingAllPendingMouseEvents: &*block];
    }
}

/// Opens the Web Inspector inside Noctis (private `_inspector`).
///
/// Private API, so not App Store compatible and may break in OS updates; does nothing if unavailable.
pub(crate) fn show_inspector(web_view: &WKWebView) {
    // SAFETY: Checked with respondsToSelector: first. `_inspector` returns a WKInspector or nil;
    // `show` takes and returns nothing.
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

/// Makes the docked Web Inspector attach beside `view` (sharing its superview) and resize `view`
/// instead of the web view (private `_setInspectorAttachmentView:`; WebKit keeps it weakly).
/// Does nothing if unavailable.
pub(crate) fn set_inspector_attachment_view(web_view: &WKWebView, view: &NSView) {
    // SAFETY: Checked with respondsToSelector: first; the setter takes an NSView.
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setInspectorAttachmentView:)];
        if responds {
            let _: () = msg_send![web_view, _setInspectorAttachmentView: view];
        }
    }
}

/// The tab's private WKInspector (`_inspector`); `None` if unavailable.
fn inspector_of(web_view: &WKWebView) -> Option<Retained<AnyObject>> {
    // SAFETY: Checked with respondsToSelector: first; `_inspector` returns a WKInspector or nil.
    unsafe {
        let responds: bool = msg_send![web_view, respondsToSelector: sel!(_inspector)];
        if !responds {
            return None;
        }
        let inspector: *mut AnyObject = msg_send![web_view, _inspector];
        Retained::retain(inspector)
    }
}

/// Connects the Web Inspector frontend (a WKWebView) without a window, via private `inspectorWebView`.
/// The agent's developer tools use it to send inspector protocol messages. `None` if unavailable.
pub(crate) fn connect_inspector_frontend(web_view: &WKWebView) -> Option<Retained<WKWebView>> {
    let inspector = inspector_of(web_view)?;
    // SAFETY: Checked with respondsToSelector: first. `connect` attaches the inspector without a window
    // (no args, no return); `inspectorWebView` returns the frontend WKWebView.
    let frontend = unsafe {
        let responds: bool = msg_send![&*inspector, respondsToSelector: sel!(connect)];
        if !responds {
            return None;
        }
        let _: () = msg_send![&*inspector, connect];
        let responds: bool = msg_send![&*inspector, respondsToSelector: sel!(inspectorWebView)];
        if !responds {
            return None;
        }
        let frontend: *mut AnyObject = msg_send![&*inspector, inspectorWebView];
        Retained::retain(frontend)?
    };
    let frontend = frontend.downcast::<WKWebView>().ok()?;
    // A windowless frontend counts as a hidden page, so the timers driving protocol handling get
    // throttled. Disable that via private preferences when available.
    // SAFETY: Only reads the frontend's configuration and its WKPreferences.
    let preferences = unsafe { frontend.configuration().preferences() };
    // SAFETY: Checked with respondsToSelector:, then calls setters taking a single BOOL.
    unsafe {
        if msg_send![&*preferences, respondsToSelector: sel!(_setHiddenPageDOMTimerThrottlingEnabled:)]
        {
            let _: () = msg_send![&*preferences, _setHiddenPageDOMTimerThrottlingEnabled: false];
        }
        if msg_send![&*preferences, respondsToSelector: sel!(_setHiddenPageDOMTimerThrottlingAutoIncreases:)]
        {
            let _: () =
                msg_send![&*preferences, _setHiddenPageDOMTimerThrottlingAutoIncreases: false];
        }
        if msg_send![&*preferences, respondsToSelector: sel!(_setPageVisibilityBasedProcessSuppressionEnabled:)]
        {
            let _: () =
                msg_send![&*preferences, _setPageVisibilityBasedProcessSuppressionEnabled: false];
        }
    }
    Some(frontend)
}

/// Closes the connected inspector when its window isn't shown (once the agent is done with it).
pub(crate) fn close_hidden_inspector(web_view: &WKWebView) {
    let Some(inspector) = inspector_of(web_view) else {
        return;
    };
    // SAFETY: Checked with respondsToSelector: first; `isVisible` returns BOOL, `close` takes and returns nothing.
    unsafe {
        let responds: bool = msg_send![&*inspector, respondsToSelector: sel!(isVisible)];
        let visible: bool = responds && msg_send![&*inspector, isVisible];
        let closable: bool = msg_send![&*inspector, respondsToSelector: sel!(close)];
        if !visible && closable {
            let _: () = msg_send![&*inspector, close];
        }
    }
}

/// Scales the page view (private `_setViewScale:`), used by responsive design mode to fit devices
/// larger than the screen. Layout width becomes the web view width divided by `scale`.
pub(crate) fn set_view_scale(web_view: &WKWebView, scale: f64) {
    // SAFETY: Checked with respondsToSelector: first; `_setViewScale:` takes a CGFloat and returns nothing.
    unsafe {
        let responds: bool = msg_send![web_view, respondsToSelector: sel!(_setViewScale:)];
        if responds {
            let _: () = msg_send![web_view, _setViewScale: scale];
        }
    }
}

/// Overrides the page's devicePixelRatio (private `_setOverrideDeviceScaleFactor:`); 0 clears it.
pub(crate) fn set_device_scale_override(web_view: &WKWebView, scale: f64) {
    // SAFETY: Checked with respondsToSelector: first; `_setOverrideDeviceScaleFactor:` takes a CGFloat and returns nothing.
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setOverrideDeviceScaleFactor:)];
        if responds {
            let _: () = msg_send![web_view, _setOverrideDeviceScaleFactor: scale];
        }
    }
}

/// For ⌘-click or middle-click on a link, whether the new tab comes to the front (with ⇧).
/// `None` for other actions.
pub(crate) fn link_new_tab_disposition(action: &WKNavigationAction) -> Option<Activation> {
    if action.navigation_type() != WKNavigationType::LinkActivated {
        return None;
    }
    let flags = action.modifier_flags();
    // buttonNumber: 0 left, 1 right, 2 middle.
    let middle = action.button_number() == 2;
    if !(flags.contains(NSEventModifierFlags::Command) || middle) {
        return None;
    }
    Some(if flags.contains(NSEventModifierFlags::Shift) {
        Activation::Foreground
    } else {
        Activation::Background
    })
}

/// A plain ⇧-left-click on a link, which opens a preview.
pub(crate) fn is_peek_click(action: &WKNavigationAction) -> bool {
    let flags = action.modifier_flags();
    action.navigation_type() == WKNavigationType::LinkActivated
        && action.button_number() == 0
        && flags.contains(NSEventModifierFlags::Shift)
        && !flags.intersects(
            NSEventModifierFlags::Command
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Control,
        )
}

pub(crate) fn permission_decision(granted: bool) -> WKPermissionDecision {
    if granted {
        WKPermissionDecision::Grant
    } else {
        WKPermissionDecision::Deny
    }
}

pub(crate) fn is_attachment(response: &NSURLResponse) -> bool {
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

/// Shows the blocked-port error page while keeping the requested URL.
pub(crate) fn show_blocked_port_page(
    web_view: &WKWebView,
    url: &NSURL,
    port: u16,
) -> Retained<WKNavigation> {
    let html = security::blocked_port_page(port);
    // A blocked-port base URL would block the HTML load too. A simulated response does no network
    // I/O and keeps the requested URL in the address bar.
    let request = NSURLRequest::requestWithURL(url);
    // SAFETY: Passes a valid request and HTML string on the main thread.
    unsafe {
        web_view.loadSimulatedRequest_responseHTMLString(&request, &NSString::from_str(&html))
    }
}

/// Simple error page for failed loads; returns the navigation if one was started.
pub(crate) fn show_error_page(
    web_view: &WKWebView,
    error: &NSError,
) -> Option<Retained<WKNavigation>> {
    // Skip cancellations by the user or page, and switches to download.
    let code = error.code();
    if code == NSURLErrorCancelled || code == WEB_KIT_ERROR_FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE
    {
        return None;
    }
    let failing_url = error
        .userInfo()
        .objectForKey(&NSString::from_str("NSErrorFailingURLKey"))
        .and_then(|value| value.downcast::<NSURL>().ok());
    // Certificate errors show the reason and a "show anyway" option.
    if let Some(html) = security::certificate_error_page(web_view, error) {
        return web_view.load_html(&html, failing_url.as_deref());
    }
    let html = security::error_page(&error.localizedDescription().to_string());
    web_view.load_html(&html, failing_url.as_deref())
}

/// `WebKitErrorFrameLoadInterruptedByPolicyChange` (WebKitErrors.h), sent when a load turns into a download.
const WEB_KIT_ERROR_FRAME_LOAD_INTERRUPTED_BY_POLICY_CHANGE: isize = 102;

/// The URL and port if this is a main-frame navigation to a blocked port.
pub(crate) fn blocked_port_of(action: &WKNavigationAction) -> Option<(Retained<NSURL>, u16)> {
    if !action.targets_main_frame() {
        return None;
    }
    let url = action.request_url()?;
    let parsed = Url::parse(&url.absoluteString()?.to_string()).ok()?;
    let port = noctis_core::page::blocked_port(&parsed)?;
    Some((url, port))
}
