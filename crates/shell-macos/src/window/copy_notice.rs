// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Edit > Copy Page URL / Copy as Markdown Link, and the short notice shown after copying.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSColor, NSFont, NSImageView, NSLayoutAttribute, NSPasteboard, NSPasteboardTypeString,
    NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString, NSTimer};

use super::WindowController;
use crate::cocoa::WebViewExt;
use crate::ui::FloatingGlass;
use crate::ui::tokens::{radius, spacing};

const HEIGHT: f64 = 32.0;
/// Inset from the page's top edge.
const MARGIN: f64 = spacing::MEDIUM;
const CORNER_RADIUS: f64 = radius::capsule(HEIGHT);
const DONE_SYMBOL: &str = "checkmark.circle.fill";
const HINT_SYMBOL: &str = "info.circle.fill";
const FAILED_SYMBOL: &str = "exclamationmark.triangle.fill";
const SHOW_SECONDS: f64 = 1.5;

/// What a notice reports, which sets its icon.
#[derive(Clone, Copy)]
pub(crate) enum Notice {
    Done,
    Hint,
    Failed,
}

pub(crate) struct CopyNotice {
    glass: FloatingGlass,
    icon: Retained<NSImageView>,
    label: Retained<NSTextField>,
    stack: Retained<NSStackView>,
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
        let notice = self.ivars().copy_notice.get_or_init(|| {
            let notice = make(self.mtm());
            if let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) {
                root.addSubview(&notice.glass.view);
            }
            notice
        });
        let (symbol, color) = match kind {
            Notice::Done => (DONE_SYMBOL, NSColor::systemGreenColor()),
            Notice::Hint => (HINT_SYMBOL, NSColor::secondaryLabelColor()),
            Notice::Failed => (FAILED_SYMBOL, NSColor::systemOrangeColor()),
        };
        notice
            .icon
            .setImage(crate::ui::symbol_image(symbol, "").as_deref());
        notice.icon.setContentTintColor(Some(&color));
        notice.label.setStringValue(&NSString::from_str(text));
        notice.glass.refresh_theme();
        notice.glass.view.setHidden(false);
        self.layout_copy_notice(self.page_area());
        let generation = self.ivars().copy_notice_generation.get() + 1;
        self.ivars().copy_notice_generation.set(generation);
        let this = self.retain();
        let block = RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| {
            if this.ivars().copy_notice_generation.get() == generation
                && let Some(notice) = this.ivars().copy_notice.get()
            {
                notice.glass.view.setHidden(true);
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
        let width = notice.stack.fittingSize().width.min(page.size.width);
        notice.glass.view.setFrame(NSRect::new(
            NSPoint::new(
                page.origin.x + (page.size.width - width) / 2.0,
                page.origin.y + page.size.height - HEIGHT - MARGIN,
            ),
            NSSize::new(width, HEIGHT),
        ));
    }
}

fn make(mtm: MainThreadMarker) -> CopyNotice {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(HEIGHT, HEIGHT));
    let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    glass.glass.setContentView(Some(&content));

    let icon = NSImageView::new(mtm);
    let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    let views: [Retained<NSView>; 2] = [
        Retained::into_super(Retained::into_super(icon.clone())),
        Retained::into_super(Retained::into_super(label.clone())),
    ];
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(spacing::STANDARD);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: spacing::MEDIUM,
        bottom: 0.0,
        right: spacing::MEDIUM,
    });
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    content.addSubview(&stack);
    for constraint in [
        stack
            .leadingAnchor()
            .constraintEqualToAnchor(&content.leadingAnchor()),
        stack
            .trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor()),
        stack
            .topAnchor()
            .constraintEqualToAnchor(&content.topAnchor()),
        stack
            .bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    glass.view.setHidden(true);
    CopyNotice {
        glass,
        icon,
        label,
        stack,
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
