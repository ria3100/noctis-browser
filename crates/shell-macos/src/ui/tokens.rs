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

    /// The color under the window's glass and of the panels on it.
    pub(crate) fn window() -> Retained<NSColor> {
        NSColor::windowBackgroundColor()
    }

    /// Pages drawn by the app, and the text on a primary button.
    pub(crate) fn page() -> Retained<NSColor> {
        NSColor::textBackgroundColor()
    }

    /// Floating surfaces: menus, suggestions, popovers and panels over the window.
    pub(crate) const FLOATING: NSVisualEffectMaterial = NSVisualEffectMaterial::Menu;
}

/// The glass under everything in a browser window: its look, and its color in one place.
pub(crate) mod glass {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSColor, NSGlassEffectViewStyle};

    pub(crate) const STYLE: NSGlassEffectViewStyle = NSGlassEffectViewStyle::Regular;

    /// How much of the color is under the glass, as (light, dark) alpha: enough for the sidebar's
    /// text and the toolbar's symbols over any color behind the window (measured; see the design
    /// system's DESIGN.md).
    const ACTIVE: (f64, f64) = (0.2, 0.4);
    /// The same in an inactive window, whose glass shows more of what is behind it.
    const INACTIVE: (f64, f64) = (0.35, 0.55);
    /// Added with Increase Contrast.
    const INCREASED_CONTRAST: f64 = 0.2;

    /// The frame with Reduce Transparency, as white: apart from the pages and panels on it.
    const OPAQUE_WHITE: (f64, f64) = (0.92, 0.19);

    /// Shown instead of the glass with Reduce Transparency.
    pub(crate) fn opaque_color() -> Retained<NSColor> {
        let gray = |white| NSColor::colorWithWhite_alpha(white, 1.0);
        super::super::appearance_color(gray(OPAQUE_WHITE.0), gray(OPAQUE_WHITE.1))
    }

    pub(crate) fn color(active: bool) -> Retained<NSColor> {
        let (light, dark) = if active { ACTIVE } else { INACTIVE };
        super::super::with_alpha_by_theme(&super::color::window(), |is_dark, strong| {
            let alpha = if is_dark { dark } else { light };
            if strong {
                (alpha + INCREASED_CONTRAST).min(1.0)
            } else {
                alpha
            }
        })
    }
}

/// Fills in the text color, as (light, dark) alpha; `color` resolves them by theme and makes
/// them stronger with Increase Contrast.
pub(crate) mod fill {
    use objc2::rc::Retained;
    use objc2_app_kit::NSColor;

    /// Under the pointer, and the faint fill of cards and fields.
    pub(crate) const HOVER: (f64, f64) = (0.05, 0.09);
    /// Selected or current: the shown tab, the address bar, a pressed button.
    pub(crate) const SELECTED: (f64, f64) = (0.10, 0.18);

    pub(crate) fn color((light, dark): (f64, f64)) -> Retained<NSColor> {
        super::super::label_fill_color(light, dark)
    }
}

/// Animation durations in seconds; pass them through `ui::animation_duration` for Reduce Motion.
pub(crate) mod motion {
    /// Small moves and fades: rows sliding, highlights.
    pub(crate) const SHORT: f64 = 0.15;
    /// Showing and hiding columns and panels.
    pub(crate) const STANDARD: f64 = 0.25;
}
