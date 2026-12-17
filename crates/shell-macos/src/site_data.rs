// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定の「閲覧データ」。キャッシュや Cookie などのサイトのデータを消す。
//! 消すのは全スペースの通常のウィンドウのデータ（プライベートウィンドウはもともと保存しない）と、
//! Personal スペースの拡張のページ専用のデータストア。

use std::cell::Cell;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSWindow};
use objc2_foundation::{NSDate, NSSet, NSString};
use objc2_web_kit::{
    WKWebsiteDataStore, WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeFetchCache,
    WKWebsiteDataTypeMemoryCache, WKWebsiteDataTypeOfflineWebApplicationCache,
};

use crate::window::WindowController;

/// 消すデータ
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// 読み込んだページや画像の写し（ログインの状態などは残る）
    Cache,
    /// Cookie・ローカルストレージ・キャッシュなど、サイトが保存したすべて（ログインも解除される）
    All,
}

impl Kind {
    fn texts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Kind::Cache => (
                "キャッシュを消去しますか？",
                "読み込んだページや画像の一時的な写しを消します。ログインの状態は残ります。",
                "キャッシュを消去しました。",
            ),
            Kind::All => (
                "Cookie とサイトのデータを消去しますか？",
                "Cookie・ローカルストレージ・キャッシュなど、Web サイトが保存したデータをすべて消します。\
                 ほとんどのサイトでログインが解除されます。",
                "Cookie とサイトのデータを消去しました。",
            ),
        }
    }

    fn data_types(self, mtm: objc2::MainThreadMarker) -> Retained<NSSet<NSString>> {
        match self {
            // SAFETY: WebKit が定義する定数を読むだけ
            Kind::Cache => unsafe {
                NSSet::from_slice(&[
                    WKWebsiteDataTypeDiskCache,
                    WKWebsiteDataTypeMemoryCache,
                    WKWebsiteDataTypeFetchCache,
                    WKWebsiteDataTypeOfflineWebApplicationCache,
                ])
            },
            // SAFETY: WebKit が定義するデータの種類の一覧を受け取るだけ
            Kind::All => unsafe { WKWebsiteDataStore::allWebsiteDataTypes(mtm) },
        }
    }
}

impl WindowController {
    /// 確かめてから、通常のウィンドウのサイトのデータを消す（`window` にシートを出す）
    pub(crate) fn confirm_clear_site_data(&self, window_for_sheet: &NSWindow, kind: Kind) {
        let (title, message, done_message) = kind.texts();
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        alert.addButtonWithTitle(&NSString::from_str("消去"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let this = self.retain();
        let window = window_for_sheet.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let mtm = this.mtm();
            // 全スペースと拡張のページのデータストアから消し、全部終わったら知らせる
            let mut stores: Vec<_> = crate::space::all()
                .iter()
                .map(|space| crate::webkit::space_data_store(mtm, &space.id))
                .collect();
            stores.extend(crate::extensions::personal_pages_store(mtm));
            let remaining = Rc::new(Cell::new(stores.len()));
            let window = window.clone();
            let done = RcBlock::new(move || {
                remaining.set(remaining.get().saturating_sub(1));
                if remaining.get() > 0 {
                    return;
                }
                let alert = NSAlert::new(mtm);
                alert.setMessageText(&NSString::from_str(done_message));
                alert.beginSheetModalForWindow_completionHandler(&window, None);
            });
            for store in stores {
                // SAFETY: 完了ハンドラはメインスレッドで呼ばれ、持つのはメインスレッドのウィンドウだけ
                unsafe {
                    store.removeDataOfTypes_modifiedSince_completionHandler(
                        &kind.data_types(mtm),
                        &NSDate::distantPast(),
                        &done,
                    );
                }
            }
        });
        alert.beginSheetModalForWindow_completionHandler(window_for_sheet, Some(&handler));
    }
}
