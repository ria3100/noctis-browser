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
    // SAFETY: NSPrintInfo は NSCopying に準拠し、copy は所有権付きの NSPrintInfo を返す
    let info: Retained<NSPrintInfo> = unsafe { msg_send![&*info, copy] };
    // SAFETY: AppKit が定義する定数を読むだけ
    info.setJobDisposition(unsafe { NSPrintSaveJob });
    // SAFETY: 印刷の設定の辞書に、保存先の NSURL を NSPrintJobSavingURL のキーで入れる（AppKit の定めた型）
    unsafe {
        info.dictionary()
            .setObject_forKey(url, ProtocolObject::from_ref(NSPrintJobSavingURL));
    }
    // 横は用紙の幅に合わせて縮め、縦は複数ページに分ける
    info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
    info.setHorizontallyCentered(false);
    info.setVerticallyCentered(false);
    // SAFETY: info は複製した有効な NSPrintInfo
    let operation = unsafe { web_view.printOperationWithPrintInfo(&info) };
    operation.setShowsPrintPanel(false);
    operation.setShowsProgressPanel(true);
    // WKWebView の印刷用のビューは大きさが 0 のままだと何も描かれない
    if let Some(view) = operation.view() {
        view.setFrame(web_view.bounds());
    }
    // SAFETY: window は有効なウィンドウ。delegate と didRunSelector はなしなので contextInfo も使われない
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
}
