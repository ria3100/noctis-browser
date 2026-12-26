// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Switching spaces with a two-finger horizontal swipe over the sidebar's tab list, and the short
//! slide when the space changes from a dot or the keyboard.
//!
//! `noctis_core::space_swipe` decides what a gesture does. While it moves, Swift slides the
//! list with copies of the neighboring spaces' lists; the window switches when the fingers lift,
//! then the lists settle.

use std::cell::{Cell, RefCell};

use noctis_core::space_nav::Direction;
use noctis_core::space_swipe::{Neighbors, Phase, Step, SwipeTracker};
use objc2::rc::Retained;
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSEvent, NSEventPhase, NSImage, NSResponder, NSScrollView, NSView, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect};

use super::{WindowController, controller_for_view};
use crate::space::{self, SpaceId};
use crate::swift_ui::contract::SidebarUpdate;
use crate::ui;
use crate::ui::tokens::motion;

/// Seconds for the list to settle after the fingers lift.
const SETTLE_DURATION: f64 = motion::SHORT;
/// Seconds and distance (pt) of the slide when switching from a dot or the keyboard.
const SHORT_SLIDE_DURATION: f64 = motion::SHORT;
const SHORT_SLIDE_DISTANCE: f64 = 24.0;

#[derive(Default)]
pub(crate) struct SpaceSwipe {
    tracker: RefCell<SwipeTracker>,
    /// Events of a gesture whose direction is not known yet.
    held: RefCell<Vec<Retained<NSEvent>>>,
    /// The spaces before and after the current one when the gesture began.
    targets: RefCell<(Option<SpaceId>, Option<SpaceId>)>,
    /// The space the list is read for while making a neighbor's copy.
    preview: RefCell<Option<SpaceId>>,
    /// Bumped when a slide ends, so a finished animation leaves a newer one alone.
    generation: Cell<u64>,
    /// A slide that follows the fingers is shown.
    swift: Cell<bool>,
}

pub(crate) enum SwipeAction {
    Consume,
    /// Scroll normally, after the held events.
    Scroll(Vec<Retained<NSEvent>>),
}

fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// `rect` of `view` as it looks at rest. Drawn into an image, the sidebar's vibrant colors would
/// lose the blending that brightens them on screen, so it is drawn in its theme's plain appearance.
pub(super) fn snapshot_rect(view: &NSView, rect: NSRect) -> Option<Retained<NSImage>> {
    // SAFETY: Reads AppKit-defined constants.
    let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let plain = NSAppearance::appearanceNamed(if ui::is_dark(&view.effectiveAppearance()) {
        dark
    } else {
        aqua
    });
    let previous = view.appearance();
    view.setAppearance(plain.as_deref());
    let bitmap = view.bitmapImageRepForCachingDisplayInRect(rect);
    if let Some(bitmap) = &bitmap {
        view.cacheDisplayInRect_toBitmapImageRep(rect, bitmap);
    }
    view.setAppearance(previous.as_deref());
    let image = NSImage::initWithSize(NSImage::alloc(), rect.size);
    image.addRepresentation(&Retained::into_super(bitmap?));
    Some(image)
}

define_class!(
    /// Not hit by the mouse, so events reach the list below it.
    #[unsafe(super(NSView, NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSlideOverlay"]
    pub(super) struct PassThroughView;

    impl PassThroughView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

define_class!(
    /// The tab list's scroll view: horizontal swipes switch spaces.
    #[unsafe(super(NSScrollView, NSView, NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSwipeScrollView"]
    pub(crate) struct SwipeScrollView;

    impl SwipeScrollView {
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let action = controller_for_view(self).map_or(SwipeAction::Scroll(Vec::new()), |c| {
                c.space_swipe_event(event)
            });
            if let SwipeAction::Scroll(held) = action {
                for held in held {
                    // SAFETY: Calls NSScrollView's implementation with an event it received.
                    let () = unsafe { msg_send![super(self), scrollWheel: &*held] };
                }
                // SAFETY: Calls NSScrollView's implementation of the same method.
                let () = unsafe { msg_send![super(self), scrollWheel: event] };
            }
        }
    }
);

impl SwipeScrollView {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: Calls NSScrollView's `init`.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

impl WindowController {
    /// The space the sidebar lists around: the current one, or the one being previewed.
    pub(crate) fn listed_space(&self) -> Option<SpaceId> {
        let preview = self.ivars().space_swipe.preview.borrow().clone();
        preview.or_else(|| self.current_space())
    }

    fn tab_list_scroll(&self) -> Option<Retained<NSScrollView>> {
        self.ivars().tab_list_document.get()?.enclosingScrollView()
    }

    fn can_swipe_spaces(&self) -> bool {
        !self.is_private()
            && self.ivars().tab_drag.borrow().is_none()
            && self.current_space().is_some()
            && self
                .tab_list_scroll()
                .is_some_and(|scroll| !scroll.isHiddenOrHasHiddenAncestor())
    }

    /// A scroll event over the tab list.
    pub(crate) fn space_swipe_event(&self, event: &NSEvent) -> SwipeAction {
        let swipe = &self.ivars().space_swipe;
        if event.momentumPhase() != NSEventPhase::None {
            return if swipe.tracker.borrow().drops_momentum() {
                SwipeAction::Consume
            } else {
                SwipeAction::Scroll(Vec::new())
            };
        }
        let phase = match event.phase() {
            NSEventPhase::Began => Phase::Began,
            NSEventPhase::Changed | NSEventPhase::Stationary => Phase::Changed,
            NSEventPhase::Ended => Phase::Ended,
            NSEventPhase::Cancelled => Phase::Cancelled,
            // Mouse wheels have no phase.
            _ => return SwipeAction::Scroll(Vec::new()),
        };
        if phase == Phase::Began {
            self.end_space_slide();
            *swipe.tracker.borrow_mut() = SwipeTracker::new();
            if self.can_swipe_spaces() {
                let previous = self.space_step_target(Direction::Previous);
                let next = self.space_step_target(Direction::Next);
                let neighbors = Neighbors {
                    previous: previous.is_some(),
                    next: next.is_some(),
                };
                swipe.targets.replace((previous, next));
                let width = self
                    .tab_list_scroll()
                    .map_or(0.0, |scroll| scroll.frame().size.width);
                swipe.tracker.borrow_mut().begin(width, neighbors);
            }
        }
        // Content follows the fingers, whichever way scrolling is set to go.
        let delta = event.scrollingDeltaX();
        let dx = if event.isDirectionInvertedFromDevice() {
            delta
        } else {
            -delta
        };
        let step =
            swipe
                .tracker
                .borrow_mut()
                .event(phase, dx, event.scrollingDeltaY(), event.timestamp());
        match step {
            Step::Hold => {
                swipe.held.borrow_mut().push(event.retain());
                SwipeAction::Consume
            }
            Step::Scroll { release } => {
                let held = std::mem::take(&mut *swipe.held.borrow_mut());
                SwipeAction::Scroll(if release { held } else { Vec::new() })
            }
            Step::Swipe { offset, started } => {
                if started {
                    swipe.held.borrow_mut().clear();
                    self.start_space_slide();
                }
                self.move_space_slide(offset);
                SwipeAction::Consume
            }
            Step::Settle(direction) => {
                self.settle_space_slide(direction);
                SwipeAction::Consume
            }
        }
    }

    /// Runs `f` with the sidebar listing around `space` as if it were current.
    pub(crate) fn with_listed_space<R>(&self, space: &SpaceId, f: impl FnOnce() -> R) -> R {
        let preview = &self.ivars().space_swipe.preview;
        let previous = preview.replace(Some(space.clone()));
        let result = f();
        preview.replace(previous);
        result
    }

    fn start_space_slide(&self) {
        self.stop_list_motion();
        if reduce_motion() {
            return;
        }
        let Some(scroll) = self.tab_list_scroll() else {
            return;
        };
        let (previous, next) = self.ivars().space_swipe.targets.borrow().clone();
        let preview = |space: &Option<SpaceId>| {
            space
                .as_ref()
                .and_then(|space| self.swift_slide_snapshot(Some(space)))
        };
        let top = |space: &Option<SpaceId>| {
            space
                .as_ref()
                .map_or(0.0, |space| self.list_position_of(space))
        };
        self.update_swift_sidebar(&SidebarUpdate::SlideBegin {
            previous: preview(&previous),
            next: preview(&next),
            width: scroll.frame().size.width,
            previous_top: top(&previous),
            next_top: top(&next),
        });
        self.ivars().space_swipe.swift.set(true);
    }

    /// Moves the list by `offset`, with its neighbors' copies beside it.
    fn move_space_slide(&self, offset: f64) {
        if self.ivars().space_swipe.swift.get() {
            self.update_swift_sidebar(&SidebarUpdate::SlideMove { offset });
        }
    }

    /// The fingers lifted. Switching to the space in `direction` happens first, so the list that
    /// slides into place is the space's own; the one leaving is a copy.
    fn settle_space_slide(&self, direction: Option<Direction>) {
        let swipe = &self.ivars().space_swipe;
        let target = {
            let targets = swipe.targets.borrow();
            match direction {
                Some(Direction::Previous) => targets.0.clone(),
                Some(Direction::Next) => targets.1.clone(),
                None => None,
            }
        };
        let (shown, settled) = {
            let tracker = swipe.tracker.borrow();
            (tracker.shown_offset(), tracker.settled_offset(direction))
        };
        if swipe.swift.replace(false) {
            self.settle_swift_slide(target.as_ref(), shown, settled);
            return;
        }
        // With Reduce Motion nothing slides; the spaces still switch.
        if let Some(target) = target {
            self.switch_space(&target);
        }
    }

    /// Switches to `target` if any, while the Swift list settles from `shown` to `settled`.
    fn settle_swift_slide(&self, target: Option<&SpaceId>, shown: f64, settled: f64) {
        let old = target.and_then(|_| self.swift_slide_snapshot(None));
        let top = self.list_top();
        if let Some(target) = target {
            self.switch_space(target);
        }
        self.update_swift_sidebar(&SidebarUpdate::SlideSettle {
            from: shown,
            to: settled,
            old,
            top,
            duration: SETTLE_DURATION,
        });
        let generation = self.ivars().space_swipe.generation.get();
        let this = self.retain();
        crate::cocoa::after(SETTLE_DURATION, move || {
            if this.ivars().space_swipe.generation.get() == generation {
                this.end_space_slide();
            }
        });
    }

    /// Ends the slide and puts the list back in place; a gesture in progress stops switching.
    pub(crate) fn end_space_slide(&self) {
        let swipe = &self.ivars().space_swipe;
        swipe.generation.set(swipe.generation.get() + 1);
        swipe.tracker.borrow_mut().cancel();
        swipe.held.borrow_mut().clear();
        if swipe.swift.replace(false) {
            self.update_swift_sidebar(&SidebarUpdate::SlideEnd);
        }
    }

    /// The current space changed from elsewhere while a swipe was following the fingers.
    pub(crate) fn interrupt_space_swipe(&self) {
        if self.ivars().space_swipe.tracker.borrow().is_swiping() {
            self.end_space_slide();
        }
    }

    /// Switches to `target` from a dot, a menu or the keyboard; when the sidebar then lists
    /// other spaces, the old list fades out to one side as the new one comes in from the other.
    pub(crate) fn switch_space_with_slide(&self, target: &SpaceId) {
        self.end_space_slide();
        let before = self.shown_spaces();
        let from = self.current_space();
        let slides = !reduce_motion()
            && self
                .tab_list_scroll()
                .is_some_and(|scroll| !scroll.isHiddenOrHasHiddenAncestor());
        let old = slides.then(|| self.swift_slide_snapshot(None)).flatten();
        let top = self.list_top();
        self.switch_space(target);
        if self.shown_spaces() == before {
            return;
        }
        let Some(from) = from else {
            return;
        };
        let spaces = space::all();
        let index = |id: &SpaceId| spaces.iter().position(|s| s.id == *id);
        let sign = if index(target) > index(&from) {
            -1.0
        } else {
            1.0
        };
        if let Some(old) = old {
            self.update_swift_sidebar(&SidebarUpdate::SlideShort {
                old,
                top,
                sign,
                distance: SHORT_SLIDE_DISTANCE,
                duration: SHORT_SLIDE_DURATION,
            });
        }
    }
}
