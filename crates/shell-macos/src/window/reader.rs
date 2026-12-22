// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Showing and hiding the reader view, and saving the article as Markdown (logic in `crate::reader`).
//!
//! The reader view is overlaid on the page inside the tab host (`tabs::tab_host`). It closes when
//! the page navigates to another URL, but not on fragment-only changes.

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

pub(super) const READER_SYMBOL: &str = "doc.plaintext";

fn page_url(web_view: &WKWebView) -> String {
    web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string())
}

pub(super) fn reader_view_of(web_view: &WKWebView) -> Option<Retained<ReaderWebView>> {
    tab_host(web_view)?
        .subviews()
        .iter()
        .find_map(|view| view.downcast::<ReaderWebView>().ok())
}

/// Whether the tab host holds a view that is not the reader, the page or the inspector slot (the
/// docked Web Inspector).
pub(super) fn has_inspector(web_view: &WKWebView) -> bool {
    tab_host(web_view).is_some_and(|host| {
        host.subviews().iter().any(|view| {
            !crate::ui::is_same_object(&*view, web_view)
                && !view.isKindOfClass(ReaderWebView::class())
                && !super::inspector_slot::is_slot(&view)
        })
    })
}

impl WindowController {
    /// View > Reader Mode: closes the reader if shown, otherwise extracts the article and overlays it.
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
        let source = page_url(&web_view);
        reader::extract(&web_view, move |article| match article {
            Some(article) => this.show_reader(&page, article, &source),
            None => this.show_reader_message(
                &tr!("pages-reader-unavailable"),
                &tr!("pages-reader-no-article"),
            ),
        });
    }

    /// Overlays `article`, extracted from the page at `source`, unless the page has moved on.
    fn show_reader(&self, web_view: &WKWebView, article: Article, source: &str) {
        let Some(host) = tab_host(web_view) else {
            return;
        };
        if reader_view_of(web_view).is_some()
            || reader::without_fragment(&page_url(web_view)) != reader::without_fragment(source)
        {
            return;
        }
        let can_save = self.clip_directory(web_view).is_some();
        let reader = ReaderWebView::make(self.mtm(), host.bounds(), article, source, can_save);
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

    pub(crate) fn close_reader_view(&self, reader: &ReaderWebView) {
        let page = self.page_under_reader(reader);
        reader.removeFromSuperview();
        if let (Some(window), Some(page)) = (self.ivars().window.get(), page) {
            window.makeFirstResponder(Some(&page));
        }
        self.refresh_reader_button();
    }

    /// Closes the reader if the page navigated to a different document.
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

    fn page_under_reader(&self, reader: &ReaderWebView) -> Option<Retained<WKWebView>> {
        // SAFETY: Only reads the parent view.
        let host = unsafe { reader.superview() }?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| tab_host(&t.web_view).is_some_and(|h| crate::ui::is_same_object(&*h, &*host)))
            .map(|t| t.web_view.clone())
    }

    /// Opens a link from the reader: in a new tab when ⌘ is held, otherwise in the same tab.
    pub(crate) fn open_reader_link(&self, reader: &ReaderWebView, url: &url::Url, new_tab: bool) {
        if new_tab {
            self.add_tab(self.current_scope(), Some(url));
            return;
        }
        if let Some(page) = self.page_under_reader(reader)
            && let Some(url) = NSURL::URLWithString(&NSString::from_str(url.as_str()))
        {
            page.load_url(&url);
        }
    }

    /// The working folder for clips; `None` for private windows and tabs without a space.
    fn clip_directory(&self, web_view: &WKWebView) -> Option<std::path::PathBuf> {
        if self.is_private() {
            return None;
        }
        let space = self.space_of(web_view)?;
        crate::space::working_folder(&space)
    }

    pub(crate) fn save_reader_clip(&self, reader: &ReaderWebView) {
        let Some(page) = self.page_under_reader(reader) else {
            return;
        };
        self.save_clip(&page, &reader.article(), &reader.source());
    }

    /// File > Save as Markdown: saves the reader's article if shown, otherwise extracts one first.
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
                &tr!("pages-reader-cannot-save"),
                &tr!("pages-reader-no-article"),
            ),
        });
    }

    /// Saves into the working folder's clips/ and reports the result.
    fn save_clip(&self, web_view: &WKWebView, article: &Article, url: &str) {
        let Some(dir) = self.clip_directory(web_view) else {
            self.show_reader_message(
                &tr!("pages-reader-cannot-save"),
                &tr!("pages-reader-private-window"),
            );
            return;
        };
        match reader::save_clip(&dir, article, url) {
            Ok(path) => self.show_saved_clip(&path),
            Err(error) => {
                self.show_reader_message(&tr!("pages-reader-save-failed"), &error.to_string());
            }
        }
    }

    fn show_saved_clip(&self, path: &std::path::Path) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&tr!("pages-reader-saved")));
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        alert.setInformativeText(&NSString::from_str(&tr!(
            "pages-reader-saved-message",
            path = format!("{}/{name}", reader::CLIPS_DIR)
        )));
        let ok = alert.addButtonWithTitle(&NSString::from_str(&tr!("pages-ok")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("pages-show-in-finder")));
        let escape = crate::ui::close_on_escape(&alert, &ok);
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        self.present_alert_sheet(&alert, move |response| {
            let _ = &escape;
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

    pub(crate) fn reader_active(&self) -> bool {
        self.active_web_view()
            .is_some_and(|web_view| reader_view_of(&web_view).is_some())
    }

    /// Syncs the reader button with the active tab; hidden for non-web pages.
    pub(crate) fn refresh_reader_button(&self) {
        let Some(button) = self.ivars().reader_button.get() else {
            return;
        };
        button.setHidden(self.active_host().is_none() || self.settings_visible());
        let (tint, tip) = if self.reader_active() {
            (
                NSColor::controlAccentColor(),
                tr!("pages-reader-close-tooltip"),
            )
        } else {
            (
                NSColor::secondaryLabelColor(),
                tr!("pages-reader-show-tooltip"),
            )
        };
        button.setContentTintColor(Some(&tint));
        button.setToolTip(Some(&NSString::from_str(&tip)));
    }
}
