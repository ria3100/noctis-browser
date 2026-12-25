// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Liquid Glass overlay at the bottom left of the page showing the hovered link's URL.

use std::cell::RefCell;

use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::LinkStatusSnapshot;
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

/// Room Swift's text may need beyond what AppKit measures.
const SLACK: f64 = 2.0;

pub struct LinkStatus {
    pub view: Retained<NSView>,
    content: Content,
}

enum Content {
    AppKit {
        glass: FloatingGlass,
        label: Retained<NSTextField>,
    },
    /// The Swift view (`NOCTIS_SWIFT_UI=1`). It draws what fits; the cutting stays here.
    Swift {
        swift: SwiftView,
        url: RefCell<String>,
        /// Measures text; never shown.
        measure: Retained<NSTextField>,
    },
}

impl LinkStatus {
    pub fn new(mtm: MainThreadMarker) -> Self {
        if let Some(status) = Self::swift(mtm) {
            return status;
        }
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
        Self {
            view,
            content: Content::AppKit { glass, label },
        }
    }

    fn swift(mtm: MainThreadMarker) -> Option<Self> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let swift = crate::swift_ui::make_link_status_view(&LinkStatusSnapshot {
            text: String::new(),
        })?;
        swift.view.setHidden(true);
        let measure = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        measure.setFont(Some(&NSFont::systemFontOfSize(text::caption())));
        Some(Self {
            view: swift.view.clone(),
            content: Content::Swift {
                swift,
                url: RefCell::new(String::new()),
                measure,
            },
        })
    }

    pub fn set_url(&self, url: Option<&str>) {
        let Some(url) = url else {
            self.view.setHidden(true);
            return;
        };
        let shown = crate::ui::display_text(url);
        match &self.content {
            Content::AppKit { glass, label } => {
                label.setStringValue(&NSString::from_str(&shown));
                if self.view.isHidden() {
                    glass.refresh_theme();
                }
            }
            Content::Swift { url, .. } => {
                url.replace(shown.into_owned());
            }
        }
        self.view.setHidden(false);
    }

    pub fn refresh_theme(&self) {
        if let Content::AppKit { glass, .. } = &self.content {
            glass.refresh_theme();
        }
    }

    /// Places the view at the bottom left of `area`, sized to the text up to the width limit.
    pub fn layout(&self, area: NSRect) {
        let max_width = (area.size.width * MAX_WIDTH_RATIO).max(HEIGHT);
        let text_width = match &self.content {
            Content::AppKit { label, .. } => label.intrinsicContentSize().width,
            Content::Swift {
                swift,
                url,
                measure,
            } => {
                if self.view.isHidden() {
                    return;
                }
                let width = |text: &str| {
                    measure.setStringValue(&NSString::from_str(text));
                    measure.intrinsicContentSize().width + SLACK
                };
                let url = url.borrow();
                let fits = |text: &str| width(text) <= max_width - 2.0 * PADDING;
                let text = crate::window::elide_host(&url, fits).unwrap_or_else(|| url.clone());
                let needed = width(&text);
                swift.update(&LinkStatusSnapshot { text });
                needed
            }
        };
        let width = (text_width + 2.0 * PADDING).clamp(HEIGHT, max_width);
        self.view.setFrame(NSRect::new(
            NSPoint::new(area.origin.x + MARGIN, area.origin.y + MARGIN),
            NSSize::new(width, HEIGHT),
        ));
    }
}
