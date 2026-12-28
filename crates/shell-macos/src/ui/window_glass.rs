// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The one piece of frosted glass under everything in a browser window, and the panels that rest on it.
//!
//! The sidebar, the toolbar and the margins draw no background of their own. The panels (the new
//! tab page, the agent column, the terminal) lay a denser layer of the window color on the glass.
//! The glass's color is in `tokens::glass`.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSResponder, NSTitlePosition, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectState, NSVisualEffectView, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSObject, NSPoint};

use super::tokens;

/// How much of the window color a panel lays on the glass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PanelTint {
    pub(crate) active: f64,
    pub(crate) inactive: f64,
}

/// The new tab page and the agent column. With the layer on the glass, 15% of what is behind the
/// window shows through, and 25% while it is inactive.
pub(crate) const PAGE_PANEL: PanelTint = PanelTint {
    active: 0.75,
    inactive: 0.667,
};

/// The terminal, dark in both themes: denser, so that it stays dark on a light frame.
pub(crate) const TERMINAL_PANEL: PanelTint = PanelTint {
    active: 0.965,
    inactive: 0.945,
};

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
    /// Not Liquid Glass, which in an active window spreads the colors around the window far inward:
    /// those of the menu bar, over the toolbar and the sidebar.
    glass: Retained<NSVisualEffectView>,
    /// On the glass, which hides what is under it.
    color: Retained<NSBox>,
}

impl WindowGlass {
    /// Lays the glass at the back of `window`'s content.
    pub(crate) fn install(window: &NSWindow, mtm: MainThreadMarker) -> Option<Retained<Self>> {
        let root = window.contentView()?;
        let glass = NSVisualEffectView::new(mtm);
        glass.setMaterial(tokens::glass::MATERIAL);
        glass.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        // By itself it turns opaque in an inactive window, in light almost as white as a page.
        glass.setState(NSVisualEffectState::Active);
        let this = Self::alloc(mtm).set_ivars(Parts {
            glass,
            color: color_layer(mtm),
        });
        // SAFETY: Calls NSView's `init`.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        fill(&this, &this.ivars().glass);
        fill(&this, &this.ivars().color);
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
