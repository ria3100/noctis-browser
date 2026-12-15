// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページを PDF に書き出す。

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPrintInfo, NSPrintJobSavingURL, NSPrintSaveJob, NSPrintingPaginationMode, NSWindow,
};
use objc2_foundation::NSURL;
use objc2_web_kit::WKWebView;

/// ページを PDF に書き出す。印刷の仕組み（印刷用の CSS が効く）で用紙の大きさに区切る
pub(crate) fn write_pdf(web_view: &WKWebView, window: &NSWindow, url: &NSURL) {
    let info = NSPrintInfo::sharedPrintInfo();
    // 共有の設定を変えないように複製する
    let info: Retained<NSPrintInfo> = unsafe { msg_send![&*info, copy] };
    info.setJobDisposition(unsafe { NSPrintSaveJob });
    unsafe {
        info.dictionary()
            .setObject_forKey(url, ProtocolObject::from_ref(NSPrintJobSavingURL));
    }
    // 横は用紙の幅に合わせて縮め、縦は複数ページに分ける
    info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
    info.setHorizontallyCentered(false);
    info.setVerticallyCentered(false);
    let operation = unsafe { web_view.printOperationWithPrintInfo(&info) };
    operation.setShowsPrintPanel(false);
    operation.setShowsProgressPanel(true);
    // WKWebView の印刷用のビューは大きさが 0 のままだと何も描かれない
    if let Some(view) = operation.view() {
        view.setFrame(web_view.bounds());
    }
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
}

/// PDF のファイル名に使えるようにしたページのタイトル
pub(crate) fn pdf_file_stem(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if c == '/' || c == ':' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim().trim_start_matches('.');
    // 長すぎる名前は保存できないので切り詰める
    let stem: String = stem.chars().take(120).collect();
    if stem.is_empty() {
        "ページ".to_owned()
    } else {
        stem
    }
}
