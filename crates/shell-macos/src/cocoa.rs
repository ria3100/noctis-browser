//! Safe wrappers for Apple APIs that objc2 marks unsafe but whose preconditions always hold
//! given the argument types and AppKit / WebKit guarantees.
//!
//! APIs whose preconditions the caller must uphold (KVO registration, delegates,
//! `setInteractionState`, ...) don't belong here and stay unsafe at the call site.

use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSButton, NSControl, NSEventModifierFlags, NSMenuItem, NSPasteboardType,
    NSPasteboardTypeString, NSPopUpButton, NSTextField, NSToolbarItem, NSWindow,
};
use objc2_foundation::{
    NSError, NSHTTPCookieAcceptPolicy, NSOperationQueue, NSString, NSURL, NSURLRequest,
    NSURLRequestCachePolicy, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};
use objc2_web_kit::{
    WKContentWorld, WKNavigation, WKNavigationAction, WKNavigationResponse, WKNavigationType,
    WKWebView,
};

/// Controls that send `action` to `target` when activated (buttons, menu items, toolbar items).
pub(crate) trait TargetAction {
    /// Sets `target` and `action`.
    ///
    /// Sound for any arguments: AppKit holds the target weakly, so it never dangles, and checks
    /// `respondsToSelector:` before sending `- (void)action:(id)sender`, so any SEL is fine.
    fn set_target_action(&self, target: &AnyObject, action: Sel);
}

impl TargetAction for NSControl {
    fn set_target_action(&self, target: &AnyObject, action: Sel) {
        // SAFETY: The target is weak and AppKit checks the action before sending (see trait doc).
        unsafe {
            self.setTarget(Some(target));
            self.setAction(Some(action));
        }
    }
}

impl TargetAction for NSMenuItem {
    fn set_target_action(&self, target: &AnyObject, action: Sel) {
        // SAFETY: As for NSControl; NSMenuItem's target is also weak.
        unsafe {
            self.setTarget(Some(target));
            self.setAction(Some(action));
        }
    }
}

impl TargetAction for NSToolbarItem {
    fn set_target_action(&self, target: &AnyObject, action: Sel) {
        // SAFETY: As for NSControl; NSToolbarItem's target is also weak.
        unsafe {
            self.setTarget(Some(target));
            self.setAction(Some(action));
        }
    }
}

/// Menu item. Without a target, the action is sent along the responder chain.
pub(crate) fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    // SAFETY: AppKit checks the action before sending it (see `TargetAction`).
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    }
}

/// Appends an item to a pop-up button. Unlike `addItemWithTitle:`, an item with the same title
/// is kept, so item indices stay in step with the list they were built from.
pub(crate) fn add_popup_item(popup: &NSPopUpButton, title: &str) {
    if let Some(menu) = popup.menu() {
        menu.addItem(&menu_item(popup.mtm(), title, None, ""));
    }
}

/// Attaches an object (retained by the item) for the action to read.
pub(crate) fn set_represented_object(item: &NSMenuItem, object: &AnyObject) {
    // SAFETY: The item only retains representedObject; AppKit never uses it.
    // Readers check its type with a downcast.
    unsafe { item.setRepresentedObject(Some(object)) };
}

pub(crate) fn button(
    mtm: MainThreadMarker,
    title: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    // SAFETY: As for `TargetAction`: weak target, action checked before sending.
    unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action),
            mtm,
        )
    }
}

/// Prevents AppKit from releasing the window on close, which would double-free with `Retained`.
pub(crate) fn keep_when_closed(window: &NSWindow) {
    // SAFETY: Setting false is always safe; only true risks a double release with `Retained`.
    unsafe { window.setReleasedWhenClosed(false) };
}

pub(crate) fn select_all_text(field: &NSTextField) {
    // SAFETY: The sender is unused and may be nil.
    unsafe { field.selectText(None) };
}

pub(crate) fn pasteboard_string_type() -> &'static NSPasteboardType {
    // SAFETY: Reads an immutable constant defined by AppKit.
    unsafe { NSPasteboardTypeString }
}

/// WKWebView operations whose preconditions are met by the argument types alone.
pub(crate) trait WebViewExt {
    fn url(&self) -> Option<Retained<NSURL>>;
    fn page_title(&self) -> Option<Retained<NSString>>;
    fn load_request(&self, request: &NSURLRequest) -> Option<Retained<WKNavigation>>;
    fn load_url(&self, url: &NSURL) -> Option<Retained<WKNavigation>>;
    /// `base` is both the base for relative URLs and the URL shown in the address bar.
    fn load_html(&self, html: &str, base: Option<&NSURL>) -> Option<Retained<WKNavigation>>;
    fn reload_page(&self);
    /// Reloads without using cached responses.
    fn reload_from_origin(&self);
    fn go_back(&self);
    fn go_forward(&self);
    fn stop_loading(&self);
    fn is_loading(&self) -> bool;
    fn can_go_back(&self) -> bool;
    fn can_go_forward(&self) -> bool;
    fn page_zoom(&self) -> f64;
    fn set_page_zoom(&self, zoom: f64);
    /// Back/forward history and other state, for session saving.
    fn interaction_state(&self) -> Option<Retained<AnyObject>>;
    /// The completion handler runs on the main thread with the result and error (each may be nil).
    fn evaluate_script(
        &self,
        script: &str,
        completion: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    );
    /// `evaluate_script` in the main frame's client world, where the page's own scripts can't
    /// change the functions the script calls.
    fn evaluate_in_client_world(
        &self,
        script: &str,
        completion: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    );
    /// Pauses all audio and video on the page, including iframes.
    fn pause_all_media(&self);
}

// SAFETY (all unsafe blocks below): WKWebView is MainThreadOnly, so `&self` proves we are on the
// main thread, and every argument is just a value of the declared type.
impl WebViewExt for WKWebView {
    fn url(&self) -> Option<Retained<NSURL>> {
        // SAFETY: No-argument getter.
        unsafe { self.URL() }
    }
    fn page_title(&self) -> Option<Retained<NSString>> {
        // SAFETY: No-argument getter.
        unsafe { self.title() }
    }
    fn load_request(&self, request: &NSURLRequest) -> Option<Retained<WKNavigation>> {
        if let Some(url) = request.URL().and_then(|u| u.absoluteString()) {
            crate::window::downloads_page::expect_app_load(self, &url.to_string());
        }
        // SAFETY: Passes a valid NSURLRequest.
        unsafe { self.loadRequest(request) }
    }
    fn load_url(&self, url: &NSURL) -> Option<Retained<WKNavigation>> {
        self.load_request(&NSURLRequest::requestWithURL(url))
    }
    fn load_html(&self, html: &str, base: Option<&NSURL>) -> Option<Retained<WKNavigation>> {
        // SAFETY: Passes an HTML string and a valid NSURL or nil.
        unsafe { self.loadHTMLString_baseURL(&NSString::from_str(html), base) }
    }
    fn reload_page(&self) {
        // SAFETY: No-argument method.
        unsafe { self.reload() };
    }
    fn reload_from_origin(&self) {
        // SAFETY: No-argument method.
        unsafe { self.reloadFromOrigin() };
    }
    fn go_back(&self) {
        // SAFETY: No-argument method; does nothing if it can't go back.
        unsafe { self.goBack() };
    }
    fn go_forward(&self) {
        // SAFETY: No-argument method; does nothing if it can't go forward.
        unsafe { self.goForward() };
    }
    fn stop_loading(&self) {
        // SAFETY: No-argument method.
        unsafe { self.stopLoading() };
    }
    fn is_loading(&self) -> bool {
        // SAFETY: No-argument getter.
        unsafe { self.isLoading() }
    }
    fn can_go_back(&self) -> bool {
        // SAFETY: No-argument getter.
        unsafe { self.canGoBack() }
    }
    fn can_go_forward(&self) -> bool {
        // SAFETY: No-argument getter.
        unsafe { self.canGoForward() }
    }
    fn page_zoom(&self) -> f64 {
        // SAFETY: No-argument getter.
        unsafe { self.pageZoom() }
    }
    fn set_page_zoom(&self, zoom: f64) {
        // SAFETY: Passes a zoom factor.
        unsafe { self.setPageZoom(zoom) };
    }
    fn interaction_state(&self) -> Option<Retained<AnyObject>> {
        // SAFETY: No-argument getter.
        unsafe { self.interactionState() }
    }
    fn evaluate_script(
        &self,
        script: &str,
        completion: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    ) {
        // SAFETY: Passes a string and a correctly typed completion handler or nil.
        unsafe {
            self.evaluateJavaScript_completionHandler(&NSString::from_str(script), completion);
        }
    }
    fn evaluate_in_client_world(
        &self,
        script: &str,
        completion: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>>,
    ) {
        // SAFETY: Reads a world provided by WebKit, then passes a string, the main frame (nil),
        // the world and a correctly typed completion handler or nil.
        unsafe {
            let world = WKContentWorld::defaultClientWorld(self.mtm());
            self.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(script),
                None,
                &world,
                completion,
            );
        }
    }
    fn pause_all_media(&self) {
        // SAFETY: Called with no completion handler (nil).
        unsafe { self.pauseAllMediaPlaybackWithCompletionHandler(None) };
    }
}

/// Getters on the WKNavigationAction WebKit passes to delegates.
pub(crate) trait NavigationActionExt {
    fn navigation_type(&self) -> WKNavigationType;
    fn modifier_flags(&self) -> NSEventModifierFlags;
    /// 0 = left, 1 = right, 2 = middle.
    fn button_number(&self) -> isize;
    fn url_request(&self) -> Retained<NSURLRequest>;
    fn request_url(&self) -> Option<Retained<NSURL>>;
    fn targets_main_frame(&self) -> bool;
    fn should_perform_download(&self) -> bool;
}

// SAFETY (all unsafe blocks below): WKNavigationAction is MainThreadOnly and each block only
// reads a no-argument getter.
impl NavigationActionExt for WKNavigationAction {
    fn navigation_type(&self) -> WKNavigationType {
        // SAFETY: No-argument getter.
        unsafe { self.navigationType() }
    }
    fn modifier_flags(&self) -> NSEventModifierFlags {
        // SAFETY: No-argument getter.
        unsafe { self.modifierFlags() }
    }
    fn button_number(&self) -> isize {
        // SAFETY: No-argument getter.
        unsafe { self.buttonNumber() }
    }
    fn url_request(&self) -> Retained<NSURLRequest> {
        // SAFETY: No-argument getter.
        unsafe { self.request() }
    }
    fn request_url(&self) -> Option<Retained<NSURL>> {
        self.url_request().URL()
    }
    fn targets_main_frame(&self) -> bool {
        // SAFETY: No-argument getter; targetFrame is nil for navigations that open a new window.
        unsafe { self.targetFrame() }.is_some_and(|frame| {
            // SAFETY: No-argument getter.
            unsafe { frame.isMainFrame() }
        })
    }
    fn should_perform_download(&self) -> bool {
        // SAFETY: No-argument getter.
        unsafe { self.shouldPerformDownload() }
    }
}

/// Getters on the WKNavigationResponse WebKit passes to delegates.
pub(crate) trait NavigationResponseExt {
    fn is_for_main_frame(&self) -> bool;
    fn can_show_mime_type(&self) -> bool;
    fn url_response(&self) -> Retained<NSURLResponse>;
}

impl NavigationResponseExt for WKNavigationResponse {
    fn is_for_main_frame(&self) -> bool {
        // SAFETY: No-argument getter on a MainThreadOnly object.
        unsafe { self.isForMainFrame() }
    }
    fn can_show_mime_type(&self) -> bool {
        // SAFETY: As above.
        unsafe { self.canShowMIMEType() }
    }
    fn url_response(&self) -> Retained<NSURLResponse> {
        // SAFETY: As above.
        unsafe { self.response() }
    }
}

/// A session that keeps no cookies, cache or credentials, for requests made outside any profile
/// (icons, search suggestions, filter lists), so servers cannot link them across profiles or
/// across a clearing of browsing data. Completion handlers run on `queue`, or on a background
/// queue when it is `None`.
pub(crate) fn stateless_session(queue: Option<&NSOperationQueue>) -> Retained<NSURLSession> {
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    configuration.setHTTPShouldSetCookies(false);
    configuration.setHTTPCookieAcceptPolicy(NSHTTPCookieAcceptPolicy::Never);
    configuration.setHTTPCookieStorage(None);
    configuration.setURLCache(None);
    configuration.setURLCredentialStorage(None);
    configuration.setRequestCachePolicy(NSURLRequestCachePolicy::ReloadIgnoringLocalCacheData);
    // SAFETY: A session without a delegate, so nothing is called back but completion handlers.
    unsafe {
        NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&configuration, None, queue)
    }
}

thread_local! {
    static BACKGROUND_SESSION: std::cell::OnceCell<Retained<NSURLSession>> =
        const { std::cell::OnceCell::new() };
}

/// The thread's [`stateless_session`] whose completion handlers run on a background queue.
pub(crate) fn background_session() -> Retained<NSURLSession> {
    BACKGROUND_SESSION.with(|cell| cell.get_or_init(|| stateless_session(None)).clone())
}

/// Calls `f` once on the main thread after `seconds`.
pub(crate) fn after(seconds: f64, f: impl FnOnce() + 'static) {
    let f = std::cell::Cell::new(Some(f));
    let block = block2::RcBlock::new(
        move |_timer: std::ptr::NonNull<objc2_foundation::NSTimer>| {
            if let Some(f) = f.take() {
                f();
            }
        },
    );
    // SAFETY: The block runs once on the main run loop, which retains the non-repeating timer.
    unsafe {
        objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            seconds, false, &block,
        );
    }
}

/// `image` drawn `pixels` wide and high, as PNG data.
pub(crate) fn png_data(image: &objc2_app_kit::NSImage, pixels: f64) -> Option<Vec<u8>> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pixels, pixels));
    // SAFETY: `rect` is a valid, writable rect; no context or hints are passed.
    let cg_image =
        unsafe { image.CGImageForProposedRect_context_hints(&raw mut rect, None, None) }?;
    let rep = NSBitmapImageRep::initWithCGImage(
        <NSBitmapImageRep as objc2::AnyThread>::alloc(),
        &cg_image,
    );
    // SAFETY: Passes an empty properties dictionary.
    let data = unsafe {
        rep.representationUsingType_properties(
            NSBitmapImageFileType::PNG,
            &objc2_foundation::NSDictionary::new(),
        )
    }?;
    Some(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::stateless_session;

    #[test]
    fn stateless_sessions_keep_no_cookies_cache_or_credentials() {
        let configuration = stateless_session(None).configuration();
        assert!(!configuration.HTTPShouldSetCookies());
        assert!(configuration.HTTPCookieStorage().is_none());
        assert!(configuration.URLCache().is_none());
        assert!(configuration.URLCredentialStorage().is_none());
    }
}
