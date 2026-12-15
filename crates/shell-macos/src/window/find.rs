// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページ内検索。

use std::ptr::NonNull;

use block2::RcBlock;
use noctis_core::find::{Direction, next_match_index};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::{WKFindConfiguration, WKFindResult};

use crate::find_bar;
use crate::window::WindowController;

/// 検索の始め方
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FindMode {
    /// 今の一致の次（前）を探す
    Next,
    /// 検索する文字が変わった。ページの先頭から探し、一致の数を数え直す
    NewQuery,
}

impl WindowController {
    /// 表示中のタブで、検索バーの文字の `direction` 側の一致を選ぶ
    pub(crate) fn find(&self, direction: Direction, mode: FindMode) {
        let ivars = self.ivars();
        let (Some(find_bar), Some(web_view)) = (ivars.find_bar.get(), self.active_web_view())
        else {
            return;
        };
        if find_bar.view.isHidden() {
            return;
        }
        let query = find_bar.field.stringValue();
        if query.length() == 0 {
            ivars.find_index.set(0);
            ivars.find_count.set(0);
            find_bar.count.setStringValue(&NSString::from_str(""));
            return;
        }
        // 文字を打つたびに検索が走り、終わる順序も決まっていない。古い文字の検索が後から
        // 選択を動かすと、表示する番号と選ばれている一致がずれるので、文字が変わったら古い検索の続きは捨てる
        if mode == FindMode::NewQuery {
            ivars.find_generation.set(ivars.find_generation.get() + 1);
        }
        let generation = ivars.find_generation.get();
        let this = self.retain();
        let search = RcBlock::new(move |_result: *mut AnyObject, _error: *mut NSError| {
            let app = this.clone();
            if !app.is_current_find(generation) {
                return;
            }
            let Some(web_view) = app.active_web_view() else {
                return;
            };
            // SAFETY: メインスレッドで新しい設定を作るだけ
            let configuration = unsafe { WKFindConfiguration::new(app.mtm()) };
            // SAFETY: 作ったばかりの、ほかから参照されていない設定を変えるだけ
            unsafe {
                configuration.setBackwards(direction == Direction::Backward);
                configuration.setWraps(true);
                configuration.setCaseSensitive(false);
            }
            let app_for_done = app.clone();
            let done = RcBlock::new(move |result: NonNull<WKFindResult>| {
                // SAFETY: WebKit がメインスレッドで有効な結果を渡す。
                let found = unsafe { result.as_ref().matchFound() };
                if app_for_done.is_current_find(generation) {
                    app_for_done.after_find(found, direction, mode);
                }
            });
            let query = app
                .ivars()
                .find_bar
                .get()
                .map_or_default(|f| f.field.stringValue());
            // SAFETY: メインスレッドで呼ぶ。完了ハンドラは WebKit がメインスレッドで、有効な WKFindResult を渡して呼ぶ
            unsafe {
                web_view.findString_withConfiguration_completionHandler(
                    &query,
                    Some(&configuration),
                    &done,
                );
            };
        });
        if mode == FindMode::NewQuery {
            // 選択を外してから探すと、ページの先頭から（1 件目から）見つかる
            // SAFETY: メインスレッドで呼ぶ。完了ハンドラは WebKit がメインスレッドで、結果（または nil）を渡して呼ぶ
            unsafe {
                web_view.evaluateJavaScript_completionHandler(
                    &NSString::from_str("window.getSelection().removeAllRanges()"),
                    Some(&search),
                );
            };
        } else {
            search.call((std::ptr::null_mut(), std::ptr::null_mut()));
        }
    }

    /// `generation` の検索が、今の文字の検索か
    fn is_current_find(&self, generation: u64) -> bool {
        self.ivars().find_generation.get() == generation
    }

    fn after_find(&self, found: bool, direction: Direction, mode: FindMode) {
        let ivars = self.ivars();
        let Some(find_bar) = ivars.find_bar.get() else {
            return;
        };
        if !found {
            ivars.find_index.set(0);
            ivars.find_count.set(0);
            find_bar
                .count
                .setStringValue(&NSString::from_str("見つかりません"));
            return;
        }
        if mode == FindMode::NewQuery {
            ivars.find_index.set(1);
            let Some(web_view) = self.active_web_view() else {
                return;
            };
            let script = find_bar::count_script(&find_bar.field.stringValue().to_string());
            let this = self.retain();
            let generation = ivars.find_generation.get();
            let counted = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
                if !this.is_current_find(generation) {
                    return;
                }
                // SAFETY: WebKit がメインスレッドで、数値（または nil）を渡して呼ぶ。
                let count = unsafe { result.as_ref() }
                    .and_then(|r| r.downcast_ref::<NSNumber>())
                    .map_or(0, |n| usize::try_from(n.integerValue()).unwrap_or(0));
                {
                    let app = &this;
                    // 数え方の違い（非表示の文字など）で 0 になっても、見つかった 1 件は数える
                    app.ivars().find_count.set(count.max(1));
                    app.refresh_find_count();
                }
            });
            // SAFETY: メインスレッドで呼ぶ。完了ハンドラは WebKit がメインスレッドで、結果（数値または nil）を渡して呼ぶ
            unsafe {
                web_view.evaluateJavaScript_completionHandler(
                    &NSString::from_str(&script),
                    Some(&counted),
                );
            };
            return;
        }
        ivars.find_index.set(next_match_index(
            ivars.find_index.get(),
            ivars.find_count.get(),
            direction,
        ));
        self.refresh_find_count();
    }

    pub(crate) fn refresh_find_count(&self) {
        let ivars = self.ivars();
        if let Some(find_bar) = ivars.find_bar.get() {
            let text = format!("{} / {}", ivars.find_index.get(), ivars.find_count.get());
            find_bar.count.setStringValue(&NSString::from_str(&text));
        }
    }

    /// 検索バーを閉じる（入力中ならページに戻る）
    pub(crate) fn close_find_bar(&self) {
        let ivars = self.ivars();
        let Some(find_bar) = ivars.find_bar.get() else {
            return;
        };
        if find_bar.view.isHidden() {
            return;
        }
        find_bar.view.setHidden(true);
        if let (Some(window), Some(web_view)) = (ivars.window.get(), self.active_web_view()) {
            window.makeFirstResponder(Some(&web_view));
        }
    }
}
