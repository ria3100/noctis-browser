// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Exports a page to PDF.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSPrintInfo, NSPrintJobSavingURL, NSPrintSaveJob, NSPrintingPaginationMode, NSWindow,
};
use objc2_foundation::NSURL;
use objc2_web_kit::WKWebView;

/// Uses the print path (so print CSS applies) and paginates to the paper size.
pub(crate) fn write_pdf(web_view: &WKWebView, window: &NSWindow, url: &NSURL) {
    let info = NSPrintInfo::sharedPrintInfo();
    // Copy so the shared print info is not modified.
    // SAFETY: NSPrintInfo conforms to NSCopying and `copy` returns an owned NSPrintInfo.
    let info: Retained<NSPrintInfo> = unsafe { msg_send![&*info, copy] };
    // SAFETY: Reads an AppKit-defined constant.
    info.setJobDisposition(unsafe { NSPrintSaveJob });
    // SAFETY: NSPrintJobSavingURL expects an NSURL value, as AppKit specifies.
    unsafe {
        info.dictionary()
            .setObject_forKey(url, ProtocolObject::from_ref(NSPrintJobSavingURL));
    }
    // Shrink to the paper width; split vertically into pages.
    info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
    info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
    info.setHorizontallyCentered(false);
    info.setVerticallyCentered(false);
    // SAFETY: `info` is a valid NSPrintInfo.
    let operation = unsafe { web_view.printOperationWithPrintInfo(&info) };
    operation.setShowsPrintPanel(false);
    operation.setShowsProgressPanel(true);
    // WKWebView's print view draws nothing while its frame is zero-sized.
    if let Some(view) = operation.view() {
        view.setFrame(web_view.bounds());
    }
    // SAFETY: `window` is valid; with no delegate or selector, contextInfo is unused.
    unsafe {
        operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            window,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
}
