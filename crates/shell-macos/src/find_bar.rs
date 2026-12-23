// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! In-page find bar, floating in Liquid Glass at the page's top right. Behavior lives in WindowController.

use crate::cocoa::TargetAction;
use std::fmt::Write;

use crate::ui::FloatingGlass;
use crate::ui::icon_button::{self, IconButton};
use crate::ui::tokens::{color, radius, spacing};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSFont, NSLayoutAttribute, NSSearchField, NSSearchFieldDelegate, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

pub const WIDTH: f64 = 392.0;
pub const HEIGHT: f64 = 40.0;
/// Inset from the page's top-right corner.
pub const MARGIN: f64 = spacing::MEDIUM;
/// Capsule shape, matching macOS 26 toolbar buttons.
const CORNER_RADIUS: f64 = radius::capsule(HEIGHT);
const FIELD_WIDTH: f64 = 190.0;
const COUNT_WIDTH: f64 = 64.0;
/// Short English text so it fits in `COUNT_WIDTH`.
pub const NOT_FOUND_LABEL: &str = "Not found";

pub struct FindBar {
    pub glass: FloatingGlass,
    pub view: Retained<NSView>,
    pub field: Retained<NSSearchField>,
    /// e.g. "3 / 12" or "Not found".
    pub count: Retained<NSTextField>,
    /// Match case toggle.
    pub case_sensitive: Retained<IconButton>,
}

/// Controls call `findFieldChanged:` / `findCaseSensitiveChanged:` / `findPrevious:` / `findNext:` /
/// `closeFindBar:` on `target` (WindowController).
pub fn make(
    mtm: MainThreadMarker,
    target: &AnyObject,
    delegate: &ProtocolObject<dyn NSSearchFieldDelegate>,
) -> FindBar {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, HEIGHT));
    // Only the glass's contentView is guaranteed to render inside the glass, so put everything in `content`.
    let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
    let view = glass.view.clone();
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    glass.glass.setContentView(Some(&content));

    let field = crate::ui::field::search_field(mtm);
    field.setPlaceholderString(Some(&NSString::from_str(&tr!("window-find-placeholder"))));
    // Search on every keystroke; Enter goes to the next match.
    field.setSendsSearchStringImmediately(true);
    field.set_target_action(target, sel!(findFieldChanged:));
    // SAFETY: The delegate (WindowController) lives until the app exits.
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
    count.setTextColor(Some(&color::secondary_text()));
    count.setAlignment(objc2_app_kit::NSTextAlignment::Right);
    count
        .widthAnchor()
        .constraintEqualToConstant(COUNT_WIDTH)
        .setActive(true);

    let icon_button = |symbol: &str, label: &str, action| {
        let button = IconButton::new(mtm, label, target, action);
        button.setImage(crate::ui::symbol_image(symbol, label).as_deref());
        for side in [button.widthAnchor(), button.heightAnchor()] {
            side.constraintEqualToConstant(icon_button::SIZE)
                .setActive(true);
        }
        button
    };
    let button = |symbol: &str, label: &str, action| {
        Retained::into_super(Retained::into_super(Retained::into_super(icon_button(
            symbol, label, action,
        ))))
    };
    let case_sensitive = icon_button(
        "textformat",
        &tr!("window-find-case-sensitive"),
        sel!(findCaseSensitiveChanged:),
    );
    case_sensitive.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
    set_case_sensitive(&case_sensitive, false);
    let views: [Retained<NSView>; 6] = [
        Retained::into_super(Retained::into_super(Retained::into_super(field.clone()))),
        Retained::into_super(Retained::into_super(count.clone())),
        Retained::into_super(Retained::into_super(Retained::into_super(
            case_sensitive.clone(),
        ))),
        button(
            "chevron.up",
            &tr!("window-find-previous"),
            sel!(findPrevious:),
        ),
        button("chevron.down", &tr!("window-find-next"), sel!(findNext:)),
        button("xmark", &tr!("window-find-close"), sel!(closeFindBar:)),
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
    FindBar {
        glass,
        view,
        field,
        count,
        case_sensitive,
    }
}

pub fn set_case_sensitive(button: &IconButton, on: bool) {
    button.setState(if on {
        objc2_app_kit::NSControlStateValueOn
    } else {
        objc2_app_kit::NSControlStateValueOff
    });
    button.set_on(on);
}

/// Encodes `text` as a double-quoted JavaScript string literal.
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

/// Script that returns how many times `query` occurs in the page text.
pub fn count_script(query: &str, case_sensitive: bool) -> String {
    format!(
        "((q, cs) => {{ let t = document.body ? document.body.innerText : ''; \
         if (!cs) {{ t = t.toLocaleLowerCase(); q = q.toLocaleLowerCase(); }} \
         if (!q) return 0; let n = 0, i = 0; \
         while ((i = t.indexOf(q, i)) !== -1) {{ n++; i += q.length; }} return n; }})({}, {case_sensitive})",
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
