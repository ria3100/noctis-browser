// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページ内検索のバー（ページの右上に Liquid Glass で浮かべる）。動作は WindowController が受け持つ。

use crate::cocoa::TargetAction;
use std::fmt::Write;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSColor, NSFont, NSGlassEffectView, NSGlassEffectViewStyle, NSLayoutAttribute, NSSearchField,
    NSSearchFieldDelegate, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

pub const WIDTH: f64 = 360.0;
pub const HEIGHT: f64 = 40.0;
/// ページの右上の角からの間隔
pub const MARGIN: f64 = 10.0;
/// 角の丸み（高さの半分のカプセル形。macOS 26 のツールバーのボタンとそろえる）
const CORNER_RADIUS: f64 = HEIGHT / 2.0;
const FIELD_WIDTH: f64 = 190.0;
const COUNT_WIDTH: f64 = 64.0;
/// 一致がないときの表示。件数の欄（`COUNT_WIDTH`）に収まるよう、短い英語にする
pub const NOT_FOUND_LABEL: &str = "Not found";

pub struct FindBar {
    pub view: Retained<NSGlassEffectView>,
    pub field: Retained<NSSearchField>,
    /// 「3 / 12」「Not found」
    pub count: Retained<NSTextField>,
}

/// 検索バーを作る。ボタンと入力欄は `target`（WindowController）の
/// findFieldChanged: / findPrevious: / findNext: / closeFindBar: を呼ぶ。
pub fn make(
    mtm: MainThreadMarker,
    target: &AnyObject,
    delegate: &ProtocolObject<dyn NSSearchFieldDelegate>,
) -> FindBar {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, HEIGHT));
    // ページの上に浮かぶ操作の部品なので Liquid Glass にする。
    // Glass に入ると保証されるのは contentView だけなので、部品はすべて content の中に置く
    let view = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
    view.setStyle(NSGlassEffectViewStyle::Regular);
    view.setCornerRadius(CORNER_RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    view.setContentView(Some(&content));

    let field = NSSearchField::new(mtm);
    field.setPlaceholderString(Some(&NSString::from_str("ページ内を検索")));
    // 入力するたびに検索する（Enter は次の一致へ）
    field.setSendsSearchStringImmediately(true);
    field.set_target_action(target, sel!(findFieldChanged:));
    // SAFETY: delegate（WindowController）はアプリが終わるまで生きている
    unsafe { field.setDelegate(Some(delegate)) };
    field
        .widthAnchor()
        .constraintEqualToConstant(FIELD_WIDTH)
        .setActive(true);

    let count = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    count.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
        NSFont::smallSystemFontSize(),
        0.0,
    )));
    count.setTextColor(Some(&NSColor::secondaryLabelColor()));
    count.setAlignment(objc2_app_kit::NSTextAlignment::Right);
    count
        .widthAnchor()
        .constraintEqualToConstant(COUNT_WIDTH)
        .setActive(true);

    let button = |symbol: &str, label: &str, action| {
        let button = crate::ui::symbol_button(mtm, symbol, label, target, action);
        button.setToolTip(Some(&NSString::from_str(label)));
        Retained::into_super(Retained::into_super(button))
    };
    let views: [Retained<NSView>; 5] = [
        Retained::into_super(Retained::into_super(Retained::into_super(field.clone()))),
        Retained::into_super(Retained::into_super(count.clone())),
        button("chevron.up", "前を検索（⇧⌘G）", sel!(findPrevious:)),
        button("chevron.down", "次を検索（⌘G）", sel!(findNext:)),
        button("xmark", "閉じる（esc）", sel!(closeFindBar:)),
    ];
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(8.0);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: 10.0,
        bottom: 0.0,
        right: 14.0,
    });
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    content.addSubview(&stack);
    for (a, b) in [
        (stack.leadingAnchor(), content.leadingAnchor()),
        (stack.trailingAnchor(), content.trailingAnchor()),
    ] {
        a.constraintEqualToAnchor(&b).setActive(true);
    }
    stack
        .centerYAnchor()
        .constraintEqualToAnchor(&content.centerYAnchor())
        .setActive(true);
    view.setHidden(true);
    FindBar { view, field, count }
}

/// JavaScript の文字列リテラル（"..."）にする
pub fn js_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// ページの本文に query が何回出てくるか（大文字・小文字は区別しない）を返すスクリプト
pub fn count_script(query: &str) -> String {
    format!(
        "(q => {{ const t = (document.body ? document.body.innerText : '').toLocaleLowerCase(); \
         q = q.toLocaleLowerCase(); if (!q) return 0; let n = 0, i = 0; \
         while ((i = t.indexOf(q, i)) !== -1) {{ n++; i += q.length; }} return n; }})({})",
        js_string(query)
    )
}

#[cfg(test)]
mod tests {
    use super::js_string;

    #[test]
    fn escapes_js_strings() {
        assert_eq!(js_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(js_string("日本語"), "\"日本語\"");
        assert_eq!(js_string("\u{1}"), "\"\\u0001\"");
    }
}
