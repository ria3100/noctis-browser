// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Darkens the shadow WebKit draws beside the sliding page during swipe navigation.
//!
//! WebKit creates the shadow layer when a swipe begins and sets its opacity (at most 6%) every
//! frame, fading it near the end. Once the layer appears, its class is switched to a subclass that
//! scales every opacity it is given, so the fade is kept. Where the private layer name or class
//! changes, nothing happens and the default shadow remains.

use std::cell::Cell;
use std::ptr::NonNull;
use std::sync::OnceLock;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
use objc2::{msg_send, sel};
use objc2_foundation::{NSArray, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};
use objc2_web_kit::WKWebView;

/// How much darker than WebKit's shadow (6%) it is drawn.
const SHADOW_OPACITY_SCALE: f32 = 7.0;
/// WebKit's name for the shadow's layer.
const SHADOW_LAYER_NAME: &str = "Gesture Swipe Shadow Layer";
const SHADOW_SUPERCLASS: &std::ffi::CStr = c"CAGradientLayer";
const SHADOW_CLASS: &std::ffi::CStr = c"NoctisSwipeShadowLayer";
/// How deep below the web view's layer the shadow is looked for.
const LAYER_DEPTH: usize = 3;
/// After a scroll gesture begins, how often and for how long to look for the shadow.
const POLL_SECONDS: f64 = 1.0 / 60.0;
const POLL_TICKS: u32 = 90;

thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

/// Called when a scroll gesture begins over `web_view`; a swipe may start from it.
pub(crate) fn watch(web_view: &WKWebView) {
    if WATCHING.get() || shadow_class().is_none() {
        return;
    }
    WATCHING.set(true);
    let weak = Weak::from_retained(&objc2::Message::retain(web_view));
    let ticks = Cell::new(0u32);
    let block = RcBlock::new(move |timer: NonNull<NSTimer>| {
        ticks.set(ticks.get() + 1);
        let found = weak.load().is_some_and(|web_view| {
            // SAFETY: NSView's `layer` returns its CALayer or nil.
            let layer: Option<Retained<AnyObject>> = unsafe { msg_send![&*web_view, layer] };
            layer.is_some_and(|layer| darken(&layer, LAYER_DEPTH))
        });
        if found || ticks.get() >= POLL_TICKS {
            // SAFETY: The timer passed to its own block is valid during the call.
            unsafe { timer.as_ref() }.invalidate();
            WATCHING.set(false);
        }
    });
    // SAFETY: Creates a repeating timer whose block is copied; it is added to the main run loop
    // in the common modes so it also runs while the swipe is tracked.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(POLL_SECONDS, true, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
}

/// Switches the shadow layer below `layer` (a CALayer) to the darker class; whether it was found.
fn darken(layer: &AnyObject, depth: usize) -> bool {
    // SAFETY: CALayer's `sublayers` returns an NSArray of CALayers or nil.
    let sublayers: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![layer, sublayers] };
    let Some(sublayers) = sublayers else {
        return false;
    };
    for sublayer in &sublayers {
        // SAFETY: CALayer's `name` returns an NSString or nil.
        let name: Option<Retained<NSString>> = unsafe { msg_send![&*sublayer, name] };
        if name.is_some_and(|name| name.to_string() == SHADOW_LAYER_NAME) {
            let (Some(superclass), Some(class)) =
                (AnyClass::get(SHADOW_SUPERCLASS), shadow_class())
            else {
                return false;
            };
            if sublayer.class() == superclass {
                // SAFETY: `class` is a subclass of the layer's own class without instance
                // variables, overriding only `setOpacity:` with the same signature.
                unsafe { AnyObject::set_class(&sublayer, class) };
                // SAFETY: CALayer's `opacity` property is a float; set again through the override.
                unsafe {
                    let opacity: f32 = msg_send![&*sublayer, opacity];
                    let _: () = msg_send![&*sublayer, setOpacity: opacity];
                }
            }
            return true;
        }
        if depth > 0 && darken(&sublayer, depth - 1) {
            return true;
        }
    }
    false
}

/// The CAGradientLayer subclass whose `setOpacity:` scales the value, or `None` if
/// CAGradientLayer is missing.
fn shadow_class() -> Option<&'static AnyClass> {
    static CLASS: OnceLock<Option<&'static AnyClass>> = OnceLock::new();
    *CLASS.get_or_init(|| {
        let superclass = AnyClass::get(SHADOW_SUPERCLASS)?;
        AnyClass::get(SHADOW_CLASS).or_else(|| {
            let mut builder = ClassBuilder::new(SHADOW_CLASS, superclass)?;
            // SAFETY: The function matches `- (void)setOpacity:(float)`.
            unsafe {
                builder.add_method(
                    sel!(setOpacity:),
                    set_opacity as unsafe extern "C-unwind" fn(_, _, _),
                );
            }
            Some(builder.register())
        })
    })
}

unsafe extern "C-unwind" fn set_opacity(this: *mut AnyObject, _cmd: Sel, opacity: f32) {
    let Some(superclass) = AnyClass::get(SHADOW_SUPERCLASS) else {
        return;
    };
    let scaled = (opacity * SHADOW_OPACITY_SCALE).min(1.0);
    // SAFETY: `this` is the receiver, a live instance of this subclass; calls CAGradientLayer's
    // (CALayer's) `setOpacity:` on it.
    unsafe {
        let _: () = msg_send![super(&*this, superclass), setOpacity: scaled];
    }
}
