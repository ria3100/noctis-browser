// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Agent action confirmations shown at the top of the page they concern, alongside the
//! conversation's own prompt.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSButton, NSColor, NSFont, NSImageView, NSLayoutAttribute, NSLineBreakMode, NSStackView,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use crate::agent::SessionId;
use crate::ui::FloatingGlass;

const HEIGHT: f64 = 40.0;
const MAX_WIDTH: f64 = 640.0;
/// Inset from the page's top edge and sides.
const MARGIN: f64 = 10.0;
const CORNER_RADIUS: f64 = HEIGHT / 2.0;
const SYMBOL: &str = "hand.raised.fill";

/// A confirmation waiting for an answer, for the tab the action targets.
struct Pending {
    tab: u64,
    session: SessionId,
    approval: String,
    text: String,
    /// Allowing records a site permission (no specific reason was given).
    per_site: bool,
}

thread_local! {
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct ApprovalBar {
    glass: FloatingGlass,
    label: Retained<NSTextField>,
    allow: Retained<NSButton>,
}

/// Shows a confirmation on `tab`'s page until it is answered or withdrawn.
pub(crate) fn show(tab: u64, session: SessionId, approval: &str, text: String, per_site: bool) {
    PENDING.with(|pending| {
        pending.borrow_mut().push(Pending {
            tab,
            session,
            approval: approval.to_owned(),
            text,
            per_site,
        });
    });
    refresh_all();
}

/// The tab a pending confirmation is for.
pub(crate) fn pending_tab(session: SessionId, approval: &str) -> Option<u64> {
    PENDING.with(|pending| {
        pending
            .borrow()
            .iter()
            .find(|p| p.session == session && p.approval == approval)
            .map(|p| p.tab)
    })
}

/// Removes a confirmation once answered, expired or dropped.
pub(crate) fn hide(session: SessionId, approval: &str) {
    let removed = PENDING.with(|pending| {
        let mut pending = pending.borrow_mut();
        let before = pending.len();
        pending.retain(|p| !(p.session == session && p.approval == approval));
        pending.len() != before
    });
    if removed {
        refresh_all();
    }
}

fn refresh_all() {
    for controller in super::all_controllers() {
        controller.refresh_approval_bar();
    }
}

impl WindowController {
    fn approval_bar(&self) -> &ApprovalBar {
        self.ivars().approval_bar.get_or_init(|| {
            let bar = make(self.mtm(), self);
            if let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) {
                root.addSubview(&bar.glass.view);
            }
            bar
        })
    }

    /// Shows the oldest confirmation for the active tab, if any.
    pub(crate) fn refresh_approval_bar(&self) {
        let active = self.ivars().active_tab.get().map(super::TabId::raw);
        let current = PENDING.with(|pending| {
            pending
                .borrow()
                .iter()
                .find(|p| Some(p.tab) == active)
                .map(|p| (p.text.clone(), p.per_site))
        });
        if current.is_none() && self.ivars().approval_bar.get().is_none() {
            return;
        }
        let bar = self.approval_bar();
        match current {
            Some((text, per_site)) => {
                bar.label.setStringValue(&NSString::from_str(&text));
                bar.label.setToolTip(Some(&NSString::from_str(&text)));
                bar.allow.setTitle(&NSString::from_str(&if per_site {
                    tr!("agent-approval-allow-site")
                } else {
                    tr!("agent-approval-allow-once")
                }));
                bar.glass.refresh_theme();
                bar.glass.view.setHidden(false);
                self.layout_approval_bar(self.page_area());
            }
            None => bar.glass.view.setHidden(true),
        }
    }

    pub(super) fn layout_approval_bar(&self, page: NSRect) {
        let Some(bar) = self.ivars().approval_bar.get() else {
            return;
        };
        let width = (page.size.width - MARGIN * 2.0).clamp(0.0, MAX_WIDTH);
        bar.glass.view.setFrame(NSRect::new(
            NSPoint::new(
                page.origin.x + (page.size.width - width) / 2.0,
                page.origin.y + page.size.height - HEIGHT - MARGIN,
            ),
            NSSize::new(width, HEIGHT),
        ));
    }

    pub(super) fn refresh_approval_bar_theme(&self) {
        if let Some(bar) = self.ivars().approval_bar.get() {
            bar.glass.refresh_theme();
        }
    }

    pub(super) fn answer_approval_bar(&self, allow: bool) {
        let active = self.ivars().active_tab.get().map(super::TabId::raw);
        let current = PENDING.with(|pending| {
            pending
                .borrow()
                .iter()
                .find(|p| Some(p.tab) == active)
                .map(|p| (p.session, p.approval.clone()))
        });
        if let Some((session, approval)) = current {
            crate::agent::resolve_approval(session, &approval, allow);
        }
    }
}

fn make(mtm: MainThreadMarker, target: &WindowController) -> ApprovalBar {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(MAX_WIDTH, HEIGHT));
    let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
    let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
    glass.glass.setContentView(Some(&content));

    let icon = NSImageView::new(mtm);
    icon.setImage(crate::ui::symbol_image(SYMBOL, &tr!("window-agent-approval-title")).as_deref());
    icon.setContentTintColor(Some(&NSColor::systemOrangeColor()));
    let label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        250.0,
        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
    );
    let deny = crate::cocoa::button(
        mtm,
        &tr!("agent-approval-deny"),
        target,
        sel!(denyAgentApproval:),
    );
    let allow = crate::cocoa::button(mtm, "", target, sel!(allowAgentApproval:));
    let views: [Retained<NSView>; 4] = [
        Retained::into_super(Retained::into_super(icon)),
        Retained::into_super(Retained::into_super(label.clone())),
        Retained::into_super(Retained::into_super(deny)),
        Retained::into_super(Retained::into_super(allow.clone())),
    ];
    let stack = NSStackView::stackViewWithViews(&NSArray::from_retained_slice(&views), mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(8.0);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: 14.0,
        bottom: 0.0,
        right: 8.0,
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
    ApprovalBar {
        glass,
        label,
        allow,
    }
}
