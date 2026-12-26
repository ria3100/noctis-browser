// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Overlay at the bottom left of the page showing the hovered link's URL.

use std::cell::RefCell;

use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::LinkStatusSnapshot;
use crate::ui::tokens::{spacing, text};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSFont, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// Height in points.
pub const HEIGHT: f64 = 26.0;

/// Inset from the page's bottom-left corner.
pub const MARGIN: f64 = spacing::STANDARD;

/// Maximum width as a fraction of the page width; longer URLs are cut (`elide_host`).
pub const MAX_WIDTH_RATIO: f64 = 0.6;

const PADDING: f64 = spacing::MEDIUM;

/// Room Swift's text may need beyond what AppKit measures.
const SLACK: f64 = 2.0;

pub struct LinkStatus {
    pub view: Retained<NSView>,
    /// Draws what fits; the cutting stays here.
    swift: SwiftView,
    url: RefCell<String>,
    /// Measures text; never shown.
    measure: Retained<NSTextField>,
}

impl LinkStatus {
    pub fn new(mtm: MainThreadMarker) -> Option<Self> {
        let swift = crate::swift_ui::make_link_status_view(&LinkStatusSnapshot {
            text: String::new(),
        })?;
        swift.view.setHidden(true);
        let measure = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        measure.setFont(Some(&NSFont::systemFontOfSize(text::caption())));
        Some(Self {
            view: swift.view.clone(),
            swift,
            url: RefCell::new(String::new()),
            measure,
        })
    }

    pub fn set_url(&self, url: Option<&str>) {
        let Some(url) = url else {
            self.view.setHidden(true);
            return;
        };
        self.url.replace(crate::ui::display_text(url).into_owned());
        self.view.setHidden(false);
    }

    /// Places the view at the bottom left of `area`, sized to the text up to the width limit.
    pub fn layout(&self, area: NSRect) {
        let max_width = (area.size.width * MAX_WIDTH_RATIO).max(HEIGHT);
        if self.view.isHidden() {
            return;
        }
        let width = |text: &str| {
            self.measure.setStringValue(&NSString::from_str(text));
            self.measure.intrinsicContentSize().width + SLACK
        };
        let url = self.url.borrow();
        let fits = |text: &str| width(text) <= max_width - 2.0 * PADDING;
        let text = crate::window::elide_host(&url, fits).unwrap_or_else(|| url.clone());
        let text_width = width(&text);
        self.swift.update(&LinkStatusSnapshot { text });
        let width = (text_width + 2.0 * PADDING).clamp(HEIGHT, max_width);
        self.view.setFrame(NSRect::new(
            NSPoint::new(area.origin.x + MARGIN, area.origin.y + MARGIN),
            NSSize::new(width, HEIGHT),
        ));
    }
}
