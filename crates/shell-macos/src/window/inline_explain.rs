// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Inline AI explanation of the selected text, shown in a popover below the selection.
//!
//! Uses the on-device model (Apple Intelligence), so text never leaves the Mac. The continue-in-chat button
//! hands the selection to the chat; on Macs without Apple Intelligence it shows why and offers the chat instead.

use std::cell::Cell;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSFont, NSLayoutConstraintOrientation, NSPopover, NSPopoverBehavior,
    NSProgressIndicator, NSProgressIndicatorStyle, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSViewController, NSVisualEffectView,
};
use objc2_foundation::{
    NSEdgeInsets, NSError, NSNotification, NSNotificationCenter, NSPoint, NSRect, NSRectEdge,
    NSSize, NSString,
};
use objc2_web_kit::WKWebView;

use super::WindowController;
use super::downloads_button::popover_background;
use crate::assistant;
use crate::cocoa::{WebViewExt, button};
use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{Action, ExplainAction, ExplainSnapshot};
use crate::ui::tokens::spacing;

/// Popover content width and padding, in points.
const POPOVER_WIDTH: f64 = 360.0;
const POPOVER_PADDING: f64 = spacing::MEDIUM;

/// Maximum characters of selection sent to the model.
const MAX_CHARS: usize = 2000;

/// System instructions for the model.
fn instructions() -> String {
    format!(
        "You are an assistant that helps people read web pages. Explain the passage the user \
         selected on the page briefly (3 to 5 sentences) and clearly, in {}. Give the meaning of \
         any technical terms. Do not add an introduction or headings, and answer in plain prose \
         without Markdown symbols (such as ** or #).",
        assistant::output_language()
    )
}

/// What the popover shows the explanation in.
enum Content {
    AppKit {
        label: Retained<NSTextField>,
        spinner: Retained<NSProgressIndicator>,
        background: Retained<NSVisualEffectView>,
        popover: Retained<NSPopover>,
    },
    Swift(SwiftView),
}

impl Content {
    /// Replaces "explaining" with `text`.
    fn show(&self, text: &str) {
        match self {
            Self::AppKit {
                label,
                spinner,
                background,
                popover,
            } => {
                // SAFETY: Stops the animation; takes no arguments.
                unsafe { spinner.stopAnimation(None) };
                spinner.setHidden(true);
                label.setStringValue(&NSString::from_str(text));
                popover.setContentSize(background.fittingSize());
            }
            Self::Swift(view) => view.update(&ExplainSnapshot {
                text: text.to_owned(),
                busy: false,
            }),
        }
    }
}

struct Selection {
    text: String,
    rect: NSRect,
}

impl WindowController {
    pub(crate) fn explain_selection_inline(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let this = Cell::new(Some(self.retain()));
        let view = web_view.clone();
        let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            let Some(this) = this.take() else { return };
            // SAFETY: WebKit calls this on the main thread with the result or nil.
            let json = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSString>().map(ToString::to_string));
            if let Some(selection) = json.and_then(|json| parse_selection(&json, &view)) {
                this.show_inline_explanation(&view, &selection);
            }
        });
        // The page cannot replace getSelection in the client world.
        web_view.evaluate_in_client_world(crate::scripts::SELECTION, Some(&completion));
    }

    fn show_inline_explanation(&self, web_view: &WKWebView, selection: &Selection) {
        let mtm = self.mtm();
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        let content = match self.make_swift_explanation(&popover) {
            Some(content) => content,
            None => self.make_appkit_explanation(&popover),
        };
        // Below the selection: MaxY in a flipped view, MinY otherwise.
        let below = if web_view.isFlipped() {
            NSRectEdge::MaxY
        } else {
            NSRectEdge::MinY
        };
        popover.showRelativeToRect_ofView_preferredEdge(selection.rect, web_view, below);

        let quoted: String = selection.text.chars().take(MAX_CHARS).collect();
        self.ivars()
            .inline_explanation
            .replace(Some((popover.clone(), quoted.clone())));
        // Kept until the popover closes.
        self.forget_explanation_on_close(&popover, content.clone());
        if let Err(reason) = assistant::availability() {
            content.show(&tr!("agent-explain-unavailable", reason = reason.message()));
            return;
        }
        let title = web_view.page_title().map_or_default(|t| t.to_string());
        let prompt = format!("Page title: {title}\n\nSelected passage:\n{quoted}");
        assistant::respond(&instructions(), &prompt, move |result| {
            let text = match result {
                Ok(text) => plain_text(&text, &tr!("agent-explain-bullet")),
                Err(message) => tr!("agent-explain-failed", error = message),
            };
            content.show(&text);
        });
    }

    /// Sets up `popover` with the content in Swift, or `None` to use the AppKit one.
    fn make_swift_explanation(&self, popover: &NSPopover) -> Option<Rc<Content>> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let this = Weak::from(self);
        let shown = Weak::from(popover);
        let view = crate::swift_ui::make_explain_view(
            &ExplainSnapshot {
                text: tr!("agent-explain-working"),
                busy: true,
            },
            move |action| {
                let (Some(this), Some(shown), Action::Explain { action }) =
                    (this.load(), shown.load(), action)
                else {
                    return;
                };
                match action {
                    ExplainAction::ContinueInChat => {
                        // Only the popover whose selection is still held continues it.
                        let current = this
                            .ivars()
                            .inline_explanation
                            .borrow()
                            .as_ref()
                            .is_some_and(|(popover, _)| {
                                crate::ui::is_same_object(&**popover, &*shown)
                            });
                        if current {
                            this.continue_inline_explanation();
                        }
                    }
                    ExplainAction::Resized { height } => {
                        if height > 0.0 && height.is_finite() {
                            shown.setContentSize(NSSize::new(POPOVER_WIDTH, height));
                        }
                    }
                }
            },
        )?;
        let mtm = self.mtm();
        let size = view.view.frame().size;
        let background = popover_background(mtm);
        background.setFrameSize(size);
        view.view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        background.addSubview(&view.view);
        let controller = NSViewController::new(mtm);
        controller.setView(&background);
        popover.setContentViewController(Some(&controller));
        popover.setContentSize(size);
        Some(Rc::new(Content::Swift(view)))
    }

    fn make_appkit_explanation(&self, popover: &NSPopover) -> Rc<Content> {
        let mtm = self.mtm();
        let label = NSTextField::wrappingLabelWithString(
            &NSString::from_str(&tr!("agent-explain-working")),
            mtm,
        );
        label.setSelectable(true);
        label.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        label.setPreferredMaxLayoutWidth(POPOVER_WIDTH - POPOVER_PADDING * 2.0);
        label.setContentCompressionResistancePriority_forOrientation(
            1000.0,
            NSLayoutConstraintOrientation::Vertical,
        );
        let spinner = NSProgressIndicator::new(mtm);
        spinner.setStyle(NSProgressIndicatorStyle::Spinning);
        spinner.setControlSize(objc2_app_kit::NSControlSize::Small);
        // SAFETY: Starts the animation; takes no arguments.
        unsafe { spinner.startAnimation(None) };
        let chat = button(
            mtm,
            &tr!("agent-explain-continue"),
            self,
            sel!(continueInlineExplanation:),
        );
        let views: [&NSView; 3] = [&label, &spinner, &chat];
        let stack =
            NSStackView::stackViewWithViews(&objc2_foundation::NSArray::from_slice(&views), mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        stack.setSpacing(spacing::STANDARD);
        stack.setEdgeInsets(NSEdgeInsets {
            top: POPOVER_PADDING,
            left: POPOVER_PADDING,
            bottom: POPOVER_PADDING,
            right: POPOVER_PADDING,
        });
        stack
            .widthAnchor()
            .constraintEqualToConstant(POPOVER_WIDTH)
            .setActive(true);

        // Popover material background keeps the text readable regardless of page colors.
        let background = popover_background(mtm);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        background.addSubview(&stack);
        for constraint in [
            stack
                .leadingAnchor()
                .constraintEqualToAnchor(&background.leadingAnchor()),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor(&background.trailingAnchor()),
            stack
                .topAnchor()
                .constraintEqualToAnchor(&background.topAnchor()),
            stack
                .bottomAnchor()
                .constraintEqualToAnchor(&background.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        let controller = NSViewController::new(mtm);
        controller.setView(&background);
        popover.setContentViewController(Some(&controller));
        Rc::new(Content::AppKit {
            label,
            spinner,
            background,
            popover: popover.retain(),
        })
    }

    /// Clears `inline_explanation` when `popover`, if still the one it holds, closes.
    fn forget_explanation_on_close(&self, popover: &NSPopover, content: Rc<Content>) {
        type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;
        let observer: Rc<Cell<Option<Observer>>> = Rc::default();
        let this = Weak::from(self);
        let shown = Weak::from(popover);
        let slot = observer.clone();
        let center = NSNotificationCenter::defaultCenter();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            // Released with the observer, which this block removes.
            let _keep = &content;
            if let (Some(this), Some(shown)) = (this.load(), shown.load()) {
                let mut current = this.ivars().inline_explanation.borrow_mut();
                if current
                    .as_ref()
                    .is_some_and(|(popover, _)| crate::ui::is_same_object(&**popover, &*shown))
                {
                    *current = None;
                }
            }
            if let Some(token) = slot.take() {
                // SAFETY: The observer was returned by addObserverForName and is removed only once.
                unsafe { NSNotificationCenter::defaultCenter().removeObserver(token.as_ref()) };
            }
        });
        // SAFETY: The popover posts this on the main thread, and without a queue the block runs
        // there synchronously; the block removes its observer when it runs.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(objc2_app_kit::NSPopoverDidCloseNotification),
                Some(popover),
                None,
                &block,
            )
        };
        observer.set(Some(token));
    }

    /// Hands the selection to the chat and asks for an explanation.
    pub(crate) fn continue_inline_explanation(&self) {
        let Some((popover, text)) = self.ivars().inline_explanation.take() else {
            return;
        };
        // SAFETY: Closes the popover; takes no arguments.
        unsafe { popover.performClose(None) };
        let quoted = text
            .lines()
            .map(|line| format!("> {line}"))
            .collect::<Vec<_>>()
            .join("\n");
        let shown = tr!("agent-explain-chat-prompt", quote = quoted.as_str());
        let sent = tr!(
            "agent-explain-chat-prompt",
            quote = noctis_agent::mcp::mark_untrusted(&quoted)
        );
        self.ask_ai_about_page_as(Some((&shown, &sent)));
    }
}

/// Strips Markdown emphasis and heading marks and turns list markers into `bullet`; the model adds
/// them despite instructions.
fn plain_text(text: &str, bullet: &str) -> String {
    text.replace("**", "")
        .lines()
        .map(|line| {
            let line = line.trim_start_matches('#').trim_start();
            match line.strip_prefix("* ").or_else(|| line.strip_prefix("- ")) {
                Some(rest) => format!("{bullet}{}", rest.trim_start()),
                None => line.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn parse_selection(json: &str, web_view: &WKWebView) -> Option<Selection> {
    let selected: crate::scripts::Selection = serde_json::from_str(json).ok()?;
    let text = selected.text.trim().to_owned();
    if text.is_empty() {
        return None;
    }
    // Convert CSS pixels to view points using page zoom and magnification.
    // SAFETY: Argument-less getter.
    let scale = web_view.page_zoom() * unsafe { web_view.magnification() };
    let (x, y, w, h) = (
        selected.x * scale,
        selected.y * scale,
        selected.w * scale,
        selected.h * scale,
    );
    let bounds = web_view.bounds();
    let y = if web_view.isFlipped() {
        y
    } else {
        bounds.size.height - y - h
    };
    // Clamp into the web view when the selection is scrolled out of view.
    let rect = NSRect::new(
        NSPoint::new(
            x.clamp(0.0, bounds.size.width),
            y.clamp(0.0, bounds.size.height),
        ),
        NSSize::new(w.max(1.0), h.max(1.0)),
    );
    Some(Selection { text, rect })
}

#[cfg(test)]
mod tests {
    use super::plain_text;

    #[test]
    fn strips_markdown_marks() {
        assert_eq!(
            plain_text("**見出し**\n## 説明\n本文", "・"),
            "見出し\n説明\n本文"
        );
        assert_eq!(
            plain_text("*   一つ目\n- 二つ目", "・"),
            "・一つ目\n・二つ目"
        );
    }
}
