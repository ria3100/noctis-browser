// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Switching spaces with a two-finger horizontal swipe over the sidebar's tab list, and the short
//! slide when the space changes from an icon or the keyboard.
//!
//! `noctis_core::space_swipe` decides what a gesture does. While it moves, images of the list and
//! of the neighboring spaces' lists slide in a view above the (transparent) list; the window
//! switches when the fingers lift, then the images settle and go.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use block2::RcBlock;
use noctis_core::space_nav::Direction;
use noctis_core::space_swipe::{Neighbors, Phase, Step, SwipeTracker};
use objc2::rc::Retained;
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSEvent, NSEventPhase, NSImage,
    NSImageScaling, NSImageView, NSResponder, NSScrollView, NSView, NSWindowOrderingMode,
    NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect};

use super::{WindowController, controller_for_view};
use crate::space::{self, SpaceId};

/// Seconds for the list to settle after the fingers lift.
const SETTLE_DURATION: f64 = 0.2;
/// Seconds and distance (pt) of the slide when switching from an icon or the keyboard.
const SHORT_SLIDE_DURATION: f64 = 0.18;
const SHORT_SLIDE_DISTANCE: f64 = 24.0;

/// Images of the lists, above the tab list while a swipe or slide runs.
struct Slide {
    overlay: Retained<PassThroughView>,
    current: Retained<NSImageView>,
    previous: Option<Retained<NSImageView>>,
    next: Option<Retained<NSImageView>>,
    width: f64,
}

#[derive(Default)]
pub(crate) struct SpaceSwipe {
    tracker: RefCell<SwipeTracker>,
    /// Events of a gesture whose direction is not known yet.
    held: RefCell<Vec<Retained<NSEvent>>>,
    /// The spaces before and after the current one when the gesture began.
    targets: RefCell<(Option<SpaceId>, Option<SpaceId>)>,
    slide: RefCell<Option<Slide>>,
    /// The space the sidebar is laid out for while taking a neighbor's image.
    preview: RefCell<Option<SpaceId>>,
    /// Bumped when a slide ends, so a finished animation leaves a newer one alone.
    generation: Cell<u64>,
}

pub(crate) enum SwipeAction {
    Consume,
    /// Scroll normally, after the held events.
    Scroll(Vec<Retained<NSEvent>>),
}

fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn snapshot(view: &NSView) -> Option<Retained<NSImage>> {
    let bounds = view.bounds();
    let bitmap = view.bitmapImageRepForCachingDisplayInRect(bounds)?;
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &bitmap);
    let image = NSImage::initWithSize(NSImage::alloc(), bounds.size);
    image.addRepresentation(&bitmap);
    Some(image)
}

define_class!(
    /// Not hit by the mouse, so events reach the list below it.
    #[unsafe(super(NSView, NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSlideOverlay"]
    struct PassThroughView;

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

    /// The list laid out for `space` (made current), as an image; then laid out as it was.
    fn preview_image(&self, scroll: &NSScrollView, space: &SpaceId) -> Option<Retained<NSImage>> {
        let ivars = self.ivars();
        let tab_list = ivars.tab_list.get()?;
        ivars.space_swipe.preview.replace(Some(space.clone()));
        self.arrange_tab_list(tab_list);
        scroll.layoutSubtreeIfNeeded();
        let image = snapshot(scroll);
        ivars.space_swipe.preview.replace(None);
        self.arrange_tab_list(tab_list);
        scroll.layoutSubtreeIfNeeded();
        image
    }

    /// Shows `images` (current, previous, next) over the list, which turns transparent.
    fn show_slide(
        &self,
        scroll: &NSScrollView,
        current: &NSImage,
        previous: Option<&NSImage>,
        next: Option<&NSImage>,
    ) {
        // SAFETY: Reads the superview, retained only to add the overlay next to the list.
        let Some(parent) = (unsafe { scroll.superview() }) else {
            return;
        };
        let mtm = self.mtm();
        let frame = scroll.frame();
        // SAFETY: PassThroughView subclasses NSView and is usable after init.
        let overlay: Retained<PassThroughView> =
            unsafe { msg_send![PassThroughView::alloc(mtm), init] };
        overlay.setFrame(frame);
        overlay.setClipsToBounds(true);
        let bounds = NSRect::new(NSPoint::new(0.0, 0.0), frame.size);
        let image_view = |image: &NSImage| {
            let view = NSImageView::imageViewWithImage(image, mtm);
            view.setImageScaling(NSImageScaling::ScaleNone);
            view.setFrame(bounds);
            overlay.addSubview(&view);
            view
        };
        let slide = Slide {
            current: image_view(current),
            previous: previous.map(&image_view),
            next: next.map(&image_view),
            width: frame.size.width,
            overlay: overlay.clone(),
        };
        parent.addSubview_positioned_relativeTo(
            &overlay,
            NSWindowOrderingMode::Above,
            Some(scroll),
        );
        scroll.setAlphaValue(0.0);
        self.ivars().space_swipe.slide.replace(Some(slide));
    }

    fn start_space_slide(&self) {
        if reduce_motion() {
            return;
        }
        let Some(scroll) = self.tab_list_scroll() else {
            return;
        };
        let Some(current) = snapshot(&scroll) else {
            return;
        };
        let (previous, next) = self.ivars().space_swipe.targets.borrow().clone();
        let previous = previous.and_then(|space| self.preview_image(&scroll, &space));
        let next = next.and_then(|space| self.preview_image(&scroll, &space));
        self.show_slide(&scroll, &current, previous.as_deref(), next.as_deref());
    }

    /// Places the images with the current list moved by `offset`.
    fn move_space_slide(&self, offset: f64) {
        if let Some(slide) = &*self.ivars().space_swipe.slide.borrow() {
            place(slide, offset, false);
        }
    }

    /// The fingers lifted: switches to the space in `direction`, then lets the images settle.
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
        if let Some(target) = target {
            self.switch_space(&target);
        }
        let offset = swipe.tracker.borrow().settled_offset(direction);
        self.animate_slide(SETTLE_DURATION, move |slide| place(slide, offset, true));
    }

    /// Runs `changes` on the slide's views as an animation, then removes the slide.
    fn animate_slide(&self, duration: f64, changes: impl Fn(&Slide) + 'static) {
        let swipe = &self.ivars().space_swipe;
        if swipe.slide.borrow().is_none() {
            return;
        }
        let generation = swipe.generation.get();
        let this = self.retain();
        let animate = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context valid for the duration of the animation.
            let context = unsafe { context.as_ref() };
            context.setDuration(duration);
            if let Some(slide) = &*this.ivars().space_swipe.slide.borrow() {
                changes(slide);
            }
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            if this.ivars().space_swipe.generation.get() == generation {
                this.end_space_slide();
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&animate, Some(&completion));
    }

    /// Removes the images and shows the list as it is; a gesture in progress stops switching.
    pub(crate) fn end_space_slide(&self) {
        let swipe = &self.ivars().space_swipe;
        swipe.generation.set(swipe.generation.get() + 1);
        swipe.tracker.borrow_mut().cancel();
        swipe.held.borrow_mut().clear();
        let slide = swipe.slide.borrow_mut().take();
        if let Some(slide) = slide {
            slide.overlay.removeFromSuperview();
        }
        if let Some(scroll) = self.tab_list_scroll() {
            scroll.setAlphaValue(1.0);
        }
    }

    /// The current space changed from elsewhere while a swipe was following the fingers.
    pub(crate) fn interrupt_space_swipe(&self) {
        if self.ivars().space_swipe.tracker.borrow().is_swiping() {
            self.end_space_slide();
        }
    }

    /// Switches to `target` from an icon, a menu or the keyboard; when the sidebar then lists
    /// other spaces, the list slides a little in the swipe's direction.
    pub(crate) fn switch_space_with_slide(&self, target: &SpaceId) {
        self.end_space_slide();
        let before = self.shown_spaces();
        let from = self.current_space();
        let scroll = self
            .tab_list_scroll()
            .filter(|scroll| !reduce_motion() && !scroll.isHiddenOrHasHiddenAncestor());
        let old = scroll.as_ref().and_then(|scroll| snapshot(scroll));
        self.switch_space(target);
        if self.shown_spaces() == before {
            return;
        }
        let (Some(scroll), Some(old), Some(from)) = (scroll, old, from) else {
            return;
        };
        let spaces = space::all();
        let index = |id: &SpaceId| spaces.iter().position(|s| s.id == *id);
        let sign = if index(target) > index(&from) {
            -1.0
        } else {
            1.0
        };
        scroll.layoutSubtreeIfNeeded();
        let Some(new) = snapshot(&scroll) else {
            return;
        };
        self.show_slide(&scroll, &old, None, Some(&new));
        if let Some(slide) = &*self.ivars().space_swipe.slide.borrow() {
            let entering = slide.next.as_ref().unwrap_or(&slide.current);
            entering.setFrameOrigin(NSPoint::new(-sign * SHORT_SLIDE_DISTANCE, 0.0));
            entering.setAlphaValue(0.0);
        }
        self.animate_slide(SHORT_SLIDE_DURATION, move |slide| {
            let current = slide.current.animator();
            current.setFrameOrigin(NSPoint::new(sign * SHORT_SLIDE_DISTANCE, 0.0));
            current.setAlphaValue(0.0);
            if let Some(next) = &slide.next {
                let next = next.animator();
                next.setFrameOrigin(NSPoint::new(0.0, 0.0));
                next.setAlphaValue(1.0);
            }
        });
    }
}

/// Places the current image at `offset`, the previous space's to its left and the next one's to
/// its right.
fn place(slide: &Slide, offset: f64, animated: bool) {
    let set = |view: &NSImageView, x: f64| {
        let origin = NSPoint::new(x, 0.0);
        if animated {
            view.animator().setFrameOrigin(origin);
        } else {
            view.setFrameOrigin(origin);
        }
    };
    set(&slide.current, offset);
    if let Some(previous) = &slide.previous {
        set(previous, offset - slide.width);
    }
    if let Some(next) = &slide.next {
        set(next, offset + slide.width);
    }
}
