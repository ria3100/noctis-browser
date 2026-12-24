// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WKWebView configuration and small web view helpers, including WebKit private APIs.

use crate::cocoa::{NavigationActionExt, NavigationResponseExt, WebViewExt};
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
use crate::space::{DataScope, ProfileId, SpaceId};
use crate::window::Activation;

/// `WKNavigationAction.buttonNumber` of a click with the left button. It holds the button as a
/// mask (left 1, right 2, middle 4), and 0 when no mouse button caused the navigation, as for
/// clicks made by scripts.
const LEFT_BUTTON: isize = 1;
/// `WKNavigationAction.buttonNumber` of a click with the middle button.
const MIDDLE_BUTTON: isize = 4;

thread_local! {
    /// Per-profile configurations (including the data store), shared by all windows and spaces.
    static CONFIGURATIONS: RefCell<HashMap<ProfileId, Retained<WKWebViewConfiguration>>> =
        RefCell::new(HashMap::new());
}

pub(crate) fn profile_configuration(
    mtm: MainThreadMarker,
    profile: &ProfileId,
) -> Retained<WKWebViewConfiguration> {
    CONFIGURATIONS.with(|configurations| {
        configurations
            .borrow_mut()
            .entry(profile.clone())
            .or_insert_with(|| {
                let store = profile_data_store(mtm, profile);
                let configuration = make_configuration(mtm, &store);
                let scope = DataScope::Profile(profile.clone());
                crate::extensions::attach(mtm, &configuration, &scope, &store);
                configuration
            })
            .clone()
    })
}

/// The configuration for tabs of `space`, which use its profile's.
pub(crate) fn space_configuration(
    mtm: MainThreadMarker,
    space: &SpaceId,
) -> Option<Retained<WKWebViewConfiguration>> {
    let profile = crate::space::profile_of(space)?;
    Some(profile_configuration(mtm, &profile))
}

/// Call when deleting a profile, before removing its data store.
pub(crate) fn forget_profile_configuration(profile: &ProfileId) {
    CONFIGURATIONS.with(|configurations| configurations.borrow_mut().remove(profile));
}

/// Data store ID of a profile, which is its ID.
pub(crate) fn profile_store_id(profile: &ProfileId) -> Option<Retained<NSUUID>> {
    NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(profile.as_str()))
}

/// The temporary profile uses a non-persistent store.
pub(crate) fn profile_data_store(
    mtm: MainThreadMarker,
    profile: &ProfileId,
) -> Retained<WKWebsiteDataStore> {
    let id = profile_store_id(profile).filter(|_| !crate::profile::is_temporary());
    // SAFETY: Creates or fetches a data store on the main thread.
    let store = unsafe {
        match id {
            Some(id) => WKWebsiteDataStore::dataStoreForIdentifier(&id, mtm),
            None => WKWebsiteDataStore::nonPersistentDataStore(mtm),
        }
    };
    crate::notifications::attach_data_store(&store, profile);
    store
}

pub(crate) fn private_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: Only creates a non-persistent data store.
    let store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm) };
    let configuration = make_configuration(mtm, &store);
    crate::extensions::attach(mtm, &configuration, &DataScope::Private, &store);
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

/// Loads `url` for the user, showing it in the address bar until the load commits or ends
/// (`page_url`). Loads a page or an agent starts use `load`.
pub(crate) fn load_for_user(web_view: &WKWebView, url: &Url) {
    if let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) {
        crate::page_url::load_for_user(web_view, &ns_url);
    }
}

/// Sidebar label of a tab, cut for display.
pub(crate) fn tab_label(web_view: &WKWebView) -> String {
    crate::ui::display_text(&full_tab_label(web_view)).into_owned()
}

fn full_tab_label(web_view: &WKWebView) -> String {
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
    crate::page_url::shown(web_view)
        .and_then(|u| url::Url::parse(&u).ok()?.host_str().map(str::to_owned))
        .unwrap_or_else(|| tr!("window-new-tab-label"))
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

/// Keeps the page's own focus changes (`focus()`, `autofocus`) from making the web view the
/// window's first responder, so a page can't take the keyboard from another field, pane or tab.
/// Clicks, the Tab key and Noctis itself still move the first responder; within a web view that
/// already has it, the page moves focus as usual. Set on every tab and never lifted. Private
/// `_setShouldSuppressFirstResponderChanges:`; does nothing where unavailable.
pub(crate) fn suppress_page_focus(web_view: &WKWebView) {
    // SAFETY: Checked with respondsToSelector:, then calls a method taking a single BOOL.
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setShouldSuppressFirstResponderChanges:)];
        if responds {
            let _: () = msg_send![web_view, _setShouldSuppressFirstResponderChanges: true];
        }
    }
}

/// Toggles private API settings for web views the agent operates in the background: disabling
/// `_setWindowOcclusionDetectionEnabled:` keeps work from being throttled while occluded. Page
/// focus stays suppressed either way (`suppress_page_focus`).
///
/// Does nothing where unavailable (it still works, but slower while hidden).
pub(crate) fn set_agent_operating(web_view: &WKWebView, operating: bool) {
    // SAFETY: Checked with respondsToSelector:, then calls a method taking a single BOOL.
    unsafe {
        let responds: bool =
            msg_send![web_view, respondsToSelector: sel!(_setWindowOcclusionDetectionEnabled:)];
        if responds {
            let _: () = msg_send![web_view, _setWindowOcclusionDetectionEnabled: !operating];
        }
    }
    suppress_page_focus(web_view);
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
    let middle = action.button_number() == MIDDLE_BUTTON;
    if !(flags.contains(NSEventModifierFlags::Command) || middle) {
        return None;
    }
    Some(if flags.contains(NSEventModifierFlags::Shift) {
        Activation::Foreground
    } else {
        Activation::Background
    })
}

/// A plain ⇧-left-click on a link, which opens a preview. Clicks made by scripts have no button
/// and do not.
pub(crate) fn is_peek_click(action: &WKNavigationAction) -> bool {
    action.navigation_type() == WKNavigationType::LinkActivated
        && opens_peek(action.button_number(), action.modifier_flags())
}

fn opens_peek(button: isize, flags: NSEventModifierFlags) -> bool {
    button == LEFT_BUTTON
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

/// Whether a response is to be saved, not shown. Attachments count in every frame: a site may send
/// untrusted files that way so that they never run in its origin.
pub(crate) fn is_download(response: &impl NavigationResponseExt) -> bool {
    is_attachment(&response.url_response())
        || (response.is_for_main_frame() && !response.can_show_mime_type())
}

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

#[cfg(test)]
mod tests {
    use objc2::AllocAnyThread;
    use objc2_app_kit::NSEventModifierFlags;

    use super::{LEFT_BUTTON, MIDDLE_BUTTON, opens_peek};

    #[test]
    fn only_a_real_shift_left_click_opens_a_preview() {
        assert!(opens_peek(LEFT_BUTTON, NSEventModifierFlags::Shift));
        assert!(!opens_peek(0, NSEventModifierFlags::Shift), "script click");
        assert!(!opens_peek(MIDDLE_BUTTON, NSEventModifierFlags::Shift));
        assert!(!opens_peek(LEFT_BUTTON, NSEventModifierFlags::empty()));
        assert!(!opens_peek(
            LEFT_BUTTON,
            NSEventModifierFlags::Shift | NSEventModifierFlags::Command
        ));
    }

    use objc2::rc::Retained;
    use objc2_foundation::{NSDictionary, NSHTTPURLResponse, NSString, NSURL, NSURLResponse};

    use super::is_download;
    use crate::cocoa::NavigationResponseExt;

    struct Response {
        main_frame: bool,
        can_show: bool,
        disposition: Option<&'static str>,
    }

    impl NavigationResponseExt for Response {
        fn is_for_main_frame(&self) -> bool {
            self.main_frame
        }
        fn can_show_mime_type(&self) -> bool {
            self.can_show
        }
        fn url_response(&self) -> Retained<NSURLResponse> {
            let url = NSURL::URLWithString(&NSString::from_str("https://192.0.2.1/file")).unwrap();
            let headers = self.disposition.map(|value| {
                NSDictionary::from_slices(
                    &[&*NSString::from_str("Content-Disposition")],
                    &[&*NSString::from_str(value)],
                )
            });
            NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
                NSHTTPURLResponse::alloc(),
                &url,
                200,
                None,
                headers.as_deref(),
            )
            .unwrap()
            .into_super()
        }
    }

    fn responses(disposition: Option<&'static str>) -> [Response; 4] {
        [(true, true), (true, false), (false, true), (false, false)].map(
            |(main_frame, can_show)| Response {
                main_frame,
                can_show,
                disposition,
            },
        )
    }

    #[test]
    fn attachments_are_downloads_in_every_frame() {
        for value in ["attachment", " Attachment; filename=\"a.html\""] {
            assert_eq!(
                responses(Some(value)).map(|r| is_download(&r)),
                [true, true, true, true]
            );
        }
    }

    #[test]
    fn other_responses_are_downloads_only_when_the_page_cannot_be_shown() {
        for disposition in [None, Some("inline"), Some("inline; filename=attachment")] {
            assert_eq!(
                responses(disposition).map(|r| is_download(&r)),
                [false, true, false, false]
            );
        }
    }
}
