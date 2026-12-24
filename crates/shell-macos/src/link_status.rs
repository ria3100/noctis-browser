// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Liquid Glass overlay at the bottom left of the page showing the hovered link's URL.

use crate::ui::FloatingGlass;
use crate::ui::tokens::{color, radius, spacing, text};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSFont, NSLineBreakMode, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// Height in points.
pub const HEIGHT: f64 = 26.0;

/// Inset from the page's bottom-left corner.
pub const MARGIN: f64 = spacing::STANDARD;

/// Maximum width as a fraction of the page width; longer URLs are cut (`elide_host`).
pub const MAX_WIDTH_RATIO: f64 = 0.6;

const PADDING: f64 = spacing::MEDIUM;

/// Capsule shape, matching the find bar.
const CORNER_RADIUS: f64 = radius::capsule(HEIGHT);

pub struct LinkStatus {
    pub glass: FloatingGlass,
    pub view: Retained<NSView>,
    label: Retained<NSTextField>,
}

impl LinkStatus {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(HEIGHT, HEIGHT));
        // Only the glass's contentView is guaranteed to render inside the glass, so the label goes there.
        let glass = FloatingGlass::new(mtm, frame, CORNER_RADIUS);
        let view = glass.view.clone();
        view.setHidden(true);
        let content = NSView::initWithFrame(NSView::alloc(mtm), frame);
        glass.glass.setContentView(Some(&content));

        let label = crate::window::HostElidingLabel::label(mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(text::caption())));
        label.setTextColor(Some(&color::secondary_text()));
        // A host that does not fit loses its start, never its registrable domain.
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        label.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(&label);
        for constraint in [
            label
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), PADDING),
            label
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -PADDING),
            label
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        Self { glass, view, label }
    }

    pub fn set_url(&self, url: Option<&str>) {
        match url {
            Some(url) => {
                self.label
                    .setStringValue(&NSString::from_str(&crate::ui::display_text(url)));
                if self.view.isHidden() {
                    self.glass.refresh_theme();
                }
                self.view.setHidden(false);
            }
            None => self.view.setHidden(true),
        }
    }

    /// Places the view at the bottom left of `area`, sized to the text up to the width limit.
    pub fn layout(&self, area: NSRect) {
        let text_width = self.label.intrinsicContentSize().width;
        let max_width = (area.size.width * MAX_WIDTH_RATIO).max(HEIGHT);
        let width = (text_width + 2.0 * PADDING).clamp(HEIGHT, max_width);
        self.view.setFrame(NSRect::new(
            NSPoint::new(area.origin.x + MARGIN, area.origin.y + MARGIN),
            NSSize::new(width, HEIGHT),
        ));
    }
}
