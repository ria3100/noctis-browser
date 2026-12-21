// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Single-line label that runs to its trailing edge and fades out there instead of ending in an
//! ellipsis. The fade can be moved in from the edge to clear controls drawn over the label.

use std::cell::Cell;
use std::ffi::c_void;

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSColor, NSControl, NSLineBreakMode, NSResponder, NSTextField, NSView};
use objc2_foundation::{NSArray, NSNumber, NSObject, NSPoint, NSRect, NSSize};

/// A `CGColorRef`, typed so that messages returning one pass the runtime's encoding check.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct CGColorRef(*const c_void);

// SAFETY: A pointer to the opaque `CGColor` struct, which is what `CGColorRef` is.
unsafe impl Encode for CGColorRef {
    const ENCODING: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}

/// Width over which the text fades out.
const FADE_WIDTH: f64 = 20.0;

#[derive(Default)]
pub(crate) struct Ivars {
    /// Distance from the trailing edge at which the text is fully faded.
    clear_inset: Cell<f64>,
}

define_class!(
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFadingTitle"]
    #[ivars = Ivars]
    pub(crate) struct FadingTitle;

    impl FadingTitle {
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: Calls NSTextField's implementation with the received size.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.update_mask();
        }
    }
);

impl FadingTitle {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: NSTextField's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setEditable(false);
        this.setSelectable(false);
        this.setBezeled(false);
        this.setDrawsBackground(false);
        this.setLineBreakMode(NSLineBreakMode::ByClipping);
        this.setWantsLayer(true);
        this
    }

    /// Fades the text out `inset` points before the trailing edge.
    pub(crate) fn set_clear_inset(&self, inset: f64) {
        if (self.ivars().clear_inset.get() - inset).abs() > f64::EPSILON {
            self.ivars().clear_inset.set(inset);
            self.update_mask();
        }
    }

    fn update_mask(&self) {
        let Some(layer) = self.layer() else {
            return;
        };
        let width = self.bounds().size.width;
        if width <= 0.0 {
            return;
        }
        let clear = ((width - self.ivars().clear_inset.get()) / width).clamp(0.0, 1.0);
        let opaque =
            ((width - self.ivars().clear_inset.get() - FADE_WIDTH) / width).clamp(0.0, clear);
        let locations = NSArray::from_retained_slice(&[
            NSNumber::new_f64(0.0),
            NSNumber::new_f64(opaque),
            NSNumber::new_f64(clear),
            NSNumber::new_f64(1.0),
        ]);
        // SAFETY: CALayer and CAGradientLayer messages with their documented argument types:
        // `mask` returns a CALayer or nil, `setMask:` takes one, `colors` are CGColors (CF
        // objects usable as ids), `locations` NSNumbers, points and frames CGPoint / CGRect.
        // Implicit animations are turned off with CATransaction so the fade follows resizing.
        unsafe {
            let Some(transaction) = AnyClass::get(c"CATransaction") else {
                return;
            };
            let _: () = msg_send![transaction, begin];
            let _: () = msg_send![transaction, setDisableActions: true];
            let mut mask: Option<Retained<AnyObject>> = msg_send![&*layer, mask];
            if mask.is_none()
                && let Some(class) = AnyClass::get(c"CAGradientLayer")
            {
                let gradient: Retained<AnyObject> = msg_send![class, layer];
                let opaque: CGColorRef = msg_send![&*NSColor::blackColor(), CGColor];
                let clear: CGColorRef = msg_send![&*NSColor::clearColor(), CGColor];
                let colors = [opaque, opaque, clear, clear]
                    .map(|color| Retained::retain(color.0.cast_mut().cast::<AnyObject>()));
                if let [Some(a), Some(b), Some(c), Some(d)] = colors {
                    let colors = NSArray::from_retained_slice(&[a, b, c, d]);
                    let _: () = msg_send![&*gradient, setColors: &*colors];
                }
                let _: () = msg_send![&*gradient, setStartPoint: NSPoint::new(0.0, 0.5)];
                let _: () = msg_send![&*gradient, setEndPoint: NSPoint::new(1.0, 0.5)];
                let _: () = msg_send![&*layer, setMask: &*gradient];
                mask = Some(gradient);
            }
            if let Some(mask) = mask {
                let _: () = msg_send![&*mask, setLocations: &*locations];
                let _: () = msg_send![&*mask, setFrame: self.bounds()];
            }
            let _: () = msg_send![transaction, commit];
        }
    }
}
