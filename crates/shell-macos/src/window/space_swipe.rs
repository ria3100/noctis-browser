// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Switching spaces with a two-finger horizontal swipe over the sidebar's tab list, and the short
//! slide when the space changes from a dot or the keyboard.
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
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearance, NSAppearanceCustomization,
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSEvent, NSEventPhase, NSImage,
    NSImageScaling, NSImageView, NSLayoutConstraint, NSResponder, NSScrollView, NSView,
    NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect};

use super::sidebar::SIDEBAR_PADDING;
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

/// The list moving with images of the lists beside it, while a swipe or slide runs.
struct Slide {
    overlay: Retained<PassThroughView>,
    /// The list as it was, shown once it is replaced by another space's.
    current: Retained<NSImageView>,
    previous: Option<Retained<NSImageView>>,
    next: Option<Retained<NSImageView>>,
    width: f64,
    edges: [Retained<NSLayoutConstraint>; 2],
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
    /// The Swift list draws the slide that follows the fingers.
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

/// `view` as it looks at rest. Drawn into an image, the sidebar's vibrant colors would lose the
/// blending that brightens them on screen, so the view is drawn in its theme's plain appearance.
fn snapshot(view: &NSView) -> Option<Retained<NSImage>> {
    snapshot_rect(view, view.bounds())
}

/// `rect` of `view` as it looks at rest, drawn as [`snapshot`] draws.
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

    /// The list laid out for `space` (made current), at the position it will be shown at and with
    /// the tab it will select highlighted, as an image; then laid out as it was.
    fn preview_image(&self, scroll: &NSScrollView, space: &SpaceId) -> Option<Retained<NSImage>> {
        let ivars = self.ivars();
        let tab_list = ivars.tab_list.get()?;
        let selected = self.space_selection(space);
        let image = self.with_listed_space(space, || {
            self.arrange_tab_list(tab_list);
            scroll.layoutSubtreeIfNeeded();
            let row = selected.and_then(|id| self.tab_row_background(id));
            if let Some(row) = &row {
                row.setFillColor(&super::sidebar::active_row_fill());
            }
            let image = snapshot(scroll);
            if let Some(row) = &row {
                row.setFillColor(&NSColor::clearColor());
            }
            image
        });
        self.arrange_tab_list(tab_list);
        scroll.layoutSubtreeIfNeeded();
        image
    }

    /// Puts images of the neighbors beside the list, and a hidden one of the list itself, in an
    /// overlay above it.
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
        let Some(edges) = self.ivars().tab_list_edges.get() else {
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
        let current = image_view(current);
        current.setHidden(true);
        let slide = Slide {
            current,
            previous: previous.map(&image_view),
            next: next.map(&image_view),
            width: frame.size.width,
            edges: edges.clone(),
            overlay: overlay.clone(),
        };
        parent.addSubview_positioned_relativeTo(
            &overlay,
            NSWindowOrderingMode::Above,
            Some(scroll),
        );
        self.ivars().space_swipe.slide.replace(Some(slide));
    }

    fn start_space_slide(&self) {
        self.stop_list_motion();
        if reduce_motion() {
            return;
        }
        let Some(scroll) = self.tab_list_scroll() else {
            return;
        };
        if self.sidebar_in_swift() {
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
            return;
        }
        let Some(current) = snapshot(&scroll) else {
            return;
        };
        let (previous, next) = self.ivars().space_swipe.targets.borrow().clone();
        let previous = previous.and_then(|space| self.preview_image(&scroll, &space));
        let next = next.and_then(|space| self.preview_image(&scroll, &space));
        self.show_slide(&scroll, &current, previous.as_deref(), next.as_deref());
    }

    /// Moves the list by `offset`, with its neighbors' images beside it.
    fn move_space_slide(&self, offset: f64) {
        if self.ivars().space_swipe.swift.get() {
            self.update_swift_sidebar(&SidebarUpdate::SlideMove { offset });
        }
        if let Some(slide) = &*self.ivars().space_swipe.slide.borrow() {
            place(slide, offset, false);
        }
    }

    /// The fingers lifted. Switching to the space in `direction` happens first, so the list that
    /// slides into place is the space's own; the one leaving is an image.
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
        let Some(target) = target else {
            self.animate_slide(SETTLE_DURATION, move |slide| place(slide, settled, true));
            return;
        };
        if let Some(slide) = &*swipe.slide.borrow() {
            slide.current.setFrameOrigin(NSPoint::new(shown, 0.0));
            slide.current.setHidden(false);
            for neighbor in [&slide.previous, &slide.next].into_iter().flatten() {
                neighbor.setHidden(true);
            }
        }
        self.switch_space(&target);
        if let Some(slide) = &*swipe.slide.borrow() {
            shift_list(&slide.edges, shown - settled, false);
        }
        self.animate_slide(SETTLE_DURATION, move |slide| {
            slide
                .current
                .animator()
                .setFrameOrigin(NSPoint::new(settled, 0.0));
            shift_list(&slide.edges, 0.0, true);
        });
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

    /// Removes the images and puts the list back in place; a gesture in progress stops switching.
    pub(crate) fn end_space_slide(&self) {
        let swipe = &self.ivars().space_swipe;
        swipe.generation.set(swipe.generation.get() + 1);
        swipe.tracker.borrow_mut().cancel();
        swipe.held.borrow_mut().clear();
        if swipe.swift.replace(false) {
            self.update_swift_sidebar(&SidebarUpdate::SlideEnd);
        }
        let slide = swipe.slide.borrow_mut().take();
        if let Some(slide) = slide {
            slide.overlay.removeFromSuperview();
            shift_list(&slide.edges, 0.0, false);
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

    /// Switches to `target` from a dot, a menu or the keyboard; when the sidebar then lists
    /// other spaces, the old list fades out to one side as the new one comes in from the other.
    pub(crate) fn switch_space_with_slide(&self, target: &SpaceId) {
        self.end_space_slide();
        let before = self.shown_spaces();
        let from = self.current_space();
        let scroll = self
            .tab_list_scroll()
            .filter(|scroll| !reduce_motion() && !scroll.isHiddenOrHasHiddenAncestor());
        let swift = self.sidebar_in_swift();
        let swift_old = scroll
            .as_ref()
            .filter(|_| swift)
            .and_then(|_| self.swift_slide_snapshot(None));
        let top = self.list_top();
        let old = scroll
            .as_ref()
            .filter(|_| !swift)
            .and_then(|scroll| snapshot(scroll));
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
        if let Some(old) = swift_old {
            self.update_swift_sidebar(&SidebarUpdate::SlideShort {
                old,
                top,
                sign,
                distance: SHORT_SLIDE_DISTANCE,
                duration: SHORT_SLIDE_DURATION,
            });
            return;
        }
        let (Some(scroll), Some(old)) = (scroll, old) else {
            return;
        };
        scroll.layoutSubtreeIfNeeded();
        self.show_slide(&scroll, &old, None, None);
        if let Some(slide) = &*self.ivars().space_swipe.slide.borrow() {
            slide.current.setHidden(false);
            shift_list(&slide.edges, -sign * SHORT_SLIDE_DISTANCE, false);
        }
        scroll.setAlphaValue(0.0);
        self.animate_slide(SHORT_SLIDE_DURATION, move |slide| {
            let current = slide.current.animator();
            current.setFrameOrigin(NSPoint::new(sign * SHORT_SLIDE_DISTANCE, 0.0));
            current.setAlphaValue(0.0);
            shift_list(&slide.edges, 0.0, true);
            scroll.animator().setAlphaValue(1.0);
        });
    }
}

/// Draws the list `offset` points to the right of its place.
fn shift_list(edges: &[Retained<NSLayoutConstraint>; 2], offset: f64, animated: bool) {
    let [leading, trailing] = edges;
    for (edge, constant) in [(leading, SIDEBAR_PADDING), (trailing, -SIDEBAR_PADDING)] {
        if animated {
            edge.animator().setConstant(constant + offset);
        } else {
            edge.setConstant(constant + offset);
        }
    }
}

/// Moves the list by `offset`, the previous space's image to its left and the next one's to its
/// right.
fn place(slide: &Slide, offset: f64, animated: bool) {
    shift_list(&slide.edges, offset, animated);
    let set = |view: &NSImageView, x: f64| {
        let origin = NSPoint::new(x, 0.0);
        if animated {
            view.animator().setFrameOrigin(origin);
        } else {
            view.setFrameOrigin(origin);
        }
    };
    // The hidden image of the list moves with it, so the settle animation starts where the list
    // was drawn rather than at the image's last committed position.
    set(&slide.current, offset);
    if let Some(previous) = &slide.previous {
        set(previous, offset - slide.width);
    }
    if let Some(next) = &slide.next {
        set(next, offset + slide.width);
    }
}
