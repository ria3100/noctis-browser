// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The UI's scale of corner radii, spacing, text sizes, colors, fills and durations.
//!
//! New views pick from these steps by role. A value that has to sit outside the scale stays a
//! constant in the module that uses it, under a name that says why.

pub(crate) mod radius {
    /// Small buttons: toolbar and hover buttons.
    pub(crate) const BUTTON: f64 = 6.0;
    /// Rows: tabs, list rows, the address bar.
    pub(crate) const ROW: f64 = 8.0;
    /// Pages, panels and cards.
    pub(crate) const PANEL: f64 = 10.0;

    /// A capsule `height` tall.
    pub(crate) const fn capsule(height: f64) -> f64 {
        height / 2.0
    }
}

/// Gaps, padding and insets.
pub(crate) mod spacing {
    /// Between a label and its description, or between buttons in a cluster.
    pub(crate) const TIGHT: f64 = 2.0;
    /// Between a small accessory (a dot, a chevron, a badge) and what it belongs to.
    pub(crate) const SMALL: f64 = 4.0;
    /// Between an icon and its text, between controls and rows, and the padding of rows.
    pub(crate) const STANDARD: f64 = 8.0;
    /// The padding of panels and popovers.
    pub(crate) const MEDIUM: f64 = 12.0;
    /// Between groups of rows, and window margins.
    pub(crate) const LARGE: f64 = 16.0;
    /// Between sections.
    pub(crate) const SECTION: f64 = 24.0;
}

/// Font sizes in points.
pub(crate) mod text {
    use objc2_app_kit::NSFont;

    /// Notes, descriptions and secondary details (11pt).
    pub(crate) fn caption() -> f64 {
        NSFont::smallSystemFontSize()
    }

    /// Body text and controls (13pt).
    pub(crate) fn body() -> f64 {
        NSFont::systemFontSize()
    }

    /// Titles of sidebar rows.
    pub(crate) const SIDEBAR_ROW: f64 = 14.0;
    /// Headings of a window's or column's parts, and large search fields.
    pub(crate) const HEADING: f64 = 17.0;
    /// Titles of a page or pane.
    pub(crate) const TITLE: f64 = 22.0;
}

/// Colors by role. They are AppKit's semantic colors, so they follow the theme, the accent color
/// and Increase Contrast. Colors that belong to one app's own meaning stay where they are used.
pub(crate) mod color {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSColor, NSVisualEffectMaterial};

    /// Body text, titles, and the icon of a control under the pointer or turned on.
    pub(crate) fn text() -> Retained<NSColor> {
        NSColor::labelColor()
    }

    /// Descriptions, quiet headings and resting icons.
    pub(crate) fn secondary_text() -> Retained<NSColor> {
        NSColor::secondaryLabelColor()
    }

    /// Only what can go unread: counts, chevrons, grips.
    pub(crate) fn tertiary_text() -> Retained<NSColor> {
        NSColor::tertiaryLabelColor()
    }

    /// The window behind the sidebar and toolbar.
    pub(crate) fn window() -> Retained<NSColor> {
        NSColor::windowBackgroundColor()
    }

    /// Pages drawn by the app, and the text on a primary button.
    pub(crate) fn page() -> Retained<NSColor> {
        NSColor::textBackgroundColor()
    }

    /// Floating surfaces: menus, suggestions, popovers and panels over the window.
    pub(crate) const FLOATING: NSVisualEffectMaterial = NSVisualEffectMaterial::Menu;

    /// Only for a switch that is on, the focus ring and notification dots, and for the address
    /// bar's translate button while the page is translated.
    pub(crate) fn accent() -> Retained<NSColor> {
        NSColor::controlAccentColor()
    }

    /// Deleting, and errors.
    pub(crate) fn danger() -> Retained<NSColor> {
        NSColor::systemRedColor()
    }

    /// Something that needs a look or a decision.
    pub(crate) fn warning() -> Retained<NSColor> {
        NSColor::systemOrangeColor()
    }

    /// Done.
    pub(crate) fn success() -> Retained<NSColor> {
        NSColor::systemGreenColor()
    }
}

/// Fills in the text color, as (light, dark) alpha; `color` resolves them by theme and makes
/// them stronger with Increase Contrast.
pub(crate) mod fill {
    use objc2::rc::Retained;
    use objc2_app_kit::NSColor;

    /// Under the pointer, and the faint fill of cards and fields.
    pub(crate) const HOVER: (f64, f64) = (0.05, 0.09);
    /// The surface of a Settings card: just apart from the page, so the controls on it keep their
    /// own fill.
    pub(crate) const CARD: (f64, f64) = (0.025, 0.045);
    /// Selected or current: the shown tab, the address bar, a pressed button.
    pub(crate) const SELECTED: (f64, f64) = (0.10, 0.18);
    /// Borders of fields and cards, and separators, in both themes.
    pub(crate) const BORDER: f64 = 0.14;

    pub(crate) fn color((light, dark): (f64, f64)) -> Retained<NSColor> {
        super::super::label_fill_color(light, dark)
    }

    pub(crate) fn border() -> Retained<NSColor> {
        color((BORDER, BORDER))
    }
}

/// Animation durations in seconds; pass them through `ui::animation_duration` for Reduce Motion.
pub(crate) mod motion {
    /// Small moves and fades: rows sliding, highlights.
    pub(crate) const SHORT: f64 = 0.15;
    /// Showing and hiding columns and panels.
    pub(crate) const STANDARD: f64 = 0.25;
}
