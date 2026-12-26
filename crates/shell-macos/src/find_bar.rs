// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! In-page find bar, floating in Liquid Glass at the page's top right. Behavior lives in WindowController.

use crate::cocoa::{TargetAction, select_all_text};
use crate::ui::is_same_object;
use std::cell::{Cell, RefCell};
use std::fmt::Write;

use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::FindBarSnapshot;
use crate::ui::FloatingGlass;
use crate::ui::icon_button::{self, IconButton};
use crate::ui::tokens::{color, radius, spacing};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSControl, NSFont, NSLayoutAttribute, NSSearchField, NSSearchFieldDelegate, NSStackView,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

pub const WIDTH: f64 = 392.0;
/// The narrowest the bar gets, which still holds a little of the field and its buttons.
const MIN_WIDTH: f64 = 160.0;
pub const HEIGHT: f64 = 40.0;
/// Inset from the page's top-right corner.
pub const MARGIN: f64 = spacing::MEDIUM;
/// Capsule shape, matching macOS 26 toolbar buttons.
const CORNER_RADIUS: f64 = radius::capsule(HEIGHT);
const FIELD_WIDTH: f64 = 190.0;
const COUNT_WIDTH: f64 = 64.0;
/// Short English text so it fits in `COUNT_WIDTH`.
pub const NOT_FOUND_LABEL: &str = "Not found";

/// Where the top of a bar spanning `x` for `width` goes: just inside the top of `page`, or under
/// whichever of the bars `above` it would overlap.
pub fn top_under<const N: usize>(
    page: NSRect,
    x: f64,
    width: f64,
    above: [Option<NSRect>; N],
) -> f64 {
    above
        .into_iter()
        .flatten()
        .filter(|a| a.origin.x < x + width && x < a.origin.x + a.size.width)
        .map(|a| a.origin.y - spacing::SMALL)
        .fold(page.origin.y + page.size.height - MARGIN, f64::min)
}

/// The bar's width in an area `width` wide.
pub fn fitted_width(width: f64) -> f64 {
    (width - MARGIN * 2.0).clamp(MIN_WIDTH, WIDTH)
}

/// The bar's frame, `width` wide, at the top right of `area`, clear of the bars `above`.
pub fn frame<const N: usize>(area: NSRect, width: f64, above: [Option<NSRect>; N]) -> NSRect {
    let x = area.origin.x + area.size.width - width - MARGIN;
    let top = top_under(area, x, width, above);
    NSRect::new(NSPoint::new(x, top - HEIGHT), NSSize::new(width, HEIGHT))
}

/// How far `target` must move down to be clear of `bar`, or `None` if the bar doesn't cover it.
pub fn depth_under(target: NSRect, bar: NSRect) -> Option<f64> {
    let top = target.origin.y + target.size.height;
    let covered = bar.origin.x < target.origin.x + target.size.width
        && target.origin.x < bar.origin.x + bar.size.width
        && bar.origin.y < top
        && target.origin.y < bar.origin.y + bar.size.height;
    covered.then_some(top - bar.origin.y)
}

pub struct FindBar {
    pub view: Retained<NSView>,
    content: Content,
}

enum Content {
    AppKit(Box<Controls>),
    /// The Swift bar (`NOCTIS_SWIFT_UI=1`), with the text of its field.
    Swift {
        swift: SwiftView,
        query: RefCell<String>,
        revision: Cell<u64>,
    },
}

struct Controls {
    glass: FloatingGlass,
    field: Retained<NSSearchField>,
    /// e.g. "3 / 12" or "Not found".
    count: Retained<NSTextField>,
    /// Match case toggle.
    case_sensitive: Retained<IconButton>,
}

impl FindBar {
    /// A bar drawn by `swift`.
    pub(crate) fn swift(swift: SwiftView) -> Self {
        swift.view.setHidden(true);
        Self {
            view: swift.view.clone(),
            content: Content::Swift {
                swift,
                query: RefCell::new(String::new()),
                revision: Cell::new(0),
            },
        }
    }

    /// Whether the bar is the Swift one, which folds what does not fit.
    pub(crate) fn folds(&self) -> bool {
        matches!(self.content, Content::Swift { .. })
    }

    pub(crate) fn query(&self) -> String {
        match &self.content {
            Content::AppKit(controls) => controls.field.stringValue().to_string(),
            Content::Swift { query, .. } => query.borrow().clone(),
        }
    }

    /// Takes the text typed in the Swift field.
    pub(crate) fn typed(&self, text: String) {
        if let Content::Swift { query, .. } = &self.content {
            query.replace(text);
        }
    }

    /// Puts `text` in the field, in place of what is typed there.
    pub(crate) fn set_query(&self, text: &str) {
        match &self.content {
            Content::AppKit(controls) => {
                controls.field.setStringValue(&NSString::from_str(text));
            }
            Content::Swift {
                query, revision, ..
            } => {
                text.clone_into(&mut query.borrow_mut());
                revision.set(revision.get() + 1);
            }
        }
    }

    /// Focuses the field with its text selected. The bar is shown.
    pub(crate) fn focus(&self, window: &NSWindow) {
        let field = match &self.content {
            Content::AppKit(controls) => Some(Retained::into_super(controls.field.clone())),
            Content::Swift { .. } => {
                // The field is made at layout.
                self.view.layoutSubtreeIfNeeded();
                crate::swift_ui::text_field(&self.view)
            }
        };
        let Some(field) = field else {
            return;
        };
        window.makeFirstResponder(Some(&field));
        select_all_text(&field);
    }

    /// Whether `control` is the bar's field.
    pub(crate) fn is_field(&self, control: &NSControl) -> bool {
        match &self.content {
            Content::AppKit(controls) => is_same_object(&*controls.field, control),
            // Swift makes the field itself; it is the only control under the bar that takes text.
            Content::Swift { .. } => control.isDescendantOf(&self.view),
        }
    }

    pub(crate) fn refresh_theme(&self) {
        if let Content::AppKit(controls) = &self.content {
            controls.glass.refresh_theme();
        }
    }

    /// Shows the count and the Match Case state. When nothing matched, `not_found` is what the
    /// Swift bar shows for it.
    pub(crate) fn show(&self, count: &str, not_found: Option<String>, case_sensitive: bool) {
        match &self.content {
            Content::AppKit(controls) => {
                controls.count.setStringValue(&NSString::from_str(count));
                set_case_sensitive(&controls.case_sensitive, case_sensitive);
            }
            Content::Swift {
                swift,
                query,
                revision,
            } => {
                let snapshot = FindBarSnapshot {
                    query: query.borrow().clone(),
                    revision: revision.get(),
                    count: not_found.unwrap_or_else(|| count.to_owned()),
                    case_sensitive,
                };
                swift.update(&snapshot);
            }
        }
    }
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
        view,
        content: Content::AppKit(Box::new(Controls {
            glass,
            field,
            count,
            case_sensitive,
        })),
    }
}

fn set_case_sensitive(button: &IconButton, on: bool) {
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
    use super::{HEIGHT, MARGIN, MIN_WIDTH, WIDTH, depth_under, fitted_width, frame, js_string};
    use crate::ui::tokens::spacing;
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    #[test]
    fn escapes_js_strings() {
        assert_eq!(js_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(js_string("日本語"), "\"日本語\"");
        assert_eq!(js_string("\u{1}"), "\"\\u0001\"");
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn a_covered_match_says_how_far_to_move() {
        let bar = rect(500.0, 550.0, 300.0, 40.0);
        assert_eq!(
            depth_under(rect(600.0, 560.0, 50.0, 20.0), bar),
            Some(30.0),
            "under the bar"
        );
        assert_eq!(
            depth_under(rect(100.0, 560.0, 50.0, 20.0), bar),
            None,
            "beside it"
        );
        assert_eq!(
            depth_under(rect(600.0, 500.0, 50.0, 20.0), bar),
            None,
            "below it"
        );
    }

    #[test]
    fn the_find_bar_goes_under_a_bar_it_would_overlap() {
        let page = rect(0.0, 0.0, 800.0, 600.0);
        let alone = frame(page, WIDTH, [None, None]);
        assert!((alone.origin.y + HEIGHT + MARGIN - 600.0).abs() < f64::EPSILON);
        let under = frame(page, WIDTH, [None, Some(rect(80.0, 500.0, 640.0, 88.0))]);
        assert!((under.origin.y + HEIGHT + spacing::SMALL - 500.0).abs() < f64::EPSILON);
        assert!((under.origin.x - alone.origin.x).abs() < f64::EPSILON);
    }

    #[test]
    fn the_find_bar_stays_beside_a_bar_that_leaves_it_room() {
        let page = rect(0.0, 0.0, 1600.0, 600.0);
        let beside = frame(page, WIDTH, [None, Some(rect(480.0, 548.0, 640.0, HEIGHT))]);
        assert!((beside.origin.y - frame(page, WIDTH, [None, None]).origin.y).abs() < f64::EPSILON);
    }

    #[test]
    fn bars_stack_under_every_bar_they_would_overlap() {
        let page = rect(0.0, 0.0, 800.0, 600.0);
        let strip = rect(0.0, 560.0, 800.0, 40.0);
        let under_strip = frame(page, WIDTH, [Some(strip), None]);
        assert!((under_strip.origin.y + HEIGHT + spacing::SMALL - 560.0).abs() < f64::EPSILON);
        let both = frame(
            page,
            WIDTH,
            [Some(strip), Some(rect(80.0, 500.0, 640.0, 56.0))],
        );
        assert!((both.origin.y + HEIGHT + spacing::SMALL - 500.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_narrow_area_narrows_the_bar_down_to_its_buttons() {
        assert!((fitted_width(1000.0) - WIDTH).abs() < f64::EPSILON);
        assert!((fitted_width(200.0) - (200.0 - MARGIN * 2.0)).abs() < f64::EPSILON);
        assert!((fitted_width(100.0) - MIN_WIDTH).abs() < f64::EPSILON);
    }
}
