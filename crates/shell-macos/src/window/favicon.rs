// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブのファビコンの取得。
//!
//! 読み込みが終わったときに取得するほか、ページのスクリプトがアイコンの `<link>` を後から差し替えたとき
//! （GitHub は外観に合わせてダーク用に差し替える）にも取り直す。差し替えは、ページに入れたスクリプト
//! （`FAVICON_WATCH_SCRIPT`。ページのスクリプトから見えない世界で動かす）が見張って知らせる。
//! 取得は並んで走ることがあるので、いちばん新しく取りに行った URL の結果だけを使う。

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

/// ページのスクリプトから知らせを受け取る名前
const MESSAGE_NAME: &str = "noctisFavicon";

/// アイコンの `<link>` を見張るスクリプト。始めに URL を知らせ、その後は増えた・消えた・href が変わったら、
/// 少し待ってから URL を求め、前と変わったときだけ知らせる（ページのスクリプトがこれより先に差し替えていることがあるので、
/// 始めの URL も知らせる）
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
    /// アイコンの `<link>` を見張るスクリプトからの知らせを受け取る（全ウィンドウで 1 つ）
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
            // SAFETY: メインスレッドで呼ばれ、知らせの中身（スクリプトが送った文字列）と Web ビューを読むだけ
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
    /// 知らせを受け取るオブジェクト（すべての Web ビューの設定で共有する）
    static HANDLER: Retained<FaviconHandler> = {
        let mtm = MainThreadMarker::new().expect("Web ビューの設定はメインスレッドで作る");
        // SAFETY: NSObject の子クラスで、init で使える状態になる
        unsafe { msg_send![FaviconHandler::alloc(mtm), init] }
    };
}

/// Web ビューの設定に、アイコンの `<link>` を見張るスクリプトと、その知らせの受け口を入れる
pub(crate) fn install_favicon_watch(mtm: MainThreadMarker, configuration: &WKWebViewConfiguration) {
    // SAFETY: メインスレッドで、作ったばかりの設定の userContentController にスクリプトと受け口を足すだけ。
    // 受け口は thread_local で保持し、アプリが終わるまで生きる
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

/// ページのファビコンの URL を返す JavaScript（指定がなければ /favicon.ico）
pub(crate) const FAVICON_SCRIPT: &str = r#"(() => {
  const links = [...document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"]')];
  const link = links.find(l => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
  return link ? link.href : new URL('/favicon.ico', location.href).href;
})()"#;

impl WindowController {
    /// 読み込みが終わったページのファビコンを取得して、サイドバーに出す。
    pub(crate) fn fetch_favicon(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            return;
        };
        let this = self.retain();
        let handler = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit はメインスレッドで、文字列（または nil）を渡して呼ぶ。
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
            // 同じ URL を取ったばかりなら取り直さない
            if tab.favicon.is_some() && tab.favicon_href.as_deref() == Some(wanted.as_str()) {
                return;
            }
            tab.favicon_href = Some(wanted.clone());
        }
        // SAFETY: delegate なしのセッション。完了ハンドラはメインキューで呼ばれるので、中でメインスレッド専用のものを触れる
        let session = self.ivars().favicon_session.get_or_init(|| unsafe {
            // Cookie などを残さないセッション。完了処理はメインキューで呼ばれる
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
                    // SAFETY: メインキューで呼ばれ、data は nil か NSData。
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
        // SAFETY: 完了ハンドラは NSURLSession がメインキュー（セッションの delegateQueue）で呼ぶ
        let task = unsafe { session.dataTaskWithURL_completionHandler(&url, &handler) };
        task.resume();
    }
}
