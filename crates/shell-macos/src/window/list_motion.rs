// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Collapsing and expanding a part of the tab list (a space, folder or site group) from its header
//! with a slide. The list is laid out in its new state at once; only the layers move. The rows
//! below the part slide down or up, and an image of the part's top, clipped below the header,
//! comes out from under the header or goes back under it.

use std::cell::Cell;

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadOnly, Message, msg_send};
use objc2_app_kit::{NSImage, NSImageAlignment, NSImageScaling, NSImageView, NSView};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSProcessInfo, NSRect, NSSize, NSString};

use super::WindowController;
use super::space_swipe::{PassThroughView, snapshot_rect};
use crate::ui::{self, is_same_object, tokens::motion};

const SLIDE_KEY: &str = "noctisListSlide";
const HIDE_KEY: &str = "noctisListHide";
const TURN_KEY: &str = "noctisListTurn";
const FADE_KEY: &str = "noctisListFade";
/// How much of the part shows (0 to 1) when its image starts to appear and when it is fully
/// opaque.
const FADE_START: f64 = 0.0;
const FADE_END: f64 = 1.0;
/// Frames of the chevron's quarter turn and of the part's fade.
const MOTION_STEPS: u32 = 12;
/// Slides shorter than this are not worth animating.
const MIN_SLIDE: f64 = 1.0;

thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

/// Images of the list for a slide, taken where they are drawn.
struct Images {
    /// The part's top.
    part: Retained<NSImage>,
    /// What showed below the header before the part opened.
    below: Option<Retained<NSImage>>,
}

/// A slide worked out from the list before and after the change.
struct Plan {
    opening: bool,
    header_bottom: f64,
    /// How far the slide goes: as far as the views below the part move between its states, but
    /// no further than the bottom of the visible list.
    extent: f64,
    from: f64,
    to: f64,
    duration: f64,
}

/// A view of the tab list with its top and bottom, measured down from the list's top.
struct Placed {
    view: Retained<NSView>,
    top: f64,
    bottom: f64,
}

pub(crate) struct ListMotion {
    header: Retained<NSView>,
    overlay: Retained<NSView>,
    slid: Vec<Retained<NSView>>,
    hidden: Vec<Retained<NSView>>,
    chevron: Option<Retained<NSImageView>>,
    /// The list's shown views when the slide started, to notice when it is laid out anew.
    shown: Vec<usize>,
    /// How much of the part shows, at the start and at the end.
    from: f64,
    to: f64,
    started: f64,
    duration: f64,
    generation: u64,
}

impl ListMotion {
    fn shown_now(&self) -> f64 {
        let elapsed = NSProcessInfo::processInfo().systemUptime() - self.started;
        shown_at(self.from, self.to, elapsed / self.duration)
    }

    fn stop(&self) {
        self.overlay.removeFromSuperview();
        for view in &self.slid {
            remove_animation(view, SLIDE_KEY);
        }
        for view in &self.hidden {
            remove_animation(view, HIDE_KEY);
        }
        if let Some(chevron) = &self.chevron {
            remove_animation(chevron, TURN_KEY);
        }
    }
}

impl WindowController {
    /// Runs `toggle`, which collapses or expands the part of the tab list under `header`, and
    /// slides the list into its new state. A press on the same header during the slide turns it
    /// back from where it is.
    pub(crate) fn toggle_with_motion(
        &self,
        header: &NSView,
        chevron: Option<&NSImageView>,
        toggle: impl FnOnce(),
    ) {
        let previous = self.ivars().list_motion.take();
        let resumed = previous
            .as_ref()
            .filter(|m| is_same_object(&*m.header, header))
            .map(ListMotion::shown_now);
        if let Some(previous) = &previous {
            previous.stop();
        }
        let duration = ui::animation_duration(motion::SHORT);
        let ivars = self.ivars();
        let (Some(tab_list), Some(document)) =
            (ivars.tab_list.get(), ivars.tab_list_document.get())
        else {
            toggle();
            return;
        };
        if duration <= 0.0 || tab_list.layer().is_none() || header.isHidden() {
            toggle();
            return;
        }
        let list: &NSView = tab_list;
        document.layoutSubtreeIfNeeded();
        let before = placed_views(list);
        let visible_before = visible_bottom(list);
        // What shows below the header now: the part, if it is about to be collapsed, or else the
        // rows that are about to move down, which would not be drawn where they are laid out.
        let shown_below = place_of(&before, header)
            .filter(|placed| placed.bottom < visible_before)
            .and_then(|placed| snapshot_rect(list, list_rect(list, placed.bottom, visible_before)));
        toggle();
        document.layoutSubtreeIfNeeded();
        let after = placed_views(list);
        let Some(header_bottom) = place_of(&after, header).map(|p| p.bottom) else {
            return;
        };
        let came: Vec<&Placed> = after
            .iter()
            .filter(|a| !contains(&before, &a.view))
            .collect();
        let gone: Vec<&Placed> = before
            .iter()
            .filter(|b| !contains(&after, &b.view))
            .collect();
        let opening = match (came.is_empty(), gone.is_empty()) {
            (false, true) => true,
            (true, false) => false,
            _ => return,
        };
        let (open, closed, part) = if opening {
            (&after, &before, &came)
        } else {
            (&before, &after, &gone)
        };
        let Some(height) = part_height(open, closed, part, header, header_bottom) else {
            return;
        };
        let visible = if opening {
            visible_bottom(list)
        } else {
            visible_before
        };
        let extent = height.min(visible - header_bottom);
        if extent < MIN_SLIDE {
            return;
        }
        let Some(shown_below) = shown_below else {
            return;
        };
        let images = if opening {
            let Some(part) =
                snapshot_rect(list, list_rect(list, header_bottom, header_bottom + extent))
            else {
                return;
            };
            Images {
                part,
                below: Some(shown_below),
            }
        } else {
            Images {
                part: shown_below,
                below: None,
            }
        };
        let from = resumed.map_or(if opening { 0.0 } else { extent }, |shown| {
            shown.clamp(0.0, extent)
        });
        let to = if opening { extent } else { 0.0 };
        if (to - from).abs() < MIN_SLIDE {
            return;
        }
        let plan = Plan {
            opening,
            header_bottom,
            extent,
            from,
            to,
            duration: duration * (to - from).abs() / extent,
        };
        self.start_list_motion(header, chevron, &plan, &images, &after, part);
    }

    fn start_list_motion(
        &self,
        header: &NSView,
        chevron: Option<&NSImageView>,
        plan: &Plan,
        images: &Images,
        after: &[Placed],
        part: &[&Placed],
    ) {
        let Some(list) = self.ivars().tab_list.get() else {
            return;
        };
        let &Plan {
            opening,
            header_bottom,
            extent,
            from,
            to,
            duration,
        } = plan;
        let below_height = images.below.as_ref().map_or(0.0, |i| i.size().height);
        let overlay = clip_overlay(list, header_bottom, extent.max(below_height));
        if let Some(below) = &images.below {
            let view = add_image(&overlay, below, below_height);
            slide(&view, from, to, duration);
        }
        let view = add_image(&overlay, &images.part, extent);
        slide(&view, from - extent, to - extent, duration);
        fade(&view, from / extent, to / extent, duration);
        let mut slid = Vec::new();
        let mut hidden: Vec<Retained<NSView>> = Vec::new();
        for placed in after {
            let in_part = part.iter().any(|p| is_same_object(&*p.view, &*placed.view));
            let below = placed.top >= header_bottom && !is_same_object(&*placed.view, header);
            if opening && (in_part || below) {
                // Shown by the images until laid out where the slide ends.
                hidden.push(placed.view.clone());
            } else if below && !in_part {
                slide(&placed.view, from, to, duration);
                slid.push(placed.view.clone());
            }
        }
        for view in &hidden {
            hide(view, duration);
        }
        if let Some(chevron) = chevron {
            turn(
                chevron,
                chevron_turn(opening, from / extent),
                chevron_turn(opening, to / extent),
                duration,
            );
        }
        let generation = GENERATION.with(|g| {
            g.set(g.get() + 1);
            g.get()
        });
        self.ivars().list_motion.replace(Some(ListMotion {
            header: header.retain(),
            overlay: Retained::into_super(overlay),
            slid,
            hidden,
            chevron: chevron.map(Message::retain),
            shown: after.iter().map(|p| address(&p.view)).collect(),
            from,
            to,
            started: NSProcessInfo::processInfo().systemUptime(),
            duration,
            generation,
        }));
        let this = self.retain();
        crate::cocoa::after(duration, move || {
            let current = this
                .ivars()
                .list_motion
                .borrow()
                .as_ref()
                .map(|m| m.generation);
            if current == Some(generation) {
                this.stop_list_motion();
            }
        });
    }

    /// Ends a slide at once, with the list as laid out.
    pub(crate) fn stop_list_motion(&self) {
        if let Some(motion) = self.ivars().list_motion.take() {
            motion.stop();
        }
    }

    /// Ends a slide once the list is laid out with other views than it slid.
    pub(crate) fn stop_list_motion_if_rearranged(&self) {
        let rearranged = {
            let motion = self.ivars().list_motion.borrow();
            let Some(motion) = motion.as_ref() else {
                return;
            };
            let Some(tab_list) = self.ivars().tab_list.get() else {
                return;
            };
            let shown: Vec<usize> = tab_list
                .subviews()
                .iter()
                .filter(|v| !v.isHidden() && !is_same_object(&**v, &*motion.overlay))
                .map(|v| address(&v))
                .collect();
            shown != motion.shown
        };
        if rearranged {
            self.stop_list_motion();
        }
    }
}

fn address(view: &NSView) -> usize {
    std::ptr::from_ref(view).addr()
}

fn contains(placed: &[Placed], view: &NSView) -> bool {
    placed.iter().any(|p| is_same_object(&*p.view, view))
}

fn place_of<'a>(placed: &'a [Placed], view: &NSView) -> Option<&'a Placed> {
    placed.iter().find(|p| is_same_object(&*p.view, view))
}

/// The shown subviews of `list` (rows, headers and what is drawn around them).
fn placed_views(list: &NSView) -> Vec<Placed> {
    list.subviews()
        .iter()
        .filter(|view| !view.isHidden())
        .map(|view| {
            let (top, bottom) = down(list, view.frame());
            Placed { view, top, bottom }
        })
        .collect()
}

/// `rect` of `list` as its top and bottom measured down from the list's top.
fn down(list: &NSView, rect: NSRect) -> (f64, f64) {
    if list.isFlipped() {
        (rect.origin.y, rect.origin.y + rect.size.height)
    } else {
        let height = list.bounds().size.height;
        (
            height - rect.origin.y - rect.size.height,
            height - rect.origin.y,
        )
    }
}

/// The full-width rect of `list` from `top` to `bottom`, measured down from its top.
fn list_rect(list: &NSView, top: f64, bottom: f64) -> NSRect {
    let bounds = list.bounds();
    let y = if list.isFlipped() {
        top
    } else {
        bounds.size.height - bottom
    };
    NSRect::new(
        NSPoint::new(0.0, y),
        NSSize::new(bounds.size.width, bottom - top),
    )
}

fn visible_bottom(list: &NSView) -> f64 {
    down(list, list.visibleRect()).1
}

/// How far the views laid out below a part move between its open and closed states: the move of
/// the first view below it, or, with nothing below, how far the part reaches past its header.
fn part_height(
    open: &[Placed],
    closed: &[Placed],
    part: &[&Placed],
    header: &NSView,
    header_bottom: f64,
) -> Option<f64> {
    let in_part = |view: &NSView| part.iter().any(|p| is_same_object(&*p.view, view));
    let below = open
        .iter()
        .filter(|p| {
            p.top >= header_bottom && !is_same_object(&*p.view, header) && !in_part(&p.view)
        })
        .filter_map(|p| Some((p.top, place_of(closed, &p.view)?.top)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let height = match below {
        Some((open_top, closed_top)) => open_top - closed_top,
        None => part.iter().map(|p| p.bottom).fold(header_bottom, f64::max) - header_bottom,
    };
    (height >= MIN_SLIDE).then_some(height)
}

/// An overlay over `list` from `top` down by `height` that clips what it shows.
fn clip_overlay(list: &NSView, top: f64, height: f64) -> Retained<PassThroughView> {
    let mtm = list.mtm();
    // SAFETY: PassThroughView subclasses NSView and is usable after init.
    let overlay: Retained<PassThroughView> =
        unsafe { msg_send![PassThroughView::alloc(mtm), init] };
    let frame = list_rect(list, top, top + height);
    overlay.setFrame(frame);
    overlay.setClipsToBounds(true);
    // Layers now, so the slide can be added to them before the next display.
    overlay.setWantsLayer(true);
    list.addSubview(&overlay);
    overlay
}

/// Shows `image` from its top in `overlay`, at the overlay's top and cut to `height`.
fn add_image(overlay: &NSView, image: &NSImage, height: f64) -> Retained<NSImageView> {
    let size = overlay.bounds().size;
    let view = NSImageView::imageViewWithImage(image, overlay.mtm());
    view.setImageScaling(NSImageScaling::ScaleNone);
    view.setImageAlignment(NSImageAlignment::AlignTop);
    view.setClipsToBounds(true);
    view.setWantsLayer(true);
    view.setFrame(NSRect::new(
        NSPoint::new(0.0, size.height - height),
        NSSize::new(size.width, height),
    ));
    overlay.addSubview(&view);
    view
}

/// Shown amount of a slide from `from` to `to` at `progress` (0 to 1) through its duration.
fn shown_at(from: f64, to: f64, progress: f64) -> f64 {
    from + (to - from) * ease_in_out(progress.clamp(0.0, 1.0))
}

/// Core Animation's `easeInEaseOut` curve (the cubic Bézier through (0.42, 0) and (0.58, 1)) at
/// `progress`.
fn ease_in_out(progress: f64) -> f64 {
    let bezier = |t: f64, p1: f64, p2: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = f64::midpoint(low, high);
        if bezier(mid, 0.42, 0.58) < progress {
            low = mid;
        } else {
            high = mid;
        }
    }
    bezier(f64::midpoint(low, high), 0.0, 1.0)
}

/// The chevron's turn in degrees, counterclockwise, when `shown` (0 to 1) of the part shows. It
/// already shows the symbol of the state the part is going to.
fn chevron_turn(opening: bool, shown: f64) -> f64 {
    if opening {
        90.0 * (1.0 - shown)
    } else {
        -90.0 * shown
    }
}

fn timing_function() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"CAMediaTimingFunction")?;
    let name = NSString::from_str("easeInEaseOut");
    // SAFETY: functionWithName: takes one of the timing function names and returns a function.
    unsafe { msg_send![class, functionWithName: &*name] }
}

/// Adds an animation of `path` through `values` to `view`'s layer, held at the last value until
/// removed.
fn animate(view: &NSView, key: &str, path: &str, values: &[Retained<AnyObject>], duration: f64) {
    let Some(layer) = view.layer() else {
        return;
    };
    let Some(class) = AnyClass::get(c"CAKeyframeAnimation") else {
        return;
    };
    let path = NSString::from_str(path);
    let key = NSString::from_str(key);
    let values = NSArray::from_retained_slice(values);
    let timing = timing_function();
    // SAFETY: Calls CAKeyframeAnimation's class and setter methods with correctly typed
    // arguments; the layer copies the animation in addAnimation:forKey:.
    unsafe {
        let animation: Retained<AnyObject> = msg_send![class, animationWithKeyPath: &*path];
        let () = msg_send![&*animation, setValues: &*values];
        let () = msg_send![&*animation, setDuration: duration];
        if let Some(timing) = &timing {
            let () = msg_send![&*animation, setTimingFunction: &**timing];
        }
        let forwards = NSString::from_str("forwards");
        let () = msg_send![&*animation, setFillMode: &*forwards];
        let () = msg_send![&*animation, setRemovedOnCompletion: false];
        let () = msg_send![&*layer, addAnimation: &*animation, forKey: &*key];
    }
}

fn remove_animation(view: &NSView, key: &str) {
    if let Some(layer) = view.layer() {
        let key = NSString::from_str(key);
        // SAFETY: Passes an NSString to CALayer's removeAnimationForKey:.
        let () = unsafe { msg_send![&*layer, removeAnimationForKey: &*key] };
    }
}

fn number(value: f64) -> Retained<AnyObject> {
    Retained::into_super(Retained::into_super(Retained::into_super(
        NSNumber::new_f64(value),
    )))
}

/// Moves `view` down by `from` to `to` points from where it is laid out.
fn slide(view: &NSView, from: f64, to: f64, duration: f64) {
    // SAFETY: Reads the superview, retained only for the check.
    let flipped = unsafe { view.superview() }.is_some_and(|s| s.isFlipped());
    let sign = if flipped { 1.0 } else { -1.0 };
    animate(
        view,
        SLIDE_KEY,
        "transform.translation.y",
        &[number(sign * from), number(sign * to)],
        duration,
    );
}

/// The part's opacity when `shown` (0 to 1) of it shows.
fn fade_opacity(shown: f64) -> f64 {
    ((shown - FADE_START) / (FADE_END - FADE_START)).clamp(0.0, 1.0)
}

/// Fades `view` with the part showing from `from` to `to` (0 to 1), in step with its slide.
fn fade(view: &NSView, from: f64, to: f64, duration: f64) {
    let values: Vec<Retained<AnyObject>> = (0..=MOTION_STEPS)
        .map(|step| {
            let shown = from + (to - from) * f64::from(step) / f64::from(MOTION_STEPS);
            number(fade_opacity(shown))
        })
        .collect();
    animate(view, FADE_KEY, "opacity", &values, duration);
}

/// Keeps `view` out of sight for `duration`, while an image of it shows instead.
fn hide(view: &NSView, duration: f64) {
    animate(
        view,
        HIDE_KEY,
        "opacity",
        &[number(0.0), number(0.0)],
        duration,
    );
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CATransform3D([f64; 16]);

// SAFETY: Sixteen CGFloats, which is how QuartzCore lays out `CATransform3D`.
unsafe impl Encode for CATransform3D {
    const ENCODING: Encoding = Encoding::Struct(
        "CATransform3D",
        &[
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
            Encoding::Double,
        ],
    );
}

/// A turn by `degrees` counterclockwise around (`x`, `y`), in a layer whose y axis points up.
fn rotation(degrees: f64, x: f64, y: f64) -> CATransform3D {
    let (sin, cos) = degrees.to_radians().sin_cos();
    CATransform3D([
        cos,
        sin,
        0.0,
        0.0,
        -sin,
        cos,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        x - x * cos + y * sin,
        y - x * sin - y * cos,
        0.0,
        1.0,
    ])
}

/// Turns `chevron` from `from` to `to` degrees counterclockwise around its center.
fn turn(chevron: &NSImageView, from: f64, to: f64, duration: f64) {
    let Some(class) = AnyClass::get(c"NSValue") else {
        return;
    };
    let size = chevron.bounds().size;
    // SAFETY: Reads the superview, retained only for the check.
    let flipped = unsafe { chevron.superview() }.is_some_and(|s| s.isFlipped());
    let sign = if flipped { -1.0 } else { 1.0 };
    let values: Vec<Retained<AnyObject>> = (0..=MOTION_STEPS)
        .filter_map(|step| {
            let degrees = from + (to - from) * f64::from(step) / f64::from(MOTION_STEPS);
            let transform = rotation(sign * degrees, size.width / 2.0, size.height / 2.0);
            // SAFETY: valueWithCATransform3D: wraps a CATransform3D passed by value.
            unsafe { msg_send![class, valueWithCATransform3D: transform] }
        })
        .collect();
    animate(chevron, TURN_KEY, "transform", &values, duration);
}

#[cfg(test)]
mod tests {
    use super::{chevron_turn, ease_in_out, rotation, shown_at};

    #[test]
    fn the_part_is_clear_when_hidden_and_opaque_when_shown() {
        assert!(super::fade_opacity(0.0).abs() < 1e-9);
        assert!((super::fade_opacity(1.0) - 1.0).abs() < 1e-9);
        let half = super::fade_opacity(0.5);
        assert!(half > 0.0 && half < 1.0);
    }

    #[test]
    fn the_curve_starts_and_ends_slowly() {
        assert!(ease_in_out(0.0).abs() < 1e-6);
        assert!((ease_in_out(1.0) - 1.0).abs() < 1e-6);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-6);
        assert!(ease_in_out(0.1) < 0.1);
        assert!(ease_in_out(0.9) > 0.9);
    }

    #[test]
    fn a_slide_turned_back_starts_where_the_last_one_was() {
        assert!((shown_at(0.0, 100.0, 0.5) - 50.0).abs() < 1e-6);
        assert!((shown_at(40.0, 0.0, 0.0) - 40.0).abs() < 1e-6);
        assert!(shown_at(40.0, 0.0, 2.0).abs() < 1e-6);
        assert!((shown_at(0.0, 100.0, -1.0)).abs() < 1e-6);
    }

    #[test]
    fn the_chevron_turns_a_quarter_to_its_new_symbol() {
        assert!((chevron_turn(true, 0.0) - 90.0).abs() < 1e-9);
        assert!(chevron_turn(true, 1.0).abs() < 1e-9);
        assert!(chevron_turn(false, 1.0) + 90.0 < 1e-9);
        assert!(chevron_turn(false, 0.0).abs() < 1e-9);
        // Halfway back from opening and halfway into closing look the same.
        let symbol_down = chevron_turn(true, 0.5);
        let symbol_right = chevron_turn(false, 0.5);
        assert!((symbol_down - (symbol_right + 90.0)).abs() < 1e-9);
    }

    #[test]
    fn the_chevron_turns_around_its_center() {
        let t = rotation(90.0, 6.0, 4.0).0;
        let (x, y) = (6.0, 4.0);
        let moved_x = x * t[0] + y * t[4] + t[12];
        let moved_y = x * t[1] + y * t[5] + t[13];
        assert!((moved_x - x).abs() < 1e-9 && (moved_y - y).abs() < 1e-9);
    }
}
