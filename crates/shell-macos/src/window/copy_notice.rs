// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Edit > Copy Page URL / Copy as Markdown Link, and the short notice shown after copying.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{NSFont, NSPasteboard, NSPasteboardTypeString, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSTimer};

use super::WindowController;
use crate::cocoa::WebViewExt;
use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{NoticeSnapshot, NoticeTone};
use crate::ui::tokens::spacing;

const HEIGHT: f64 = 32.0;
/// Inset from the page's top edge.
const MARGIN: f64 = spacing::MEDIUM;
const DONE_SYMBOL: &str = "checkmark.circle.fill";
const HINT_SYMBOL: &str = "info.circle.fill";
const FAILED_SYMBOL: &str = "exclamationmark.triangle.fill";
const SHOW_SECONDS: f64 = 1.5;
/// The icon's frame in the Swift notice (`Overlays.swift`).
const ICON_WIDTH: f64 = 16.0;

/// What a notice reports, which sets its icon.
#[derive(Clone, Copy)]
pub(crate) enum Notice {
    Done,
    Hint,
    Failed,
}

pub(crate) struct CopyNotice {
    view: Retained<NSView>,
    swift: SwiftView,
    /// Measures the text, for the width; never shown.
    measure: Retained<NSTextField>,
}

impl CopyNotice {
    fn show(&self, kind: Notice, text: &str) {
        self.measure.setStringValue(&NSString::from_str(text));
        self.swift.update(&snapshot(kind, text));
        self.view.setHidden(false);
    }

    fn width(&self) -> f64 {
        (self.measure.intrinsicContentSize().width
            + ICON_WIDTH
            + spacing::STANDARD
            + 2.0 * spacing::MEDIUM)
            .ceil()
    }
}

fn snapshot(kind: Notice, text: &str) -> NoticeSnapshot {
    let (symbol, tone) = match kind {
        Notice::Done => (DONE_SYMBOL, NoticeTone::Done),
        Notice::Hint => (HINT_SYMBOL, NoticeTone::Hint),
        Notice::Failed => (FAILED_SYMBOL, NoticeTone::Failed),
    };
    NoticeSnapshot {
        symbol: symbol.to_owned(),
        tone,
        text: text.to_owned(),
    }
}

fn make(mtm: MainThreadMarker, kind: Notice, text: &str) -> Option<CopyNotice> {
    let swift = crate::swift_ui::make_notice_view(&snapshot(kind, text))?;
    let measure = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    measure.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    Some(CopyNotice {
        view: swift.view.clone(),
        swift,
        measure,
    })
}

/// `[title](url)`, with the characters Markdown treats specially in link text escaped.
pub(crate) fn markdown_link(title: &str, url: &str) -> String {
    let title = title.trim();
    let text = if title.is_empty() { url } else { title };
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '[' | ']') {
            escaped.push('\\');
        }
        escaped.push(if c == '\n' { ' ' } else { c });
    }
    let url = url.replace('(', "%28").replace(')', "%29");
    format!("[{escaped}]({url})")
}

fn copy_string(text: &str) {
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    // SAFETY: Reads an AppKit-defined constant.
    pasteboard.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
}

impl WindowController {
    /// The active page's URL and title, if it has a URL.
    fn active_page_link(&self) -> Option<(String, String)> {
        let web_view = self.active_web_view()?;
        let url = web_view.url()?.absoluteString()?.to_string();
        let title = web_view.page_title().map_or_default(|t| t.to_string());
        Some((url, title))
    }

    pub(crate) fn has_page_url(&self) -> bool {
        self.active_page_link().is_some()
    }

    pub(crate) fn copy_page_url(&self) {
        if let Some((url, _)) = self.active_page_link() {
            copy_string(&url);
            self.show_copy_notice(&tr!("window-copied-page-url"));
        }
    }

    pub(crate) fn copy_markdown_link(&self) {
        if let Some((url, title)) = self.active_page_link() {
            copy_string(&markdown_link(&title, &url));
            self.show_copy_notice(&tr!("window-copied-markdown-link"));
        }
    }

    pub(super) fn show_copy_notice(&self, text: &str) {
        self.show_notice(Notice::Done, text);
    }

    pub(super) fn show_notice(&self, kind: Notice, text: &str) {
        if self.ivars().copy_notice.get().is_none() {
            let Some(notice) = make(self.mtm(), kind, text) else {
                eprintln!("noctis: could not make the notice");
                return;
            };
            if let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) {
                root.addSubview(&notice.view);
            }
            let _ = self.ivars().copy_notice.set(notice);
        }
        let Some(notice) = self.ivars().copy_notice.get() else {
            return;
        };
        notice.show(kind, text);
        self.layout_copy_notice(self.page_area());
        let generation = self.ivars().copy_notice_generation.get() + 1;
        self.ivars().copy_notice_generation.set(generation);
        let this = self.retain();
        let block = RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| {
            if this.ivars().copy_notice_generation.get() == generation
                && let Some(notice) = this.ivars().copy_notice.get()
            {
                notice.view.setHidden(true);
            }
        });
        // SAFETY: Scheduled on the main run loop; the block runs on the main thread.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(SHOW_SECONDS, false, &block)
        };
    }

    pub(super) fn layout_copy_notice(&self, page: NSRect) {
        let Some(notice) = self.ivars().copy_notice.get() else {
            return;
        };
        let width = notice.width().min(page.size.width);
        notice.view.setFrame(NSRect::new(
            NSPoint::new(
                page.origin.x + (page.size.width - width) / 2.0,
                page.origin.y + page.size.height - HEIGHT - MARGIN,
            ),
            NSSize::new(width, HEIGHT),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::markdown_link;

    #[test]
    fn builds_markdown_links() {
        assert_eq!(
            markdown_link("A [b] \\ c", "https://e.com/x_(y)"),
            "[A \\[b\\] \\\\ c](https://e.com/x_%28y%29)"
        );
        assert_eq!(
            markdown_link("  ", "https://e.com/"),
            "[https://e.com/](https://e.com/)"
        );
    }
}
