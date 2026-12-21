// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Single-line title that runs to its trailing edge and fades out there instead of ending in an
//! ellipsis. The fade can be moved in from the edge to clear controls drawn over the title, and a
//! title too long to show can scroll from right to left (the marquee) to reveal the rest.
//!
//! The text is a CATextLayer rather than a text field: views only draw the part inside their
//! ancestors, and the marquee moves the hidden part into view.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;

use block2::RcBlock;
use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAppearanceCustomization, NSColor, NSFont, NSFontAttributeName, NSResponder, NSView,
    NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSCopying, NSDictionary, NSNumber, NSObject, NSPoint, NSRect, NSSize, NSString,
};

/// A `CGColorRef`, typed so that messages returning one pass the runtime's encoding check.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct CGColorRef(*const c_void);

// SAFETY: A pointer to the opaque `CGColor` struct, which is what `CGColorRef` is.
unsafe impl Encode for CGColorRef {
    const ENCODING: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
}

/// Width over which the text fades out at the trailing edge.
const FADE_WIDTH: f64 = 20.0;
/// Width of the leading fade while the marquee scrolls the text past the leading edge.
const LEADING_FADE_WIDTH: f64 = 8.0;
/// Marquee speed, and how long it holds still before scrolling and at the end.
const MARQUEE_POINTS_PER_SECOND: f64 = 40.0;
const MARQUEE_START_PAUSE: f64 = 0.6;
const MARQUEE_END_PAUSE: f64 = 1.2;
/// How long the text takes to return to the start before the marquee repeats.
const MARQUEE_RETURN: f64 = 0.25;
const MARQUEE_KEY: &str = "noctisMarquee";
/// How long the leading fade takes to appear once the text starts to scroll.
const MARQUEE_LEADING_FADE_IN: f64 = 0.2;

pub(crate) struct Ivars {
    /// The CATextLayer showing the title.
    text_layer: OnceCell<Retained<AnyObject>>,
    text: RefCell<Retained<NSString>>,
    font: RefCell<Retained<NSFont>>,
    /// Distance from the trailing edge at which the text is fully faded.
    clear_inset: Cell<f64>,
    marquee_wanted: Cell<bool>,
    /// Distance the running marquee scrolls; 0 when it is not running.
    marquee_distance: Cell<f64>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFadingTitle"]
    #[ivars = Ivars]
    pub(crate) struct FadingTitle;

    impl FadingTitle {
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: Calls NSView's implementation with the received size.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.relayout();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn view_did_change_effective_appearance(&self) {
            // SAFETY: Calls NSView's implementation (no arguments).
            let () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.update_text_style();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn view_did_change_backing_properties(&self) {
            // SAFETY: Calls NSView's implementation (no arguments).
            let () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.update_text_style();
        }
    }
);

impl FadingTitle {
    pub(crate) fn new(mtm: MainThreadMarker) -> Option<Retained<Self>> {
        let class = AnyClass::get(c"CATextLayer")?;
        let this = Self::alloc(mtm).set_ivars(Ivars {
            text_layer: OnceCell::new(),
            text: RefCell::new(NSString::new()),
            font: RefCell::new(NSFont::systemFontOfSize(NSFont::systemFontSize())),
            clear_inset: Cell::new(0.0),
            marquee_wanted: Cell::new(false),
            marquee_distance: Cell::new(0.0),
        });
        // SAFETY: NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setWantsLayer(true);
        let layer = this.layer()?;
        // SAFETY: `+[CALayer layer]` returns a new CATextLayer; the setters take a CGPoint and
        // BOOL, and addSublayer: a CALayer. The view's layer clips its sublayers.
        let text_layer: Retained<AnyObject> = unsafe {
            let text_layer: Retained<AnyObject> = msg_send![class, layer];
            let () = msg_send![&*text_layer, setAnchorPoint: NSPoint::new(0.0, 0.0)];
            let () = msg_send![&*layer, setMasksToBounds: true];
            let () = msg_send![&*layer, addSublayer: &*text_layer];
            text_layer
        };
        let _ = this.ivars().text_layer.set(text_layer);
        this.update_text_style();
        Some(this)
    }

    fn text_layer(&self) -> &AnyObject {
        self.ivars().text_layer.get().expect("set in new")
    }

    pub(crate) fn set_font(&self, font: &NSFont) {
        *self.ivars().font.borrow_mut() = font.retain();
        self.update_text_style();
    }

    pub(crate) fn set_text(&self, text: &NSString) {
        if self.ivars().text.borrow().isEqualToString(text) {
            return;
        }
        *self.ivars().text.borrow_mut() = text.copy();
        // SAFETY: CATextLayer's `string` accepts an NSString; implicit animations are off
        // while setting it.
        Self::without_animation(|| unsafe {
            let () = msg_send![self.text_layer(), setString: text];
        });
        self.relayout();
    }

    /// Fades the text out `inset` points before the trailing edge.
    pub(crate) fn set_clear_inset(&self, inset: f64) {
        if (self.ivars().clear_inset.get() - inset).abs() > f64::EPSILON {
            self.ivars().clear_inset.set(inset);
            self.relayout();
        }
    }

    /// Scrolls a title that does not fit, while `on`.
    pub(crate) fn set_marquee(&self, on: bool) {
        if self.ivars().marquee_wanted.replace(on) != on {
            self.refresh_marquee();
        }
    }

    /// Font, color (resolved for the view's appearance) and scale of the text layer.
    fn update_text_style(&self) {
        let font = self.ivars().font.borrow().clone();
        let color: RefCell<Option<Retained<AnyObject>>> = RefCell::new(None);
        let resolve = RcBlock::new(|| {
            // SAFETY: NSColor's CGColor returns a CGColorRef, a CF object usable as an id; it
            // is retained before the color goes away.
            *color.borrow_mut() = unsafe {
                let cg: CGColorRef = msg_send![&*NSColor::labelColor(), CGColor];
                Retained::retain(cg.0.cast_mut().cast::<AnyObject>())
            };
        });
        self.effectiveAppearance()
            .performAsCurrentDrawingAppearance(&resolve);
        let scale = self.window().map_or(2.0, |w| w.backingScaleFactor());
        // SAFETY: CATextLayer's font is a CFTypeRef and accepts an NSFont (toll-free CTFont), fontSize is a CGFloat, foregroundColor
        // a CGColorRef (retained by the layer), contentsScale a CGFloat.
        Self::without_animation(|| unsafe {
            let layer = self.text_layer();
            let () =
                msg_send![layer, setFont: std::ptr::from_ref::<NSFont>(&font).cast::<c_void>()];
            let () = msg_send![layer, setFontSize: font.pointSize()];
            if let Some(color) = color.borrow().as_deref() {
                let cg = CGColorRef(std::ptr::from_ref(color).cast());
                let () = msg_send![layer, setForegroundColor: cg];
            }
            let () = msg_send![layer, setContentsScale: scale];
        });
        self.relayout();
    }

    fn text_size(&self) -> NSSize {
        let font = self.ivars().font.borrow().clone();
        // SAFETY: Reads an immutable AppKit constant.
        let key = unsafe { NSFontAttributeName };
        let attributes = NSDictionary::from_slices(&[key], &[&*font as &AnyObject]);
        // SAFETY: NSString's sizeWithAttributes: takes an attribute dictionary, returns NSSize.
        let size: NSSize =
            unsafe { msg_send![&*self.ivars().text.borrow(), sizeWithAttributes: &*attributes] };
        NSSize::new(size.width.ceil(), size.height.ceil())
    }

    /// Places the text layer at the leading edge, centered vertically, and updates the fade and
    /// the marquee.
    fn relayout(&self) {
        let bounds = self.bounds();
        let size = self.text_size();
        let frame = NSRect::new(
            NSPoint::new(0.0, ((bounds.size.height - size.height) / 2.0).round()),
            size,
        );
        // SAFETY: CALayer's setFrame: takes a CGRect.
        Self::without_animation(|| unsafe {
            let () = msg_send![self.text_layer(), setFrame: frame];
        });
        self.ivars().marquee_distance.set(-1.0);
        self.refresh_marquee();
    }

    /// How far the text must move left for its end to clear the fade; 0 if it fits.
    fn overflow(&self) -> f64 {
        let visible = self.bounds().size.width - self.ivars().clear_inset.get() - FADE_WIDTH / 2.0;
        (self.text_size().width - visible).max(0.0)
    }

    fn refresh_marquee(&self) {
        let distance = if self.ivars().marquee_wanted.get()
            && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        {
            self.overflow()
        } else {
            0.0
        };
        if (self.ivars().marquee_distance.get() - distance).abs() < 0.5 {
            return;
        }
        self.ivars().marquee_distance.set(distance);
        self.update_mask();
        let key = NSString::from_str(MARQUEE_KEY);
        // SAFETY: The view's layer's `mask` returns a CALayer or nil.
        let mask: Option<Retained<AnyObject>> = self
            .layer()
            .and_then(|layer| unsafe { msg_send![&*layer, mask] });
        // SAFETY: CALayer's removeAnimationForKey: takes an NSString.
        unsafe {
            let () = msg_send![self.text_layer(), removeAnimationForKey: &*key];
            if let Some(mask) = &mask {
                let () = msg_send![&**mask, removeAnimationForKey: &*key];
            }
        }
        if distance <= 0.0 {
            return;
        }
        let Some(class) = AnyClass::get(c"CAKeyframeAnimation") else {
            return;
        };
        let scroll = distance / MARQUEE_POINTS_PER_SECOND;
        let total = MARQUEE_START_PAUSE + scroll + MARQUEE_END_PAUSE + MARQUEE_RETURN;
        let times = [
            0.0,
            MARQUEE_START_PAUSE,
            MARQUEE_START_PAUSE + scroll,
            MARQUEE_START_PAUSE + scroll + MARQUEE_END_PAUSE,
            total,
        ]
        .map(|t| NSNumber::new_f64(t / total));
        let values = [0.0, 0.0, -distance, -distance, 0.0].map(NSNumber::new_f64);
        let path = NSString::from_str("transform.translation.x");
        // SAFETY: CAKeyframeAnimation's `animationWithKeyPath:` returns an animation; its
        // `values` / `keyTimes` take NSArrays of NSNumbers, `duration` and `repeatCount` are
        // CFTimeInterval and float, and CALayer's addAnimation:forKey: copies it.
        unsafe {
            let animation: Retained<AnyObject> = msg_send![class, animationWithKeyPath: &*path];
            let () = msg_send![&*animation, setValues: &*NSArray::from_retained_slice(&values)];
            let () = msg_send![&*animation, setKeyTimes: &*NSArray::from_retained_slice(&times)];
            let () = msg_send![&*animation, setDuration: total];
            let () = msg_send![&*animation, setRepeatCount: f32::INFINITY];
            let () = msg_send![self.text_layer(), addAnimation: &*animation, forKey: &*key];
        }
        // The leading edge fades only while the text is scrolled away from it.
        let Some(mask) = mask else {
            return;
        };
        let fade_in = MARQUEE_LEADING_FADE_IN.min(scroll);
        let times = [
            0.0,
            MARQUEE_START_PAUSE,
            MARQUEE_START_PAUSE + fade_in,
            MARQUEE_START_PAUSE + scroll + MARQUEE_END_PAUSE,
            total,
        ]
        .map(|t| NSNumber::new_f64(t / total));
        let (plain, faded) = (self.mask_locations(false), self.mask_locations(true));
        let values = NSArray::from_retained_slice(&[
            plain.clone(),
            plain.clone(),
            faded.clone(),
            faded,
            plain,
        ]);
        let path = NSString::from_str("locations");
        // SAFETY: As above, animating CAGradientLayer's `locations` (NSArrays of NSNumbers)
        // with the same duration, so the fade follows the text.
        unsafe {
            let animation: Retained<AnyObject> = msg_send![class, animationWithKeyPath: &*path];
            let () = msg_send![&*animation, setValues: &*values];
            let () = msg_send![&*animation, setKeyTimes: &*NSArray::from_retained_slice(&times)];
            let () = msg_send![&*animation, setDuration: total];
            let () = msg_send![&*animation, setRepeatCount: f32::INFINITY];
            let () = msg_send![&*mask, addAnimation: &*animation, forKey: &*key];
        }
    }

    /// Gradient stops of the mask, with or without the leading fade shown while scrolled.
    fn mask_locations(&self, leading_fade: bool) -> Retained<NSArray<NSNumber>> {
        let width = self.bounds().size.width.max(1.0);
        let inset = self.ivars().clear_inset.get();
        let leading = if leading_fade {
            LEADING_FADE_WIDTH / width
        } else {
            0.0
        };
        let clear = ((width - inset) / width).clamp(leading, 1.0);
        let opaque = ((width - inset - FADE_WIDTH) / width).clamp(leading, clear);
        NSArray::from_retained_slice(&[0.0, leading, opaque, clear, 1.0].map(NSNumber::new_f64))
    }

    fn update_mask(&self) {
        let Some(layer) = self.layer() else {
            return;
        };
        let width = self.bounds().size.width;
        if width <= 0.0 {
            return;
        }
        let locations = self.mask_locations(false);
        // SAFETY: CALayer and CAGradientLayer messages with their documented argument types:
        // `mask` returns a CALayer or nil, `setMask:` takes one, `colors` are CGColors (CF
        // objects usable as ids), `locations` NSNumbers, points and frames CGPoint / CGRect.
        Self::without_animation(|| unsafe {
            let mut mask: Option<Retained<AnyObject>> = msg_send![&*layer, mask];
            if mask.is_none()
                && let Some(class) = AnyClass::get(c"CAGradientLayer")
            {
                let gradient: Retained<AnyObject> = msg_send![class, layer];
                let opaque: CGColorRef = msg_send![&*NSColor::blackColor(), CGColor];
                let clear: CGColorRef = msg_send![&*NSColor::clearColor(), CGColor];
                let colors = [clear, opaque, opaque, clear, clear]
                    .map(|color| Retained::retain(color.0.cast_mut().cast::<AnyObject>()));
                if let [Some(a), Some(b), Some(c), Some(d), Some(e)] = colors {
                    let colors = NSArray::from_retained_slice(&[a, b, c, d, e]);
                    let () = msg_send![&*gradient, setColors: &*colors];
                }
                let () = msg_send![&*gradient, setStartPoint: NSPoint::new(0.0, 0.5)];
                let () = msg_send![&*gradient, setEndPoint: NSPoint::new(1.0, 0.5)];
                let () = msg_send![&*layer, setMask: &*gradient];
                mask = Some(gradient);
            }
            if let Some(mask) = mask {
                let () = msg_send![&*mask, setLocations: &*locations];
                let () = msg_send![&*mask, setFrame: self.bounds()];
            }
        });
    }

    /// Runs `f` with Core Animation's implicit animations off, so layer changes apply at once.
    fn without_animation(f: impl FnOnce()) {
        let Some(transaction) = AnyClass::get(c"CATransaction") else {
            f();
            return;
        };
        // SAFETY: CATransaction's class methods `begin`, `setDisableActions:` (BOOL) and
        // `commit`, called in pairs on the main thread.
        unsafe {
            let () = msg_send![transaction, begin];
            let () = msg_send![transaction, setDisableActions: true];
        }
        f();
        // SAFETY: Ends the transaction begun above.
        let () = unsafe { msg_send![transaction, commit] };
    }
}
