// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reports a mouse button as held while its mouse-down is being handled.
//!
//! WebKit takes the DOM `buttons` value from `+[NSEvent pressedMouseButtons]`, the current
//! hardware state, rather than from the event. When the button is already up by the time the
//! event is handled (a two-finger tap on a trackpad), pages see a press with `buttons` 0. The
//! method is replaced once with one that adds the bits set by [`while_held`], which only the
//! main thread sets and only for the duration of the call.

use std::cell::Cell;
use std::sync::{Once, OnceLock};

use objc2::runtime::{AnyClass, Imp, Sel};
use objc2::{ClassType, sel};
use objc2_app_kit::NSEvent;
use objc2_foundation::NSUInteger;

/// Bit of the secondary (right) button in `pressedMouseButtons`.
pub(crate) const RIGHT_BUTTON: NSUInteger = 1 << 1;

type PressedMouseButtons = unsafe extern "C-unwind" fn(*const AnyClass, Sel) -> NSUInteger;

thread_local! {
    static HELD: Cell<NSUInteger> = const { Cell::new(0) };
}

static ORIGINAL: OnceLock<PressedMouseButtons> = OnceLock::new();

unsafe extern "C-unwind" fn pressed_mouse_buttons(class: *const AnyClass, cmd: Sel) -> NSUInteger {
    let original = ORIGINAL.get().expect("set before the method is replaced");
    // SAFETY: `original` is the implementation this function replaced, called with the receiver
    // and selector it was given.
    let pressed = unsafe { original(class, cmd) };
    pressed | held()
}

fn held() -> NSUInteger {
    HELD.with(Cell::get)
}

fn install() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let method = NSEvent::class()
            .metaclass()
            .instance_method(sel!(pressedMouseButtons))
            .expect("NSEvent implements +pressedMouseButtons");
        // SAFETY: The implementation of `+pressedMouseButtons` takes the class and selector and
        // returns NSUInteger, which is `PressedMouseButtons`.
        let original =
            unsafe { std::mem::transmute::<Imp, PressedMouseButtons>(method.implementation()) };
        let _ = ORIGINAL.set(original);
        // SAFETY: The replacement has the same signature, calls the original, and only adds
        // bits; `ORIGINAL` is set before any caller can reach it.
        unsafe {
            method.set_implementation(std::mem::transmute::<PressedMouseButtons, Imp>(
                pressed_mouse_buttons,
            ));
        }
    });
}

/// Calls `f` with `buttons` added to what `+[NSEvent pressedMouseButtons]` returns on this
/// thread; the previous state is restored when `f` returns or unwinds.
pub(crate) fn while_held<R>(buttons: NSUInteger, f: impl FnOnce() -> R) -> R {
    struct Restore(NSUInteger);
    impl Drop for Restore {
        fn drop(&mut self) {
            HELD.with(|held| held.set(self.0));
        }
    }

    install();
    let _restore = Restore(HELD.with(|held| held.replace(held.get() | buttons)));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_buttons_only_during_the_call_and_only_on_this_thread() {
        while_held(RIGHT_BUTTON, || {
            assert_eq!(held(), RIGHT_BUTTON);
            assert_ne!(NSEvent::pressedMouseButtons() & RIGHT_BUTTON, 0);
            while_held(1, || assert_eq!(held(), RIGHT_BUTTON | 1));
            assert_eq!(held(), RIGHT_BUTTON);
            assert_eq!(std::thread::spawn(held).join().ok(), Some(0));
        });
        assert_eq!(held(), 0);
    }

    #[test]
    fn restores_after_a_panic() {
        let result = std::panic::catch_unwind(|| while_held(RIGHT_BUTTON, || panic!("inside")));
        assert!(result.is_err());
        assert_eq!(held(), 0);
    }
}
