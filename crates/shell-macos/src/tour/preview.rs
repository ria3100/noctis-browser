// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A small browser window drawn with views on the appearance step, following the choices there:
//! theme, space color, search engine, ad blocking and cookie consent rejection.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility, NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSApplication, NSBox, NSColor, NSFont, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::pages::{filled_box, flipped_view};
use crate::space::ColorStyle as _;
use crate::window::Theme;

/// Inset of the sidebar and page panels from the window edge, and their corner radius.
const INSET: f64 = 6.0;
const PANEL_RADIUS: f64 = 7.0;
const WINDOW_RADIUS: f64 = 10.0;

const SIDEBAR_WIDTH: f64 = 84.0;
const SIDEBAR_TINT_ALPHA: f64 = 0.15;

/// Window buttons: diameter, spacing, and position.
const LIGHT_SIZE: f64 = 8.0;
const LIGHT_SPACING: f64 = 5.0;
const LIGHT_TOP: f64 = 13.0;

/// Tab rows in the sidebar.
const TAB_TOP: f64 = 52.0;
const TAB_HEIGHT: f64 = 14.0;
const TAB_STEP: f64 = 22.0;
const TAB_COUNT: usize = 5;
const TAB_ALPHA: f64 = 0.10;
const ACTIVE_TAB_ALPHA: f64 = 0.35;

/// Space icon above the tabs.
const SPACE_DOT_SIZE: f64 = 10.0;
const SPACE_DOT_TOP: f64 = 32.0;

const ADDRESS_HEIGHT: f64 = 20.0;
const ADDRESS_ALPHA: f64 = 0.08;
const SMALL_FONT_SIZE: f64 = 9.0;

/// Page text lines: height, spacing and widths (fractions of the page width).
const LINE_HEIGHT: f64 = 6.0;
const LINE_STEP: f64 = 12.0;
const LINE_WIDTHS: [f64; 6] = [0.55, 0.9, 0.82, 0.88, 0.6, 0.75];
const LINE_ALPHA: f64 = 0.12;

const AD_SIZE: NSSize = NSSize::new(96.0, 44.0);
const AD_ALPHA: f64 = 0.35;
const COOKIE_HEIGHT: f64 = 22.0;
const COOKIE_ALPHA: f64 = 0.18;

pub(crate) struct Preview {
    pub(crate) root: Retained<NSView>,
    sidebar: Retained<NSBox>,
    active_tab: Retained<NSBox>,
    space_dot: Retained<NSBox>,
    search: Retained<NSTextField>,
    ad: Retained<NSBox>,
    cookie: Retained<NSBox>,
}

fn small_label(mtm: MainThreadMarker, text: &str, frame: NSRect) -> Retained<NSTextField> {
    let field = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    field.setFont(Some(&NSFont::systemFontOfSize(SMALL_FONT_SIZE)));
    field.setTextColor(Some(&NSColor::secondaryLabelColor()));
    field.setFrame(frame);
    field
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

impl Preview {
    #[expect(clippy::too_many_lines, reason = "one flat drawing of the window")]
    pub(crate) fn new(mtm: MainThreadMarker, size: NSSize) -> Self {
        let root = flipped_view(mtm, rect(0.0, 0.0, size.width, size.height));
        let background = filled_box(
            mtm,
            rect(0.0, 0.0, size.width, size.height),
            WINDOW_RADIUS,
            &NSColor::windowBackgroundColor(),
        );
        background.setBorderWidth(1.0);
        background.setBorderColor(&NSColor::separatorColor());
        root.addSubview(&background);

        let sidebar = filled_box(
            mtm,
            rect(INSET, INSET, SIDEBAR_WIDTH, size.height - INSET * 2.0),
            PANEL_RADIUS,
            &NSColor::clearColor(),
        );
        root.addSubview(&sidebar);
        for index in 0..3 {
            let x = INSET * 2.0 + f64::from(index) * (LIGHT_SIZE + LIGHT_SPACING);
            root.addSubview(&filled_box(
                mtm,
                rect(x, LIGHT_TOP, LIGHT_SIZE, LIGHT_SIZE),
                LIGHT_SIZE / 2.0,
                &NSColor::tertiaryLabelColor(),
            ));
        }
        let space_dot = filled_box(
            mtm,
            rect(INSET * 2.0, SPACE_DOT_TOP, SPACE_DOT_SIZE, SPACE_DOT_SIZE),
            SPACE_DOT_SIZE / 2.0,
            &NSColor::clearColor(),
        );
        root.addSubview(&space_dot);
        let tab_width = SIDEBAR_WIDTH - INSET * 2.0;
        let mut active_tab = None;
        for index in 0..TAB_COUNT {
            #[expect(clippy::cast_precision_loss, reason = "a handful of rows")]
            let y = TAB_TOP + index as f64 * TAB_STEP;
            let tab = filled_box(
                mtm,
                rect(INSET * 2.0, y, tab_width, TAB_HEIGHT),
                TAB_HEIGHT / 3.0,
                &NSColor::labelColor().colorWithAlphaComponent(TAB_ALPHA),
            );
            root.addSubview(&tab);
            if index == 0 {
                active_tab = Some(tab);
            }
        }
        let active_tab = active_tab.expect("TAB_COUNT is not zero");

        let content_x = INSET * 2.0 + SIDEBAR_WIDTH;
        let content_width = size.width - content_x - INSET;
        root.addSubview(&filled_box(
            mtm,
            rect(content_x, INSET + 2.0, content_width, ADDRESS_HEIGHT),
            ADDRESS_HEIGHT / 3.0,
            &NSColor::labelColor().colorWithAlphaComponent(ADDRESS_ALPHA),
        ));
        let search = small_label(
            mtm,
            "",
            rect(
                content_x + 8.0,
                INSET + 5.0,
                content_width - 16.0,
                ADDRESS_HEIGHT - 6.0,
            ),
        );
        root.addSubview(&search);

        let page_y = INSET * 2.0 + ADDRESS_HEIGHT + 4.0;
        let page_height = size.height - page_y - INSET;
        root.addSubview(&filled_box(
            mtm,
            rect(content_x, page_y, content_width, page_height),
            PANEL_RADIUS,
            &NSColor::textBackgroundColor(),
        ));
        let text_x = content_x + 12.0;
        let text_width = content_width - 24.0;
        for (index, fraction) in LINE_WIDTHS.iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "a handful of lines")]
            let y = page_y + 14.0 + index as f64 * LINE_STEP;
            root.addSubview(&filled_box(
                mtm,
                rect(text_x, y, text_width * fraction, LINE_HEIGHT),
                LINE_HEIGHT / 2.0,
                &NSColor::labelColor().colorWithAlphaComponent(LINE_ALPHA),
            ));
        }
        let ad_y = page_y + 14.0 + LINE_STEP * 6.0 + 4.0;
        let ad = filled_box(
            mtm,
            rect(text_x, ad_y, AD_SIZE.width, AD_SIZE.height),
            4.0,
            &NSColor::systemOrangeColor().colorWithAlphaComponent(AD_ALPHA),
        );
        if let Some(inner) = ad.contentView() {
            let text = small_label(
                mtm,
                &tr!("tour-preview-ad"),
                rect(6.0, 4.0, AD_SIZE.width - 12.0, 14.0),
            );
            inner.addSubview(&text);
        }
        root.addSubview(&ad);
        let cookie = filled_box(
            mtm,
            rect(
                content_x + 4.0,
                page_y + page_height - COOKIE_HEIGHT - 4.0,
                content_width - 8.0,
                COOKIE_HEIGHT,
            ),
            5.0,
            &NSColor::labelColor().colorWithAlphaComponent(COOKIE_ALPHA),
        );
        if let Some(inner) = cookie.contentView() {
            let text = small_label(
                mtm,
                &tr!("tour-preview-cookie"),
                rect(8.0, 4.0, content_width - 24.0, 14.0),
            );
            inner.addSubview(&text);
        }
        root.addSubview(&cookie);

        root.setAccessibilityElement(true);
        // SAFETY: Reads an AppKit-defined constant.
        root.setAccessibilityRole(Some(unsafe { objc2_app_kit::NSAccessibilityImageRole }));
        root.setAccessibilityLabel(Some(&NSString::from_str(&tr!("tour-preview"))));
        Self {
            root: Retained::into_super(root),
            sidebar,
            active_tab,
            space_dot,
            search,
            ad,
            cookie,
        }
    }

    /// Redraws from the current settings.
    pub(crate) fn refresh(&self, mtm: MainThreadMarker) {
        // SAFETY: Reads AppKit-defined constants.
        let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let appearance = match Theme::load() {
            Theme::Light => NSAppearance::appearanceNamed(aqua),
            Theme::Dark => NSAppearance::appearanceNamed(dark),
            // The tour window is always dark, so follow the app (the system) instead.
            Theme::System => Some(NSApplication::sharedApplication(mtm).effectiveAppearance()),
        };
        self.root.setAppearance(appearance.as_deref());
        let color = crate::space::get(&crate::space::first_id())
            .map_or_else(NSColor::systemBlueColor, |s| s.color.color());
        self.sidebar
            .setFillColor(&color.colorWithAlphaComponent(SIDEBAR_TINT_ALPHA));
        self.active_tab
            .setFillColor(&color.colorWithAlphaComponent(ACTIVE_TAB_ALPHA));
        self.space_dot.setFillColor(&color);
        let engine = crate::window::search_engine();
        self.search.setStringValue(&NSString::from_str(&tr!(
            "tour-preview-search",
            engine = engine.name()
        )));
        self.ad.setHidden(crate::content_blocker::enabled());
        self.cookie
            .setHidden(crate::window::cookie_consent::enabled());
        self.root.setNeedsDisplay(true);
    }
}
