// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Empty view in each tab container that the docked Web Inspector resizes in place of the web
//! view, so the page can be placed freely (e.g. at a device size in responsive design mode).

use objc2::rc::Retained;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSResponder, NSView};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize};

use super::controller_for_view;

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisInspectorSlot"]
    pub(super) struct InspectorSlot;

    impl InspectorSlot {
        /// Draws nothing and lets clicks through to the views behind it.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }

        #[unsafe(method(setFrame:))]
        fn set_frame(&self, frame: NSRect) {
            let before = self.frame();
            // SAFETY: Forwards to NSView.
            let () = unsafe { msg_send![super(self), setFrame: frame] };
            self.frame_changed(before);
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let before = self.frame();
            // SAFETY: Forwards to NSView.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.frame_changed(before);
        }

        #[unsafe(method(setFrameOrigin:))]
        fn set_frame_origin(&self, origin: NSPoint) {
            let before = self.frame();
            // SAFETY: Forwards to NSView.
            let () = unsafe { msg_send![super(self), setFrameOrigin: origin] };
            self.frame_changed(before);
        }
    }
);

impl InspectorSlot {
    pub(super) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: Initializes a freshly allocated view with NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this
    }

    fn frame_changed(&self, before: NSRect) {
        if self.frame() == before {
            return;
        }
        if let (Some(host), Some(controller)) = (
            // SAFETY: Only reads the superview.
            unsafe { self.superview() },
            controller_for_view(self),
        ) {
            controller.place_page_in_host(&host);
        }
    }
}

/// The slot inside a tab container.
pub(super) fn slot_of(host: &NSView) -> Option<Retained<InspectorSlot>> {
    host.subviews()
        .iter()
        .find_map(|view| view.downcast::<InspectorSlot>().ok())
}

/// Whether `view` is a tab container's slot.
pub(super) fn is_slot(view: &NSView) -> bool {
    view.isKindOfClass(InspectorSlot::class())
}
