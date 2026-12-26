// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The confirmation bar drawn with AppKit views.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSFont, NSImageView, NSLayoutAttribute, NSLineBreakMode, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::layout::{CORNER_RADIUS, HEIGHT, MAX_LINES, MAX_WIDTH, Measure, SYMBOL, Second};
use crate::ui::FloatingGlass;
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::tokens::{color, spacing};
use crate::window::WindowController;

pub(super) struct Widgets {
    pub(super) glass: FloatingGlass,
    icon: Retained<NSImageView>,
    pub(super) label: Retained<NSTextField>,
    pub(super) deny: Retained<NSButton>,
    pub(super) allow: Retained<NSButton>,
}

impl Widgets {
    pub(super) fn offer(&self, second: Second) {
        self.allow.setTitle(&NSString::from_str(&second.title()));
    }

    /// The width the label got once the bar was laid out.
    pub(super) fn laid_out_text_width(&self) -> f64 {
        self.glass.view.layoutSubtreeIfNeeded();
        self.label.frame().size.width
    }
}

impl Measure for Widgets {
    fn icon_width(&self) -> f64 {
        self.icon.fittingSize().width
    }

    fn deny_width(&self) -> f64 {
        self.deny.fittingSize().width
    }

    /// Leaves the button titled `second`.
    fn second_width(&self, second: Second) -> f64 {
        self.offer(second);
        self.allow.fittingSize().width
    }

    fn text_height(&self, text: &str, width: f64) -> f64 {
        let probe =
            NSTextField::wrappingLabelWithString(&NSString::from_str(text), self.label.mtm());
        probe.setFont(self.label.font().as_deref());
        probe.cell().map_or(0.0, |cell| {
            cell.cellSizeForBounds(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(width, 1.0e6),
            ))
            .height
        })
    }
}

pub(super) fn make(mtm: MainThreadMarker, target: &WindowController) -> Widgets {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(MAX_WIDTH, HEIGHT));
    let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    glass.glass.setContentView(Some(&content));

    let icon = NSImageView::new(mtm);
    icon.setImage(crate::ui::symbol_image(SYMBOL, &tr!("window-agent-approval-title")).as_deref());
    icon.setContentTintColor(Some(&color::warning()));
    let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    label.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
    label.setUsesSingleLineMode(false);
    label.setMaximumNumberOfLines(isize::try_from(MAX_LINES).unwrap_or(isize::MAX));
    if let Some(cell) = label.cell() {
        cell.setWraps(true);
        cell.setTruncatesLastVisibleLine(true);
    }
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    // The text takes the room the buttons leave, so they stay at the trailing end.
    label.setContentHuggingPriority_forOrientation(
        1.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    let deny = ui_button(
        mtm,
        ButtonKind::Normal,
        &tr!("agent-approval-deny"),
        target,
        sel!(denyAgentApproval:),
    );
    let allow = ui_button(
        mtm,
        ButtonKind::Primary,
        "",
        target,
        sel!(allowAgentApproval:),
    );
    let views: [Retained<NSView>; 4] = [
        Retained::into_super(Retained::into_super(icon.clone())),
        Retained::into_super(Retained::into_super(label.clone())),
        Retained::into_super(Retained::into_super(deny.clone())),
        Retained::into_super(Retained::into_super(allow.clone())),
    ];
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(spacing::STANDARD);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: spacing::MEDIUM,
        bottom: 0.0,
        right: spacing::STANDARD,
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
    glass.view.setHidden(true);
    Widgets {
        glass,
        icon,
        label,
        deny,
        allow,
    }
}
