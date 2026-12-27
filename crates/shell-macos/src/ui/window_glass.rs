// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The one piece of glass under everything in a browser window, and the panels that rest on it.
//!
//! The sidebar, the toolbar and the margins draw no background of their own. The panels (the new
//! tab page, the agent column, the terminal) lay a denser layer of the window color on the glass.
//! The glass's color is in `tokens::glass`.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSGlassEffectView, NSResponder,
    NSTitlePosition, NSView, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize};

use super::tokens;

/// How much of the window color a panel lays on the glass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PanelTint {
    pub(crate) active: f64,
    pub(crate) inactive: f64,
}

/// The new tab page and the agent column.
pub(crate) const PAGE_PANEL: PanelTint = PanelTint {
    active: 0.9,
    inactive: 0.87,
};

/// The terminal.
pub(crate) const TERMINAL_PANEL: PanelTint = PanelTint {
    active: 0.965,
    inactive: 0.945,
};

/// The glass's corner radius, in points. Active glass spreads what is behind it inward from its
/// nearest edge, about this deep. With smaller corners the spread changes direction at each
/// corner's bisector, which shows as a diagonal line.
const GLASS_RADIUS: f64 = 300.0;
/// How far the glass reaches past the window, in points: enough that its round corners and the
/// light on its edge stay outside a window with square corners.
const GLASS_OVERHANG: f64 = 100.0;

define_class!(
    /// Fills the window behind everything else, and leaves clicks to the window's content.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisWindowGlass"]
    #[ivars = Parts]
    pub(crate) struct WindowGlass;

    impl WindowGlass {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

pub(crate) struct Parts {
    /// Under the glass, which keeps its strength whether or not the window is active. The glass's
    /// own `tintColor` turns against the theme in an inactive window.
    color: Retained<NSBox>,
    glass: Retained<NSGlassEffectView>,
}

impl WindowGlass {
    /// Lays the glass at the back of `window`'s content.
    pub(crate) fn install(window: &NSWindow, mtm: MainThreadMarker) -> Option<Retained<Self>> {
        let root = window.contentView()?;
        let parts = Parts {
            color: color_layer(mtm),
            glass: NSGlassEffectView::new(mtm),
        };
        parts.glass.setCornerRadius(GLASS_RADIUS);
        parts.glass.setStyle(tokens::glass::STYLE);
        let this = Self::alloc(mtm).set_ivars(parts);
        // SAFETY: Calls NSView's `init`.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        fill(&this, &this.ivars().color);
        let glass = &this.ivars().glass;
        fill(&this, glass);
        let size = this.bounds().size;
        glass.setFrame(NSRect::new(
            NSPoint::new(-GLASS_OVERHANG, -GLASS_OVERHANG),
            NSSize::new(
                size.width + 2.0 * GLASS_OVERHANG,
                size.height + 2.0 * GLASS_OVERHANG,
            ),
        ));
        fill(&root, &this);
        this.set_active(true);
        // The glass shows what is behind the window only through a clear one.
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        Some(this)
    }

    /// Matches the glass to the window's active state and to Reduce Transparency.
    pub(crate) fn set_active(&self, active: bool) {
        let opaque = reduces_transparency();
        let parts = self.ivars();
        parts.glass.setHidden(opaque);
        let color = if opaque {
            tokens::glass::opaque_color()
        } else {
            tokens::glass::color(active)
        };
        parts.color.setFillColor(&color);
    }
}

/// A panel's view: the window color, translucent, with the panel's content added over it.
pub(crate) fn make_panel(tint: PanelTint, mtm: MainThreadMarker) -> Retained<NSView> {
    let panel = NSView::new(mtm);
    let color = color_layer(mtm);
    panel.addSubview(&color);
    // Autoresizing drifts when a panel's height goes to 0 and back.
    color.setTranslatesAutoresizingMaskIntoConstraints(false);
    for edge in [
        color
            .topAnchor()
            .constraintEqualToAnchor(&panel.topAnchor()),
        color
            .bottomAnchor()
            .constraintEqualToAnchor(&panel.bottomAnchor()),
        color
            .leadingAnchor()
            .constraintEqualToAnchor(&panel.leadingAnchor()),
        color
            .trailingAnchor()
            .constraintEqualToAnchor(&panel.trailingAnchor()),
    ] {
        edge.setActive(true);
    }
    set_panel_active(&panel, tint, true);
    panel
}

/// Matches a view of `make_panel` to the window's active state and to Reduce Transparency.
pub(crate) fn set_panel_active(panel: &NSView, tint: PanelTint, active: bool) {
    let alpha = if reduces_transparency() {
        1.0
    } else if active {
        tint.active
    } else {
        tint.inactive
    };
    if let Some(color) = panel
        .subviews()
        .firstObject()
        .and_then(|view| view.downcast::<NSBox>().ok())
    {
        color.setFillColor(&super::with_alpha(&tokens::color::window(), alpha));
    }
}

fn reduces_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

fn color_layer(mtm: MainThreadMarker) -> Retained<NSBox> {
    let layer = NSBox::new(mtm);
    layer.setBoxType(NSBoxType::Custom);
    layer.setTitlePosition(NSTitlePosition::NoTitle);
    layer.setBorderWidth(0.0);
    layer
}

/// Adds `view` to `parent`, always as large as it.
fn fill(parent: &NSView, view: &NSView) {
    view.setFrame(parent.bounds());
    view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    parent.addSubview(view);
}
