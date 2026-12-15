// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブのファビコンの取得。

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, Message};
use objc2_app_kit::NSImage;
use objc2_foundation::{
    NSData, NSError, NSOperationQueue, NSSize, NSString, NSURL, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration,
};
use objc2_web_kit::WKWebView;

use crate::window::sidebar::FAVICON_SIZE;
use crate::window::{TabId, WindowController};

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
        // SAFETY: メインスレッドで呼ぶ。完了ハンドラは WebKit がメインスレッドで 1 回だけ呼ぶ
        unsafe {
            web_view.evaluateJavaScript_completionHandler(
                &NSString::from_str(FAVICON_SCRIPT),
                Some(&handler),
            );
        }
    }

    pub(crate) fn download_favicon(&self, id: TabId, href: &NSString) {
        let Some(url) = NSURL::URLWithString(href) else {
            return;
        };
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
        let handler = RcBlock::new(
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
                if let Some(tab) = app
                    .ivars()
                    .tabs
                    .borrow_mut()
                    .iter_mut()
                    .find(|t| t.id == id)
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
