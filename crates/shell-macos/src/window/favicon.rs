// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tab favicon fetching.
//!
//! Fetched when loading finishes, and again when page script swaps the icon `<link>` (e.g. a
//! dark-mode icon), which `scripts::FAVICON_WATCH` reports from an isolated content world.
//! Fetches can overlap, so only the result for the most recently requested URL is used.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::cocoa::WebViewExt;
use crate::space::DataScope;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSObject, NSObjectProtocol, NSOperationQueue, NSString, NSURL, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration,
};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use crate::window::{TabId, WindowController, all_controllers};

const MESSAGE_NAME: &str = "noctisFavicon";
/// Larger downloads are not used as icons (or saved).
const MAX_FAVICON_BYTES: usize = 1024 * 1024;

define_class!(
    /// Receives messages from the watch script; one instance shared by all windows.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFaviconHandler"]
    struct FaviconHandler;

    unsafe impl NSObjectProtocol for FaviconHandler {}

    unsafe impl WKScriptMessageHandler for FaviconHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive_script_message(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            // SAFETY: Called on the main thread; only reads the message body (a string from the script) and the web view.
            let (body, web_view) = unsafe { (message.body(), message.webView()) };
            if let (Some(href), Some(web_view)) = (body.downcast_ref::<NSString>(), web_view) {
                for controller in all_controllers() {
                    if let Some(id) = controller.tab_of(&web_view) {
                        controller.download_favicon(id, href);
                    }
                }
            }
        }
    }
);

thread_local! {
    /// By tab, the host of the page it last committed.
    static COMMITTED_HOSTS: RefCell<HashMap<TabId, Option<String>>> = RefCell::new(HashMap::new());
    /// Shared by every web view configuration.
    static HANDLER: Retained<FaviconHandler> = {
        let mtm = MainThreadMarker::new().expect("web view configurations are created on the main thread");
        // SAFETY: An NSObject subclass that is ready to use after init.
        unsafe { msg_send![FaviconHandler::alloc(mtm), init] }
    };
}

pub(crate) fn install_favicon_watch(mtm: MainThreadMarker, configuration: &WKWebViewConfiguration) {
    // SAFETY: On the main thread, adds a script and handler to a freshly created configuration.
    // The handler is kept in a thread_local and lives until the app exits.
    unsafe {
        let world = WKContentWorld::defaultClientWorld(mtm);
        let controller = configuration.userContentController();
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &NSString::from_str(crate::scripts::FAVICON_WATCH),
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
            &world,
        );
        controller.addUserScript(&script);
        HANDLER.with(|handler| {
            controller.addScriptMessageHandler_contentWorld_name(
                ProtocolObject::from_ref(&**handler),
                &world,
                &NSString::from_str(MESSAGE_NAME),
            );
        });
    }
}

fn host_of(web_view: &WKWebView) -> Option<String> {
    let url = url::Url::parse(&web_view.url()?.absoluteString()?.to_string()).ok()?;
    url.host_str().map(str::to_owned)
}

/// Drops what is kept for a closed tab.
pub(super) fn forget_tab(id: TabId) {
    COMMITTED_HOSTS.with(|hosts| hosts.borrow_mut().remove(&id));
}

impl WindowController {
    /// A page committed in `web_view`: on another host, the tab shows the saved icon for it, or
    /// none, until its own icon is fetched.
    pub(crate) fn favicon_page_committed(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        let host = host_of(web_view);
        let previous = COMMITTED_HOSTS.with(|hosts| hosts.borrow_mut().insert(id, host.clone()));
        if previous.as_ref() == Some(&host) {
            return;
        }
        let url = web_view
            .url()
            .and_then(|u| u.absoluteString())
            .map(|u| u.to_string());
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            tab.favicon = crate::space::data_scope(&tab.scope)
                .as_ref()
                .and_then(DataScope::profile)
                .zip(url.as_deref())
                .and_then(|(profile, url)| crate::favicon_cache::icon(profile, url));
            tab.favicon_href = None;
        }
        self.refresh_tab_list();
    }

    /// Fetches the favicon of a page that finished loading and shows it in the sidebar.
    pub(crate) fn fetch_favicon(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        let this = self.retain();
        let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit calls this on the main thread with a string or nil.
            let Some(result) = (unsafe { result.as_ref() }) else {
                return;
            };
            let Some(href) = result.downcast_ref::<NSString>() else {
                return;
            };
            this.download_favicon(id, href);
        });
        web_view.evaluate_in_client_world(crate::scripts::FAVICON, Some(&handler));
    }

    pub(crate) fn download_favicon(&self, id: TabId, href: &NSString) {
        let Some(url) = NSURL::URLWithString(href) else {
            return;
        };
        // The page names the URL; never let it point the app at local files or other schemes.
        let scheme = url.scheme().map(|s| s.to_string().to_ascii_lowercase());
        if !matches!(scheme.as_deref(), Some("http" | "https" | "data")) {
            return;
        }
        let wanted = href.to_string();
        let page = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            // Skip if this URL was just fetched.
            if tab.favicon.is_some() && tab.favicon_href.as_deref() == Some(wanted.as_str()) {
                return;
            }
            tab.favicon_href = Some(wanted.clone());
            // Saved for the page's site; private-window tabs save nothing.
            crate::space::data_scope(&tab.scope)
                .as_ref()
                .and_then(DataScope::profile)
                .cloned()
                .zip(
                    tab.web_view
                        .url()
                        .and_then(|u| u.absoluteString())
                        .map(|u| u.to_string()),
                )
        };
        // SAFETY: An ephemeral session without a delegate; completion handlers run on the main queue, so main-thread-only objects may be touched.
        let session = self.ivars().favicon_session.get_or_init(|| unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
                None,
                Some(&NSOperationQueue::mainQueue()),
            )
        });
        let this = self.retain();
        let handler =
            RcBlock::new(
                move |data: *mut NSData, _response: *mut NSURLResponse, _error: *mut NSError| {
                    // SAFETY: Called on the main queue; `data` is nil or an NSData.
                    let Some(data) = (unsafe { data.as_ref() }) else {
                        return;
                    };
                    if data.length() > MAX_FAVICON_BYTES {
                        return;
                    }
                    let Some(image) = crate::favicon_cache::image_from(data) else {
                        return;
                    };
                    let app = &this;
                    if let Some(tab) =
                        app.ivars().tabs.borrow_mut().iter_mut().find(|t| {
                            t.id == id && t.favicon_href.as_deref() == Some(wanted.as_str())
                        })
                    {
                        if let Some((profile, url)) = &page {
                            crate::favicon_cache::save(profile, url, data, &image);
                        }
                        tab.favicon = Some(image);
                    }
                    app.refresh_tab_list();
                },
            );
        // SAFETY: NSURLSession calls the completion handler on the main queue (the session's delegate queue).
        let task = unsafe { session.dataTaskWithURL_completionHandler(&url, &handler) };
        task.resume();
    }
}
