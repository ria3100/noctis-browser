// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Link quick preview (Peek): ⇧-click or the context menu shows the link in a card over the page
//! without adding a tab. Clicking outside or Esc closes it; "Open in Tab" turns it into a normal tab,
//! keeping back/forward history. The preview uses the current tab's space data store.
//! HTTPS-Only warnings, downloads and new windows (after the pop-up check) move to a tab, for web
//! addresses only; other schemes only close the preview.

use std::ffi::c_void;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSControl, NSEvent, NSEventModifierFlags,
    NSEventType, NSLineBreakMode, NSResponder, NSTextField, NSTextView, NSTitlePosition, NSView,
    NSVisualEffectMaterial, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{
    NSError, NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration,
    NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest,
};
use objc2_web_kit::{
    WKBackForwardListItem, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKUIDelegate,
    WKWebView, WKWebViewConfiguration, WKWindowFeatures,
};
use url::Url;

use super::tabs::Activation;
use super::{WindowController, controller_for_view};
use crate::cocoa::{NavigationActionExt, NavigationResponseExt, WebViewExt};
use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{Action, PeekAction, PeekControlsSnapshot};
use crate::ui::round_corners;
use crate::ui::tokens::{color, radius};

/// Key code of Esc.
const ESCAPE_KEY_CODE: u16 = 53;

/// Whether `responder` has marked (still being composed) text, such as an input method's.
fn is_composing(responder: &NSResponder) -> bool {
    // SAFETY: hasMarkedText takes no arguments and returns BOOL; it is sent only to responders
    // that implement it (NSTextInputClient).
    responder.respondsToSelector(sel!(hasMarkedText))
        && unsafe { msg_send![responder, hasMarkedText] }
}

/// Inset of the card from the page area's edges.
const CARD_INSET: f64 = 36.0;

/// Height of the card's header (title and buttons).
const HEADER_HEIGHT: f64 = 40.0;

/// Alpha of the dimming overlay.
const DIM_ALPHA: f64 = 0.3;

/// The preview's key path shown in the header.
const URL_KEY: &str = "URL";

/// Shows the preview's URL (`page_url::shown`) in the header `title`.
fn show_url(title: &NSTextField, web_view: &WKWebView) {
    if let Some(url) = crate::page_url::shown(web_view) {
        title.setStringValue(&NSString::from_str(&crate::ui::display_text(
            &noctis_core::link_display::link_display(&url),
        )));
    }
}

/// The URL `page_url` names for the preview `web_view` may have changed.
fn refresh_title(web_view: &WKWebView) {
    if let Some(controller) = controller_for_view(web_view)
        && let Some(peek) = controller.ivars().peek.borrow().as_ref()
        && crate::ui::is_same_object(&*peek.web_view, web_view)
    {
        show_url(&peek.title, web_view);
    }
}

define_class!(
    /// Dimmed area around the card; clicking it closes the preview.
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPeekOverlay"]
    pub(crate) struct PeekOverlay;

    impl PeekOverlay {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.close_peek();
            }
        }
    }
);

define_class!(
    /// Keeps the header label (the ivar) showing the preview's URL (`page_url::shown`).
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPeekURLObserver"]
    #[ivars = Retained<NSTextField>]
    struct PeekUrlObserver;

    impl PeekUrlObserver {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            _key_path: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            let web_view = object.and_then(|o| o.downcast_ref::<WKWebView>());
            if let Some(web_view) = web_view {
                crate::swipe::notify(web_view, &crate::swipe::Event::UrlChanged);
            }
            if let Some(web_view) = web_view {
                show_url(self.ivars(), web_view);
            }
        }
    }
);

define_class!(
    /// Navigation and UI delegate of the preview.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPeekDelegate"]
    struct PeekDelegate;

    unsafe impl NSObjectProtocol for PeekDelegate {}

    unsafe impl WKNavigationDelegate for PeekDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy_for_navigation_action(
            &self,
            web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let Some(controller) = controller_for_view(web_view) else {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                return;
            };
            let url = action.request_url();
            let scheme = url.as_ref().and_then(|u| u.scheme()).map(|s| s.to_string());
            let web = matches!(
                scheme.as_deref(),
                Some("http" | "https" | "about" | "data" | "blob")
            );
            if !action.targets_main_frame() {
                decision_handler.call((WKNavigationActionPolicy::Allow,));
            } else if !web {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                hand_off(&controller, Some(action.url_request()));
            } else {
                let decision = crate::https_only::decide(web_view, action, |origin| {
                    controller.is_http_allowed(web_view, origin)
                });
                match decision {
                    crate::https_only::Decision::Allow => {
                        decision_handler.call((WKNavigationActionPolicy::Allow,));
                    }
                    crate::https_only::Decision::Upgrade(upgraded) => {
                        decision_handler.call((WKNavigationActionPolicy::Cancel,));
                        let request = crate::https_only::upgraded_request(action, &upgraded);
                        let navigation = web_view.load_request(&request);
                        if let Some(from) = &url {
                            crate::page_url::replaced(
                                web_view,
                                from,
                                &upgraded,
                                navigation.as_deref(),
                            );
                        }
                    }
                    crate::https_only::Decision::Warn(..) => {
                        decision_handler.call((WKNavigationActionPolicy::Cancel,));
                        hand_off(&controller, Some(action.url_request()));
                    }
                }
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_policy_for_navigation_response(
            &self,
            web_view: &WKWebView,
            response: &WKNavigationResponse,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            if crate::webkit::is_download(response) {
                decision_handler.call((WKNavigationResponsePolicy::Cancel,));
                if response.is_for_main_frame()
                    && let Some(controller) = controller_for_view(web_view)
                {
                    let url = response.url_response().URL();
                    hand_off(
                        &controller,
                        url.map(|url| NSURLRequest::requestWithURL(&url)),
                    );
                }
            } else {
                decision_handler.call((WKNavigationResponsePolicy::Allow,));
            }
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            crate::page_url::did_commit(web_view);
            crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::Committed);
            refresh_title(web_view);
            crate::swipe::notify(web_view, &crate::swipe::Event::Committed);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional_navigation(
            &self,
            web_view: &WKWebView,
            navigation: Option<&WKNavigation>,
            _error: &NSError,
        ) {
            crate::page_url::did_fail(web_view, navigation);
            crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::Stopped);
            refresh_title(web_view);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            _error: &NSError,
        ) {
            crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::Stopped);
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start_provisional_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
        ) {
            crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::LoadStarted);
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            crate::swipe::notify(web_view, &crate::swipe::Event::Finished);
            crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::Finished);
        }
    }

    /// Private navigation delegate methods.
    impl PeekDelegate {
        #[unsafe(method(_webView:navigation:didSameDocumentNavigation:))]
        fn did_same_document_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            _kind: isize,
        ) {
            crate::page_url::did_same_document(web_view);
            refresh_title(web_view);
        }

        #[unsafe(method(_webView:renderingProgressDidChange:))]
        fn rendering_progress_did_change(&self, web_view: &WKWebView, events: usize) {
            if events & crate::swipe::FIRST_VISUAL_LAYOUT != 0 {
                crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::Drew);
            }
            if let Some(event) = crate::swipe::Event::rendering_progress(events) {
                crate::swipe::notify(web_view, &event);
            }
        }

        #[unsafe(method(_webViewDidBeginNavigationGesture:))]
        fn did_begin_navigation_gesture(&self, web_view: &WKWebView) {
            crate::swipe::notify(web_view, &crate::swipe::Event::GestureBegan);
        }

        #[unsafe(method(_webViewWillEndNavigationGesture:withNavigationToBackForwardListItem:))]
        fn will_end_navigation_gesture(
            &self,
            web_view: &WKWebView,
            item: Option<&WKBackForwardListItem>,
        ) {
            crate::swipe::notify(web_view, &crate::swipe::Event::gesture_end(item, false));
        }

        #[unsafe(method(_webViewDidEndNavigationGesture:withNavigationToBackForwardListItem:))]
        fn did_end_navigation_gesture(
            &self,
            web_view: &WKWebView,
            item: Option<&WKBackForwardListItem>,
        ) {
            crate::swipe::notify(web_view, &crate::swipe::Event::gesture_end(item, true));
        }

        #[unsafe(method(_webViewDidRemoveNavigationGestureSnapshot:))]
        fn did_remove_navigation_gesture_snapshot(&self, web_view: &WKWebView) {
            crate::swipe::notify(web_view, &crate::swipe::Event::SnapshotRemoved);
        }
    }

    unsafe impl WKUIDelegate for PeekDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn create_web_view(
            &self,
            web_view: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _window_features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            if let Some(controller) = controller_for_view(web_view)
                && controller.allows_popup(web_view, action)
            {
                // SAFETY: A no-argument getter of the action WebKit passed in.
                let request = unsafe { action.request() };
                controller.open_from_page(&request);
            }
            None
        }
    }
);

impl PeekDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's init on a freshly allocated instance.
        unsafe { msg_send![super(this), init] }
    }
}

/// Closes the preview and opens `request` in a tab, after the current delegate call returns. An
/// address a tab can't load from a page (an app's scheme, Noctis's pages, files) only closes it.
fn hand_off(controller: &WindowController, request: Option<Retained<NSURLRequest>>) {
    let controller = controller.retain();
    crate::cocoa::after(0.0, move || {
        controller.close_peek();
        if let Some(request) = &request {
            controller.open_from_page(request);
        }
    });
}

impl PeekUrlObserver {
    fn new(mtm: MainThreadMarker, title: &NSTextField) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(title.retain());
        // SAFETY: NSObject's init on a freshly allocated instance.
        unsafe { msg_send![super(this), init] }
    }
}

/// `url` decoded for reading.
fn display_url(url: &NSURL) -> String {
    url.absoluteString()
        .map_or_default(|u| noctis_core::link_display::link_display(&u.to_string()))
}

pub(crate) struct Peek {
    overlay: Retained<PeekOverlay>,
    card: Retained<NSView>,
    header: Retained<NSVisualEffectView>,
    title: Retained<NSTextField>,
    controls: SwiftView,
    web_view: Retained<WKWebView>,
    scope: crate::space::Scope,
    url_observer: Retained<PeekUrlObserver>,
    /// Kept alive here: web views hold their delegates weakly.
    _delegate: Retained<PeekDelegate>,
    focus: Option<super::focus_return::FocusReturn>,
}

impl Drop for Peek {
    fn drop(&mut self) {
        // SAFETY: Removes the observation added in `show_peek`, with the same observer and key.
        unsafe {
            self.web_view
                .removeObserver_forKeyPath(&self.url_observer, &NSString::from_str(URL_KEY));
        }
        crate::swipe::notify(&self.web_view, &crate::swipe::Event::Closed);
    }
}

impl WindowController {
    /// Shows `request` in the link preview; a link's own request keeps the page as its initiator.
    pub(crate) fn show_peek(&self, request: &NSURLRequest) {
        let Some(url) = request.URL() else {
            return;
        };
        let scope = self.current_scope();
        let configuration = self.configuration_for(&scope);
        if let Some(web_view) = self.open_peek(scope, &configuration, &url) {
            crate::page_url::load_request_for_user(&web_view, request);
        }
    }

    /// The link preview's web view for a window WebKit asks for (`createWebView`), which WebKit
    /// then loads as the page's own navigation.
    pub(crate) fn peek_for_new_window(
        &self,
        opener: &WKWebView,
        configuration: &WKWebViewConfiguration,
        url: &NSURL,
    ) -> Option<Retained<WKWebView>> {
        self.open_peek(self.scope_of(opener), configuration, url)
    }

    /// The header's buttons.
    fn make_peek_controls(&self) -> Option<SwiftView> {
        let controller = Weak::from_retained(&self.retain());
        // A new preview makes new buttons, so a press on the old ones is dropped with them.
        crate::swift_ui::make_peek_controls_view(
            &PeekControlsSnapshot {
                height: HEADER_HEIGHT,
            },
            move |action| {
                let (Some(controller), Action::Peek { action }) = (controller.load(), action)
                else {
                    return;
                };
                match action {
                    PeekAction::OpenInTab => controller.open_peek_in_tab(),
                    PeekAction::Close => controller.close_peek(),
                }
            },
        )
    }

    /// Shows the link preview for `url` with a web view made from `configuration`, not loaded yet.
    fn open_peek(
        &self,
        scope: crate::space::Scope,
        configuration: &WKWebViewConfiguration,
        url: &NSURL,
    ) -> Option<Retained<WKWebView>> {
        self.close_peek();
        let container = self.ivars().container.get()?;
        // SAFETY: Only reads the container's superview (the window content).
        let root = unsafe { container.superview() }?;
        let Some(controls) = self.make_peek_controls() else {
            eprintln!("noctis: could not make the link preview");
            return None;
        };
        let mtm = self.mtm();
        // SAFETY: PeekOverlay subclasses NSBox and is usable after init.
        let overlay: Retained<PeekOverlay> = unsafe { msg_send![PeekOverlay::alloc(mtm), init] };
        overlay.setBoxType(NSBoxType::Custom);
        overlay.setTitlePosition(NSTitlePosition::NoTitle);
        overlay.setBorderWidth(0.0);
        overlay.setCornerRadius(radius::PANEL);
        overlay.setContentViewMargins(NSSize::new(0.0, 0.0));
        overlay.setFillColor(&NSColor::blackColor().colorWithAlphaComponent(DIM_ALPHA));

        let card = NSView::new(mtm);
        round_corners(&card, radius::PANEL);
        let header = NSVisualEffectView::new(mtm);
        header.setMaterial(NSVisualEffectMaterial::HeaderView);
        let title = super::HostElidingLabel::label(mtm);
        // A host that does not fit loses its start, never its registrable domain.
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setTextColor(Some(&color::secondary_text()));
        header.addSubview(&title);
        header.addSubview(&controls.view);

        // SAFETY: Calls WKWebView's designated initializer with correctly typed arguments.
        let web_view = unsafe {
            WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                NSRect::ZERO,
                configuration,
            )
        };
        // SAFETY: Enables two-finger swipe navigation; no preconditions.
        unsafe { web_view.setAllowsBackForwardNavigationGestures(true) };
        crate::swipe::observe_rendering_progress(&web_view);
        let delegate = PeekDelegate::new(mtm);
        // SAFETY: `Peek` keeps the delegate for as long as the web view is shown.
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        }
        // Keeps the page below from showing while the preview has nothing to show.
        let ground = NSBox::new(mtm);
        ground.setBoxType(NSBoxType::Custom);
        ground.setTitlePosition(NSTitlePosition::NoTitle);
        ground.setBorderWidth(0.0);
        ground.setFillColor(&color::window());
        ground.setFrame(card.bounds());
        ground.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        card.addSubview(&ground);
        card.addSubview(&web_view);
        card.addSubview(&header);
        if let Some(content) = overlay.contentView() {
            content.addSubview(&card);
        }
        root.addSubview_positioned_relativeTo(&overlay, NSWindowOrderingMode::Above, None);
        crate::page_backdrop::notify(&web_view, crate::page_backdrop::Event::Created);
        title.setStringValue(&NSString::from_str(&crate::ui::display_text(&display_url(
            url,
        ))));
        let url_observer = PeekUrlObserver::new(mtm, &title);
        // SAFETY: The observer is kept in `Peek`, whose Drop removes the observation.
        unsafe {
            web_view.addObserver_forKeyPath_options_context(
                &url_observer,
                &NSString::from_str(URL_KEY),
                NSKeyValueObservingOptions::New,
                std::ptr::null_mut(),
            );
        }
        let focus = self.remember_focus();
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&web_view));
        }
        self.ivars().peek.replace(Some(Peek {
            overlay,
            card,
            header,
            title,
            controls,
            web_view: web_view.clone(),
            scope,
            url_observer,
            _delegate: delegate,
            focus,
        }));
        self.layout_peek(self.page_area());
        Some(web_view)
    }

    /// Esc closes the preview (see `BrowserWindow`'s `sendEvent:`), unless the address bar or the
    /// find field has the focus, which handle it themselves, or text is being composed; returns
    /// whether it closed.
    pub(crate) fn close_peek_on_escape(&self, event: &NSEvent) -> bool {
        let plain_escape = event.r#type() == NSEventType::KeyDown
            && event.keyCode() == ESCAPE_KEY_CODE
            && !event.modifierFlags().intersects(
                NSEventModifierFlags::Command
                    | NSEventModifierFlags::Option
                    | NSEventModifierFlags::Control
                    | NSEventModifierFlags::Shift,
            );
        let responder = self
            .window()
            .and_then(objc2_app_kit::NSWindow::firstResponder);
        let closes = plain_escape
            && self.ivars().peek.borrow().is_some()
            && responder
                .as_ref()
                .is_none_or(|r| !self.handles_own_escape(r) && !is_composing(r));
        if closes {
            self.close_peek();
        }
        closes
    }

    /// Whether `responder` is the field editor of the address bar or the find field.
    fn handles_own_escape(&self, responder: &NSResponder) -> bool {
        responder
            .downcast_ref::<NSTextView>()
            .filter(|t| t.isFieldEditor())
            .and_then(NSTextView::delegate)
            .is_some_and(|delegate| {
                let delegate: &AnyObject = ProtocolObject::as_ref(&*delegate);
                delegate
                    .downcast_ref::<NSControl>()
                    .is_some_and(|c| self.is_address_bar(c) || self.is_find_field(c))
            })
    }

    pub(crate) fn close_peek(&self) {
        let Some(mut peek) = self.ivars().peek.take() else {
            return;
        };
        // SAFETY: stopLoading takes no arguments.
        unsafe { peek.web_view.stopLoading() };
        let focus_was_in = self.focus_is_in(&peek.overlay);
        peek.overlay.removeFromSuperview();
        self.return_focus(peek.focus.take(), focus_was_in);
    }

    /// Moves the previewed page into a new tab after the active one.
    pub(crate) fn open_peek_in_tab(&self) {
        let Some(peek) = self.ivars().peek.take() else {
            return;
        };
        let committed = crate::page_url::committed(&peek.web_view);
        // Before its first page commits, the preview has no history to carry over: the new tab
        // loads the URL it was opening.
        let state = committed
            .as_ref()
            .and_then(|_| peek.web_view.interaction_state());
        let url = committed.or_else(|| crate::page_url::shown(&peek.web_view));
        // SAFETY: stopLoading takes no arguments.
        unsafe { peek.web_view.stopLoading() };
        peek.overlay.removeFromSuperview();
        let configuration = self.configuration_for(&peek.scope);
        let web_view = self.insert_tab_after_active(
            peek.scope.clone(),
            &configuration,
            Activation::Foreground,
        );
        match state.and_then(|s| s.downcast::<objc2_foundation::NSData>().ok()) {
            Some(state) => {
                if let Some(url) = &url {
                    crate::page_url::restoring(&web_view, url);
                }
                // SAFETY: Applies the preview's interactionState (NSData) to a web view that has not loaded anything yet.
                unsafe { web_view.setInteractionState(Some(&state)) };
            }
            None => {
                if let Some(url) = url.and_then(|u| Url::parse(&u).ok()) {
                    crate::webkit::load_for_user(&web_view, &url);
                }
            }
        }
    }

    /// Lays out the preview, if any, within the page area `page`.
    pub(super) fn layout_peek(&self, page: NSRect) {
        let peek = self.ivars().peek.borrow();
        let Some(peek) = peek.as_ref() else {
            return;
        };
        peek.overlay.setFrame(page);
        let inset = CARD_INSET.min(page.size.width / 10.0);
        let card_size = NSSize::new(
            (page.size.width - inset * 2.0).max(0.0),
            (page.size.height - inset * 2.0).max(0.0),
        );
        peek.card
            .setFrame(NSRect::new(NSPoint::new(inset, inset), card_size));
        let web_height = (card_size.height - HEADER_HEIGHT).max(0.0);
        peek.web_view.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(card_size.width, web_height),
        ));
        peek.header.setFrame(NSRect::new(
            NSPoint::new(0.0, web_height),
            NSSize::new(card_size.width, HEADER_HEIGHT),
        ));
        // Where the buttons at the trailing end start.
        let view = &peek.controls.view;
        let buttons_x = card_size.width - view.frame().size.width;
        view.setFrameOrigin(NSPoint::new(buttons_x, 0.0));
        peek.title.setFrame(NSRect::new(
            NSPoint::new(14.0, (HEADER_HEIGHT - 18.0) / 2.0),
            NSSize::new((buttons_x - 26.0).max(0.0), 18.0),
        ));
    }

    /// Adds "Preview Link" to the context menu, only when opened over a link.
    pub(crate) fn add_peek_menu_item(&self, menu: &objc2_app_kit::NSMenu) {
        if !self.has_context_link() {
            return;
        }
        let item = crate::cocoa::menu_item(self.mtm(), &tr!("window-peek-link"), None, "");
        crate::cocoa::TargetAction::set_target_action(&*item, self, sel!(peekContextLink:));
        menu.insertItem_atIndex(&item, 0);
    }
}
