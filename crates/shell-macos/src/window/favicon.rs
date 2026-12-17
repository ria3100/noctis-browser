// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tab favicon fetching.
//!
//! Fetched when loading finishes, and again when page script swaps the icon `<link>` (e.g. a
//! dark-mode icon), which `FAVICON_WATCH_SCRIPT` reports from an isolated content world.
//! Fetches can overlap, so only the result for the most recently requested URL is used.

use crate::cocoa::WebViewExt;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::NSImage;
use objc2_foundation::{
    NSData, NSError, NSObject, NSObjectProtocol, NSOperationQueue, NSSize, NSString, NSURL,
    NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use crate::window::sidebar::FAVICON_SIZE;
use crate::window::{TabId, WindowController, all_controllers};

const MESSAGE_NAME: &str = "noctisFavicon";

/// Watches icon `<link>`s. Reports the initial URL (page script may already have swapped it),
/// then, after a short debounce on changes, reports the URL only when it differs.
const FAVICON_WATCH_SCRIPT: &str = r#"(() => {
  const current = () => {
    const links = [...document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"]')];
    const link = links.find(l => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
    return link ? link.href : new URL('/favicon.ico', location.href).href;
  };
  let last = current();
  window.webkit.messageHandlers.noctisFavicon.postMessage(last);
  let waiting = false;
  const check = () => {
    waiting = false;
    const href = current();
    if (href !== last) {
      last = href;
      window.webkit.messageHandlers.noctisFavicon.postMessage(href);
    }
  };
  new MutationObserver(() => {
    if (!waiting) {
      waiting = true;
      setTimeout(check, 300);
    }
  }).observe(document.head || document.documentElement, {
    childList: true, subtree: true, attributes: true, attributeFilter: ['href', 'rel'],
  });
})();"#;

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
    /// Shared by every web view configuration.
    static HANDLER: Retained<FaviconHandler> = {
        let mtm = MainThreadMarker::new().expect("Web ビューの設定はメインスレッドで作る");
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
            &NSString::from_str(FAVICON_WATCH_SCRIPT),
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

/// Returns the page's favicon URL, defaulting to /favicon.ico.
pub(crate) const FAVICON_SCRIPT: &str = r#"(() => {
  const links = [...document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"]')];
  const link = links.find(l => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
  return link ? link.href : new URL('/favicon.ico', location.href).href;
})()"#;

impl WindowController {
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
        web_view.evaluate_script(FAVICON_SCRIPT, Some(&handler));
    }

    pub(crate) fn download_favicon(&self, id: TabId, href: &NSString) {
        let Some(url) = NSURL::URLWithString(href) else {
            return;
        };
        let wanted = href.to_string();
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            // Skip if this URL was just fetched.
            if tab.favicon.is_some() && tab.favicon_href.as_deref() == Some(wanted.as_str()) {
                return;
            }
            tab.favicon_href = Some(wanted.clone());
        }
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
                    let Some(image) = NSImage::initWithData(NSImage::alloc(), data) else {
                        return;
                    };
                    image.setSize(NSSize::new(FAVICON_SIZE, FAVICON_SIZE));
                    let app = &this;
                    if let Some(tab) =
                        app.ivars().tabs.borrow_mut().iter_mut().find(|t| {
                            t.id == id && t.favicon_href.as_deref() == Some(wanted.as_str())
                        })
                    {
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
