// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Inline AI explanation of the selected text, shown in a popover below the selection.
//!
//! Uses the on-device model (Apple Intelligence), so text never leaves the Mac. The continue-in-chat button
//! hands the selection to the chat; on Macs without Apple Intelligence it shows why and offers the chat instead.

use std::cell::Cell;

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSFont, NSLayoutConstraintOrientation, NSPopover, NSPopoverBehavior, NSProgressIndicator,
    NSProgressIndicatorStyle, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
    NSViewController, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{NSEdgeInsets, NSError, NSPoint, NSRect, NSRectEdge, NSSize, NSString};
use objc2_web_kit::WKWebView;

use super::WindowController;
use crate::assistant;
use crate::cocoa::{WebViewExt, button};

/// Popover content width and padding, in points.
const POPOVER_WIDTH: f64 = 360.0;
const POPOVER_PADDING: f64 = 14.0;

/// Maximum characters of selection sent to the model.
const MAX_CHARS: usize = 2000;

/// System instructions for the model.
const INSTRUCTIONS: &str = "あなたは Web ページを読む人を助けるアシスタントです。\
利用者がページの中で選んだ文章を、日本語で短く（3〜5 文）わかりやすく解説してください。\
専門用語があれば意味を添えてください。前置きや見出しは付けず、Markdown の記号（** や # など）を使わない普通の文章で答えてください。";

/// Returns the selected text and its rect in viewport CSS pixels.
const SELECTION_SCRIPT: &str = r"(() => {
  const s = window.getSelection();
  if (!s || s.isCollapsed || s.rangeCount === 0) return null;
  const r = s.getRangeAt(0).getBoundingClientRect();
  return JSON.stringify({ text: String(s), x: r.left, y: r.top, w: r.width, h: r.height });
})()";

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
        web_view.evaluate_script(SELECTION_SCRIPT, Some(&completion));
    }

    fn show_inline_explanation(&self, web_view: &WKWebView, selection: &Selection) {
        let mtm = self.mtm();
        let label =
            NSTextField::wrappingLabelWithString(&NSString::from_str("解説しています…"), mtm);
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
            "エージェントで続ける",
            self,
            sel!(continueInlineExplanation:),
        );
        let views: [&NSView; 3] = [&label, &spinner, &chat];
        let stack =
            NSStackView::stackViewWithViews(&objc2_foundation::NSArray::from_slice(&views), mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::Leading);
        stack.setSpacing(10.0);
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
        let background = NSVisualEffectView::new(mtm);
        background.setMaterial(NSVisualEffectMaterial::Popover);
        background.setState(NSVisualEffectState::Active);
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
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setContentViewController(Some(&controller));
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
        if let Err(reason) = assistant::availability() {
            spinner.setHidden(true);
            label.setStringValue(&NSString::from_str(&format!(
                "{}\n「エージェントで続ける」で、右のエージェントに解説を頼めます。",
                reason.message()
            )));
            return;
        }
        let title = web_view.page_title().map_or_default(|t| t.to_string());
        let prompt = format!("ページの題名: {title}\n\n選んだ部分:\n{quoted}");
        assistant::respond(INSTRUCTIONS, &prompt, move |result| {
            // SAFETY: Stops the animation; takes no arguments.
            unsafe { spinner.stopAnimation(None) };
            spinner.setHidden(true);
            let text = match result {
                Ok(text) => plain_text(&text),
                Err(message) => format!("解説できませんでした。{message}"),
            };
            label.setStringValue(&NSString::from_str(&text));
            popover.setContentSize(background.fittingSize());
        });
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
        self.ask_ai_about_page(Some(&format!(
            "このページの次の部分を説明してください。\n\n{quoted}"
        )));
    }
}

/// Strips Markdown emphasis and heading marks and turns bullets into "・"; the model adds them despite instructions.
fn plain_text(text: &str) -> String {
    text.replace("**", "")
        .lines()
        .map(|line| {
            let line = line.trim_start_matches('#').trim_start();
            match line.strip_prefix("* ").or_else(|| line.strip_prefix("- ")) {
                Some(rest) => format!("・{}", rest.trim_start()),
                None => line.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn parse_selection(json: &str, web_view: &WKWebView) -> Option<Selection> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = value.get("text")?.as_str()?.trim().to_owned();
    if text.is_empty() {
        return None;
    }
    let number = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0)
    };
    // Convert CSS pixels to view points using page zoom and magnification.
    // SAFETY: Argument-less getter.
    let scale = web_view.page_zoom() * unsafe { web_view.magnification() };
    let (x, y, w, h) = (
        number("x") * scale,
        number("y") * scale,
        number("w") * scale,
        number("h") * scale,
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
            plain_text("**見出し**\n## 説明\n本文"),
            "見出し\n説明\n本文"
        );
        assert_eq!(plain_text("*   一つ目\n- 二つ目"), "・一つ目\n・二つ目");
    }
}
