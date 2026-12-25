// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The responsive design bar drawn in Swift (`NOCTIS_SWIFT_UI=1`). Rust keeps the devices, the
//! limits and what each control does.

use std::cell::Cell;

use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};

use super::{Bar, Content, DEVICES, Emulation, SCALES, make_canvas};
use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{Action, ResponsiveAction, ResponsiveDevice, ResponsiveSnapshot};
use crate::ui::FlippedView;
use crate::window::{TabId, WindowController};

pub(super) struct SwiftBar {
    view: SwiftView,
    /// Counts the sizes entered, so the fields show what was made of them.
    revision: Cell<u64>,
}

impl SwiftBar {
    pub(super) fn update(&self, tab: TabId, emulation: &Emulation) {
        self.view
            .update(&snapshot(tab.raw(), self.revision.get(), emulation));
    }
}

fn snapshot(tab: u64, revision: u64, emulation: &Emulation) -> ResponsiveSnapshot {
    let mut group = 0;
    let mut family = None;
    let devices = DEVICES
        .iter()
        .map(|device| {
            if family.is_some_and(|f| f != device.family) {
                group += 1;
            }
            family = Some(device.family);
            ResponsiveDevice {
                label: device.label(),
                group,
            }
        })
        .collect();
    ResponsiveSnapshot {
        tab,
        revision,
        devices,
        custom: tr!("window-responsive-custom"),
        device: emulation.device.and_then(|i| u32::try_from(i).ok()),
        width: format!("{}", emulation.width),
        height: format!("{}", emulation.height),
        scales: SCALES.iter().map(|scale| format!("{scale}x")).collect(),
        scale: SCALES
            .iter()
            .position(|s| (*s - emulation.scale).abs() < f64::EPSILON)
            .and_then(|i| u32::try_from(i).ok())
            .unwrap_or_default(),
        mobile: emulation.mobile,
    }
}

impl WindowController {
    /// The Swift bar, or `None` to use the AppKit one.
    pub(super) fn make_swift_responsive_bar(&self) -> Option<Bar> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let tab = self.active_tab()?;
        let emulation = self.active_emulation()?;
        let controller = Weak::from_retained(&self.retain());
        let swift = crate::swift_ui::make_responsive_view(
            &snapshot(tab.raw(), 0, &emulation),
            move |action| {
                if let (Some(controller), Action::Responsive { tab, action }) =
                    (controller.load(), action)
                {
                    controller.perform_responsive(tab, action);
                }
            },
        )?;
        let mtm = self.mtm();
        // SAFETY: FlippedView subclasses NSView and is usable after `init`.
        let flipped: Retained<FlippedView> =
            unsafe { objc2::msg_send![FlippedView::alloc(mtm), init] };
        let view: Retained<NSView> = Retained::into_super(flipped);
        swift.view.setFrame(view.bounds());
        swift.view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.addSubview(&swift.view);
        Some(Bar {
            view,
            content: Content::Swift(SwiftBar {
                view: swift,
                revision: Cell::new(0),
            }),
            canvas: make_canvas(mtm),
        })
    }

    /// An action of the bar drawn for tab `tab`; dropped once another tab is active, so what was
    /// typed for one tab never applies to another.
    fn perform_responsive(&self, tab: u64, action: ResponsiveAction) {
        if self.active_tab().map(TabId::raw) != Some(tab) || !self.responsive_active() {
            return;
        }
        match action {
            ResponsiveAction::Device { index } => {
                if let Some(index) = usize::try_from(index).ok().filter(|i| *i < DEVICES.len()) {
                    self.update_emulation(|e| *e = Emulation::for_device(index));
                }
            }
            ResponsiveAction::Size { width, height } => {
                if let Some(Content::Swift(bar)) =
                    self.ivars().responsive_bar.get().map(|b| &b.content)
                {
                    bar.revision.set(bar.revision.get() + 1);
                }
                self.set_responsive_size(&width, &height);
            }
            ResponsiveAction::Rotate => self.responsive_rotate(),
            ResponsiveAction::Scale { index } => {
                if let Some(&scale) = usize::try_from(index).ok().and_then(|i| SCALES.get(i)) {
                    self.update_emulation(|e| e.scale = scale);
                }
            }
            ResponsiveAction::Mobile => self.responsive_toggle_mobile(),
            ResponsiveAction::Done => self.toggle_responsive_design_mode(),
        }
    }
}
