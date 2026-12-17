// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! リーダーモードの表示の出し入れと、本文の Markdown での保存（中身は `crate::reader`）。
//!
//! 重ねる表示は、タブの入れ物（`tabs::tab_host`）の中のページの上に置く。
//! ページが別の URL に移ったら閉じる（フラグメントだけの変化では閉じない）。

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{ClassType, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAlert, NSAutoresizingMaskOptions, NSColor, NSWorkspace};
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::WKWebView;

use super::WindowController;
use super::tabs::tab_host;
use crate::cocoa::WebViewExt;
use crate::reader::{self, Article, ReaderWebView};

/// アドレスバーのリーダーモードのボタンの SF Symbols
pub(super) const READER_SYMBOL: &str = "doc.plaintext";

/// ページの URL（なければ空）
fn page_url(web_view: &WKWebView) -> String {
    web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string())
}

/// タブの入れ物に重ねているリーダーモードの表示
pub(super) fn reader_view_of(web_view: &WKWebView) -> Option<Retained<ReaderWebView>> {
    tab_host(web_view)?
        .subviews()
        .iter()
        .find_map(|view| view.downcast::<ReaderWebView>().ok())
}

/// タブの入れ物の中の、リーダーモードの表示でもページでもないビュー（Web インスペクタ）があるか
pub(super) fn has_inspector(web_view: &WKWebView) -> bool {
    tab_host(web_view).is_some_and(|host| {
        host.subviews().iter().any(|view| {
            !crate::ui::is_same_object(&*view, web_view)
                && !view.isKindOfClass(ReaderWebView::class())
        })
    })
}

impl WindowController {
    /// 「表示」>「リーダーモード」。表示中のタブで出していれば閉じ、なければ本文を取り出して重ねる
    pub(crate) fn toggle_reader(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        if let Some(reader) = reader_view_of(&web_view) {
            self.close_reader_view(&reader);
            return;
        }
        let this = self.retain();
        let page = web_view.clone();
        reader::extract(&web_view, move |article| match article {
            Some(article) => this.show_reader(&page, article),
            None => this.show_reader_message(
                "リーダーモードで表示できません",
                "このページでは本文を見つけられませんでした。",
            ),
        });
    }

    /// `web_view` の上にリーダーモードの表示を重ねる
    fn show_reader(&self, web_view: &WKWebView, article: Article) {
        let Some(host) = tab_host(web_view) else {
            return;
        };
        if reader_view_of(web_view).is_some() {
            return;
        }
        let source = page_url(web_view);
        let can_save = self.clip_directory(web_view).is_some();
        let reader = ReaderWebView::make(self.mtm(), host.bounds(), article, &source, can_save);
        reader.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        host.addSubview(&reader);
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&reader));
        }
        self.refresh_reader_button();
    }

    /// リーダーモードの表示を閉じて、ページに戻す
    pub(crate) fn close_reader_view(&self, reader: &ReaderWebView) {
        let page = self.page_under_reader(reader);
        reader.removeFromSuperview();
        if let (Some(window), Some(page)) = (self.ivars().window.get(), page) {
            window.makeFirstResponder(Some(&page));
        }
        self.refresh_reader_button();
    }

    /// ページの URL が変わった。別のページに移ったなら、重ねているリーダーモードの表示を閉じる
    pub(crate) fn page_url_changed_for_reader(&self, web_view: &WKWebView) {
        let Some(reader) = reader_view_of(web_view) else {
            return;
        };
        let current = reader::without_fragment(&page_url(web_view));
        if current != reader.source() {
            reader.removeFromSuperview();
            self.refresh_reader_button();
        }
    }

    /// リーダーモードの表示の下のページ
    fn page_under_reader(&self, reader: &ReaderWebView) -> Option<Retained<WKWebView>> {
        // SAFETY: 親のビューを読むだけ
        let host = unsafe { reader.superview() }?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| tab_host(&t.web_view).is_some_and(|h| crate::ui::is_same_object(&*h, &*host)))
            .map(|t| t.web_view.clone())
    }

    /// リーダーモードの表示の中のリンク。⌘ を押していれば新しいタブ、そうでなければそのタブで開く
    pub(crate) fn open_reader_link(&self, reader: &ReaderWebView, url: &url::Url, new_tab: bool) {
        if new_tab {
            self.add_tab(self.current_space(), Some(url));
            return;
        }
        if let Some(page) = self.page_under_reader(reader)
            && let Some(url) = NSURL::URLWithString(&NSString::from_str(url.as_str()))
        {
            page.load_url(&url);
        }
    }

    /// 本文を保存する作業フォルダ（プライベートウィンドウとスペースのないタブでは None）
    fn clip_directory(&self, web_view: &WKWebView) -> Option<std::path::PathBuf> {
        if self.is_private() {
            return None;
        }
        let space = self.space_of(web_view)?;
        let name = crate::space::get(&space).map_or_else(String::new, |s| s.name);
        super::space_terminal::space_directory(&space, &name)
    }

    /// リーダーモードの表示の「Markdown で作業フォルダに保存」
    pub(crate) fn save_reader_clip(&self, reader: &ReaderWebView) {
        let Some(page) = self.page_under_reader(reader) else {
            return;
        };
        self.save_clip(&page, &reader.article(), &reader.source());
    }

    /// 「ファイル」>「Markdown で作業フォルダに保存」。リーダーモードで出していればその本文を、
    /// なければ本文を取り出して保存する
    pub(crate) fn save_markdown_clip(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        if let Some(reader) = reader_view_of(&web_view) {
            self.save_reader_clip(&reader);
            return;
        }
        let url = reader::without_fragment(&page_url(&web_view));
        let this = self.retain();
        let page = web_view.clone();
        reader::extract(&web_view, move |article| match article {
            Some(article) => this.save_clip(&page, &article, &url),
            None => this.show_reader_message(
                "保存できません",
                "このページでは本文を見つけられませんでした。",
            ),
        });
    }

    /// 本文を作業フォルダの clips/ に保存し、結果を知らせる
    fn save_clip(&self, web_view: &WKWebView, article: &Article, url: &str) {
        let Some(dir) = self.clip_directory(web_view) else {
            self.show_reader_message(
                "保存できません",
                "プライベートウィンドウでは、作業フォルダに保存できません。",
            );
            return;
        };
        match reader::save_clip(&dir, article, url) {
            Ok(path) => self.show_saved_clip(&path),
            Err(error) => {
                self.show_reader_message("保存できませんでした", &error.to_string());
            }
        }
    }

    /// 保存したことを知らせる（「Finder で表示」も出す）
    fn show_saved_clip(&self, path: &std::path::Path) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str("作業フォルダに保存しました"));
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        alert.setInformativeText(&NSString::from_str(&format!(
            "{}/{name}\nエージェントからも読めます。",
            reader::CLIPS_DIR
        )));
        alert.addButtonWithTitle(&NSString::from_str("OK"));
        alert.addButtonWithTitle(&NSString::from_str("Finder で表示"));
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        self.present_alert_sheet(&alert, move |response| {
            if response == objc2_app_kit::NSAlertSecondButtonReturn {
                NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(
                    &objc2_foundation::NSArray::from_slice(&[&*url]),
                );
            }
        });
    }

    fn show_reader_message(&self, title: &str, message: &str) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        self.present_alert_sheet(&alert, |_| {});
    }

    /// 表示中のタブでリーダーモードを出しているか
    pub(crate) fn reader_active(&self) -> bool {
        self.active_web_view()
            .is_some_and(|web_view| reader_view_of(&web_view).is_some())
    }

    /// アドレスバーのリーダーモードのボタンを、表示中のタブに合わせる（Web のページでなければ隠す）
    pub(crate) fn refresh_reader_button(&self) {
        let Some(button) = self.ivars().reader_button.get() else {
            return;
        };
        button.setHidden(self.active_host().is_none() || self.settings_visible());
        let (tint, tip) = if self.reader_active() {
            (NSColor::controlAccentColor(), "リーダーモードを閉じる")
        } else {
            (NSColor::secondaryLabelColor(), "リーダーモードで表示")
        };
        button.setContentTintColor(Some(&tint));
        button.setToolTip(Some(&NSString::from_str(tip)));
    }
}
