// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Takes WebKit's cover off a swipe once the page it went to has drawn.
//!
//! After a swipe, WebKit keeps the image of the page (or only its background color) over the web
//! view until the page has drawn, loaded its subresources, restored its scroll position and
//! drawn half as much as when it was left, or for up to three seconds after its first paint.
//! Here the cover comes off once the swipe's animation has ended and the new page has committed
//! and reached its first meaningful paint or finished loading: at once when the cover shows no
//! image, after a short grace period when it does, so the image does not flicker. Where the
//! private methods are missing, WebKit removes the cover itself.

use std::cell::RefCell;

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use objc2_foundation::NSObjectProtocol;
use objc2_web_kit::WKWebView;

use super::{Event, find_layer, web_view_layer};

/// How long a cover showing an image stays after the page has drawn.
const GRACE_SECONDS: f64 = 0.3;
const SNAPSHOT_LAYER_NAME: &str = "Gesture Swipe Snapshot Layer";
/// How deep below the web view's layer the snapshot layer is looked for.
const LAYER_DEPTH: usize = 4;

/// What is known about a swipe that began.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts that arrive in any order"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Gesture {
    released: bool,
    ended: bool,
    committed: bool,
    drawn: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Removal {
    Wait,
    Now,
    AfterGrace,
}

impl Gesture {
    /// The gesture after `event`; `None` once there is nothing left to take off.
    fn after(self, event: &Event) -> Option<Self> {
        let mut gesture = self;
        match event {
            Event::GestureBegan => return Some(Self::default()),
            Event::GestureCancelled | Event::SnapshotRemoved | Event::Closed => return None,
            Event::GestureReleased => gesture.released = true,
            Event::GestureEnded => gesture.ended = gesture.released,
            // Commits and paints before the release belong to the page swiped away from.
            Event::Committed => gesture.committed |= gesture.released,
            Event::Painted | Event::Finished => gesture.drawn |= gesture.committed,
            Event::UrlChanged => {}
        }
        Some(gesture)
    }

    fn removal(self, shows_image: impl FnOnce() -> bool) -> Removal {
        if !(self.ended && self.drawn) {
            Removal::Wait
        } else if shows_image() {
            Removal::AfterGrace
        } else {
            Removal::Now
        }
    }
}

struct Swipe {
    web_view: Weak<WKWebView>,
    id: u64,
    gesture: Gesture,
    /// Waiting for the grace period to end.
    waiting: bool,
}

struct State {
    swipes: Vec<Swipe>,
    next_id: u64,
}

thread_local! {
    static STATE: RefCell<State> = const {
        RefCell::new(State {
            swipes: Vec::new(),
            next_id: 0,
        })
    };
}

pub(super) fn notify(web_view: &WKWebView, event: &Event) {
    // A link preview dropped while the thread's locals are destroyed at exit has nothing to undo.
    let Ok(update) = STATE.try_with(|state| {
        let state = &mut *state.borrow_mut();
        state.swipes.retain(|s| s.web_view.load().is_some());
        let index = state.swipes.iter().position(|s| {
            s.web_view
                .load()
                .is_some_and(|w| Retained::as_ptr(&w) == std::ptr::from_ref(web_view))
        });
        if matches!(event, Event::GestureBegan) {
            if let Some(index) = index {
                state.swipes.swap_remove(index);
            }
            state.next_id += 1;
            state.swipes.push(Swipe {
                web_view: Weak::new(web_view),
                id: state.next_id,
                gesture: Gesture::default(),
                waiting: false,
            });
            return None;
        }
        let index = index?;
        let Some(gesture) = state.swipes[index].gesture.after(event) else {
            state.swipes.swap_remove(index);
            return None;
        };
        let swipe = &mut state.swipes[index];
        swipe.gesture = gesture;
        (!swipe.waiting).then_some((swipe.id, gesture))
    }) else {
        return;
    };
    let Some((id, gesture)) = update else {
        return;
    };
    match gesture.removal(|| shows_image(web_view)) {
        Removal::Wait => {}
        Removal::Now => {
            if finish(id) {
                take_off(web_view);
            }
        }
        Removal::AfterGrace => {
            set_waiting(id);
            let web_view = Weak::new(web_view);
            crate::cocoa::after(GRACE_SECONDS, move || {
                if let Some(web_view) = web_view.load()
                    && finish(id)
                {
                    take_off(&web_view);
                }
            });
        }
    }
}

fn set_waiting(id: u64) {
    STATE.with_borrow_mut(|state| {
        if let Some(swipe) = state.swipes.iter_mut().find(|s| s.id == id) {
            swipe.waiting = true;
        }
    });
}

/// Forgets swipe `id`; whether it was still the web view's latest swipe, not cancelled and with
/// its cover not yet removed by WebKit.
fn finish(id: u64) -> bool {
    STATE.with_borrow_mut(|state| {
        let index = state.swipes.iter().position(|s| s.id == id);
        index.map(|i| state.swipes.swap_remove(i)).is_some()
    })
}

/// Whether WebKit's snapshot layer shows an image, or cannot be found.
fn shows_image(web_view: &WKWebView) -> bool {
    let Some(layer) = web_view_layer(web_view)
        .and_then(|root| find_layer(&root, SNAPSHOT_LAYER_NAME, LAYER_DEPTH))
    else {
        return true;
    };
    // SAFETY: CALayer's `contents` returns an object or nil.
    let contents: Option<Retained<AnyObject>> = unsafe { msg_send![&*layer, contents] };
    contents.is_some()
}

fn take_off(web_view: &WKWebView) {
    if !web_view.respondsToSelector(sel!(_isShowingNavigationGestureSnapshot))
        || !web_view.respondsToSelector(sel!(_resetNavigationGestureStateForTesting))
    {
        return;
    }
    // SAFETY: Private BOOL getter, checked with respondsToSelector.
    let showing: bool = unsafe { msg_send![web_view, _isShowingNavigationGestureSnapshot] };
    if showing {
        // SAFETY: Private method without arguments, checked with respondsToSelector; it removes
        // the swipe's layers and does not affect the navigation.
        let _: () = unsafe { msg_send![web_view, _resetNavigationGestureStateForTesting] };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(events: &[Event]) -> Option<Gesture> {
        events.iter().try_fold(Gesture::default(), Gesture::after)
    }

    fn removal(events: &[Event], shows_image: bool) -> Option<Removal> {
        run(events).map(|gesture| gesture.removal(|| shows_image))
    }

    #[test]
    fn waits_for_the_animation_and_the_new_page_drawing() {
        use Event::{Committed, GestureEnded, GestureReleased, Painted};
        assert_eq!(removal(&[GestureReleased], false), Some(Removal::Wait));
        assert_eq!(
            removal(&[GestureReleased, Committed, Painted], false),
            Some(Removal::Wait),
            "still animating"
        );
        assert_eq!(
            removal(&[GestureReleased, GestureEnded, Committed], false),
            Some(Removal::Wait),
            "not drawn yet"
        );
        assert_eq!(
            removal(&[GestureReleased, Committed, Painted, GestureEnded], false),
            Some(Removal::Now)
        );
        assert_eq!(
            removal(&[GestureReleased, GestureEnded, Committed, Painted], true),
            Some(Removal::AfterGrace)
        );
    }

    #[test]
    fn a_finished_load_counts_as_drawn() {
        use Event::{Committed, Finished, GestureEnded, GestureReleased};
        assert_eq!(
            removal(&[GestureReleased, GestureEnded, Committed, Finished], false),
            Some(Removal::Now)
        );
    }

    #[test]
    fn ignores_the_previous_page_drawing() {
        use Event::{Committed, Finished, GestureEnded, GestureReleased, Painted};
        assert_eq!(
            removal(
                &[Committed, Painted, Finished, GestureReleased, GestureEnded],
                false
            ),
            Some(Removal::Wait)
        );
        assert_eq!(
            removal(&[GestureReleased, Painted, GestureEnded], false),
            Some(Removal::Wait),
            "drawn before the commit"
        );
    }

    #[test]
    fn nothing_to_take_off_after_a_cancel_or_when_webkit_removed_it() {
        use Event::{
            Closed, Committed, GestureCancelled, GestureEnded, GestureReleased, Painted,
            SnapshotRemoved,
        };
        assert_eq!(run(&[GestureCancelled]), None);
        assert_eq!(run(&[GestureReleased, GestureCancelled]), None);
        assert_eq!(
            run(&[
                GestureReleased,
                GestureEnded,
                Committed,
                SnapshotRemoved,
                Painted
            ]),
            None
        );
        assert_eq!(run(&[GestureReleased, Closed]), None);
    }

    #[test]
    fn a_new_swipe_starts_over() {
        use Event::{Committed, GestureBegan, GestureEnded, GestureReleased, Painted};
        assert_eq!(
            removal(
                &[
                    GestureReleased,
                    GestureEnded,
                    Committed,
                    GestureBegan,
                    Painted
                ],
                false
            ),
            Some(Removal::Wait)
        );
    }

    #[test]
    fn an_ended_cancel_is_not_an_end() {
        use Event::{Committed, GestureEnded, Painted};
        assert_eq!(
            removal(&[GestureEnded, Committed, Painted], false),
            Some(Removal::Wait)
        );
    }
}
