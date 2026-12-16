// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 選んだ文字のそばに出す AI の解説。
//!
//! 選んだ部分のすぐ下にポップオーバーを出し、端末の中の言語モデル（Apple Intelligence）で短く解説する。
//! 文章は外へ送らない。続けて聞きたいときは「チャットで続ける」で右のチャットに渡す。
//! Apple Intelligence を使えない Mac では、理由を出してチャットで解説する道を示す。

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

/// ポップオーバーの中身の幅と余白
const POPOVER_WIDTH: f64 = 360.0;
const POPOVER_PADDING: f64 = 14.0;

/// 解説を頼むときに送る文字数の上限
const MAX_CHARS: usize = 2000;

/// 言語モデルへの役割の指示
const INSTRUCTIONS: &str = "あなたは Web ページを読む人を助けるアシスタントです。\
利用者がページの中で選んだ文章を、日本語で短く（3〜5 文）わかりやすく解説してください。\
専門用語があれば意味を添えてください。前置きや見出しは付けず、Markdown の記号（** や # など）を使わない普通の文章で答えてください。";

/// 選んだ文章と、その位置（ページの表示領域の座標、CSS のピクセル）を返すスクリプト
const SELECTION_SCRIPT: &str = r"(() => {
  const s = window.getSelection();
  if (!s || s.isCollapsed || s.rangeCount === 0) return null;
  const r = s.getRangeAt(0).getBoundingClientRect();
  return JSON.stringify({ text: String(s), x: r.left, y: r.top, w: r.width, h: r.height });
})()";

/// 選んだ部分
struct Selection {
    text: String,
    rect: NSRect,
}

impl WindowController {
    /// 右クリックの「選択した部分をその場で解説」
    pub(crate) fn explain_selection_inline(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let this = Cell::new(Some(self.retain()));
        let view = web_view.clone();
        let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            let Some(this) = this.take() else { return };
            // SAFETY: WebKit がメインスレッドで、結果（または nil）を渡して呼ぶ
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
        // SAFETY: 引数なしでアニメーションを始めるだけ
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

        // ページの色に左右されず読めるよう、ポップオーバーの素材の背景を敷く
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
        // 選んだ部分の下に出す（下は、上下を反転したビューでは MaxY、反転していなければ MinY）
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
            // SAFETY: 引数なしでアニメーションを止めるだけ
            unsafe { spinner.stopAnimation(None) };
            spinner.setHidden(true);
            let text = match result {
                Ok(text) => plain_text(&text),
                Err(message) => format!("解説できませんでした。{message}"),
            };
            label.setStringValue(&NSString::from_str(&text));
            // 中身の高さが変わったので、ポップオーバーの大きさを合わせ直す
            popover.setContentSize(background.fittingSize());
        });
    }

    /// 「チャットで続ける」: 選んだ部分をチャットに渡して、説明を頼む
    pub(crate) fn continue_inline_explanation(&self) {
        let Some((popover, text)) = self.ivars().inline_explanation.take() else {
            return;
        };
        // SAFETY: 引数なしでポップオーバーを閉じるだけ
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

/// 答えから Markdown の強調と見出しの記号を取り除き、箇条書きを「・」にする（指示しても付けることがある）
fn plain_text(text: &str) -> String {
    text.replace("**", "")
        .lines()
        .map(|line| {
            let line = line.trim_start_matches('#').trim_start();
            // 箇条書きの記号は「・」にする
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

/// スクリプトの結果から、選んだ文章と Web ビューの中の位置を読む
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
    // CSS のピクセルを、ページの拡大率（ページのズームと拡大鏡）でビューの座標にする
    // SAFETY: 引数のない getter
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
    // 画面の外（スクロールで見えない位置）なら、Web ビューの中に収める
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
