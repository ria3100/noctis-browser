// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reordering spaces within their profile: Move Up and Move Down in the menus, dragging a space's
//! dot along the row at the bottom of the sidebar, and dragging a header of the all-spaces view.
//!
//! A drag changes only what is on screen until the mouse is released, when the space moves once.
//! Esc, releasing far from the row or list, or a change to the profile's spaces meanwhile puts
//! everything back.
//!
//! A header drag moves an image of the header with the pointer and marks with a line the border
//! between spaces where it will go; the space's rows stay in place, since a space with many tabs
//! would be too tall to move.

use std::ptr::NonNull;

use block2::RcBlock;
use noctis_core::space_nav::StripEntry;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAnimationContext, NSBox, NSBoxType, NSEvent, NSImage, NSImageView,
    NSStackViewSpacingUseDefault, NSTitlePosition, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::WindowController;
use super::press_drag::{self, Axis, Drag, Press};
use super::spaces::SpaceHeaderView;
use super::tab_drag::TAB_MOVE_ANIMATION_DURATION;
use crate::space::{self, Direction, ProfileId, SpaceId};
use crate::ui::hover::pointer_over;
use crate::ui::icon_button::IconButton;
use crate::ui::tokens::color;
use crate::ui::{animation_duration, is_same_object};

/// Releasing farther than this from the row of dots, or from the tab list for a header, cancels.
const CANCEL_DISTANCE: f64 = 40.0;
/// Opacity of the dragged image while releasing would cancel.
const CANCELLING_ALPHA: f64 = 0.4;
/// Opacity of the header being dragged, left in its place.
const DRAGGED_HEADER_ALPHA: f64 = 0.4;
const MARKER_HEIGHT: f64 = 2.0;
/// Distance from either end of the row of dots within which a drag scrolls it.
const STRIP_EDGE: f64 = 16.0;
/// How far the row of dots scrolls per update while the pointer is at an end.
const STRIP_SCROLL_STEP: f64 = 6.0;
/// Movement within this distance still counts as a click on a header.
const CLICK_SLOP: f64 = 4.0;

/// Moves `space` to `position` among its profile's spaces and updates every window and menu.
/// External agents that connect without naming a space keep the space they connected to.
pub(crate) fn move_space(space: &SpaceId, position: usize) {
    let agents_default = crate::agent::clients::default_space();
    if !space::move_within_profile(space, position) {
        return;
    }
    if crate::agent::clients::default_space() != agents_default {
        crate::agent::clients::set_default_space(&agents_default);
    }
    super::spaces::spaces_changed();
}

/// Moves `space` to `position` if its profile's spaces are still `order` (as a drag saw them).
pub(crate) fn move_space_in_order(space: &SpaceId, position: usize, order: &[String]) {
    let unchanged = space::profile_of(space).is_some_and(|profile| {
        order_of(&profile)
            .iter()
            .map(SpaceId::as_str)
            .eq(order.iter().map(String::as_str))
    });
    if unchanged {
        move_space(space, position);
    }
}

/// The position `space` takes when moved one place toward `direction`; `None` at the end of
/// its profile's spaces.
fn neighbor_position(space: &SpaceId, direction: Direction) -> Option<usize> {
    let (position, count) = space::position_in_profile(space)?;
    match direction {
        Direction::Previous => position.checked_sub(1),
        Direction::Next => Some(position + 1).filter(|next| *next < count),
    }
}

pub(crate) fn can_move(space: &SpaceId, direction: Direction) -> bool {
    neighbor_position(space, direction).is_some()
}

pub(crate) fn move_space_by(space: &SpaceId, direction: Direction) {
    if let Some(position) = neighbor_position(space, direction) {
        move_space(space, position);
    }
}

/// The IDs of `profile`'s spaces, in order.
fn order_of(profile: &ProfileId) -> Vec<SpaceId> {
    space::spaces_of(profile)
        .into_iter()
        .map(|s| s.id)
        .collect()
}

/// An image of `view` placed over it in `container`.
fn snapshot(view: &NSView, container: &NSView) -> Option<Retained<NSImageView>> {
    let bounds = view.bounds();
    let bitmap = view.bitmapImageRepForCachingDisplayInRect(bounds)?;
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &bitmap);
    let image = NSImage::initWithSize(NSImage::alloc(), bounds.size);
    image.addRepresentation(&bitmap);
    let snapshot = NSImageView::imageViewWithImage(&image, view.mtm());
    snapshot.setFrame(view.convertRect_toView(bounds, Some(container)));
    container.addSubview(&snapshot);
    Some(snapshot)
}

/// Whether `event` is farther than [`CANCEL_DISTANCE`] outside `view`.
fn far_from(view: &NSView, event: &NSEvent) -> bool {
    let point = view.convertPoint_fromView(event.locationInWindow(), None);
    let bounds = view.bounds();
    let outside =
        |value: f64, start: f64, length: f64| (start - value).max(value - start - length).max(0.0);
    let dx = outside(point.x, bounds.origin.x, bounds.size.width);
    let dy = outside(point.y, bounds.origin.y, bounds.size.height);
    dx.hypot(dy) > CANCEL_DISTANCE
}

/// Runs `changes` animated like moving tab rows.
fn animate(changes: impl Fn() + 'static) {
    let block = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes a context that is valid during the animation.
        let context = unsafe { context.as_ref() };
        context.setDuration(animation_duration(TAB_MOVE_ANIMATION_DURATION));
        context.setAllowsImplicitAnimation(true);
        changes();
    });
    NSAnimationContext::runAnimationGroup(&block);
}

/// Dragging a space's dot. The profile's other dots make room where it would go.
struct DotDrag {
    controller: Retained<WindowController>,
    button: Retained<IconButton>,
    space: SpaceId,
    profile: ProfileId,
    /// The profile's spaces when the press began.
    order: Vec<SpaceId>,
    /// The row's entries when the press began.
    arranged: Vec<StripEntry>,
    /// The profile's dots as the press began, and where the first is among the row's views.
    group: Vec<Retained<IconButton>>,
    first: usize,
    /// Whether the row has a gap after the profile's last dot.
    gap_after: bool,
    /// Centers of the profile's places along the row's document.
    slots: Vec<f64>,
    from: usize,
    to: usize,
    snapshot: Option<Retained<NSImageView>>,
    /// From the image's leading edge to the pointer.
    grab: f64,
}

impl DotDrag {
    fn unchanged(&self) -> bool {
        self.unchanged_row() && order_of(&self.profile) == self.order
    }

    fn unchanged_row(&self) -> bool {
        self.controller
            .ivars()
            .space_strip
            .get()
            .is_some_and(|strip| *strip.arranged.borrow() == self.arranged)
    }

    /// Shows the profile's dots with the dragged one at `to`.
    fn arrange(&self, to: usize) {
        let Some(strip) = self.controller.ivars().space_strip.get() else {
            return;
        };
        let mut group = self.group.clone();
        let dragged = group.remove(self.from);
        group.insert(to, dragged);
        for button in &group {
            strip.stack.removeArrangedSubview(button);
        }
        for (offset, button) in group.iter().enumerate() {
            strip
                .stack
                .insertArrangedSubview_atIndex(button, (self.first + offset).cast_signed());
            strip
                .stack
                .setCustomSpacing_afterView(NSStackViewSpacingUseDefault, button);
        }
        if self.gap_after
            && let Some(last) = group.last()
        {
            strip
                .stack
                .setCustomSpacing_afterView(super::space_strip::PROFILE_GAP, last);
        }
        if let Some(document) = strip.scroll.documentView() {
            animate(move || document.layoutSubtreeIfNeeded());
        }
    }

    /// Scrolls the row while the pointer is near either end of it.
    fn scroll_at_ends(&self, event: &NSEvent) {
        let Some(strip) = self.controller.ivars().space_strip.get() else {
            return;
        };
        let Some(document) = strip.scroll.documentView() else {
            return;
        };
        let clip = strip.scroll.contentView();
        let visible = clip.bounds();
        let x = clip.convertPoint_fromView(event.locationInWindow(), None).x;
        let room = (document.frame().size.width - visible.size.width).max(0.0);
        let step = if x < visible.origin.x + STRIP_EDGE {
            -STRIP_SCROLL_STEP
        } else if x > visible.origin.x + visible.size.width - STRIP_EDGE {
            STRIP_SCROLL_STEP
        } else {
            return;
        };
        let target = (visible.origin.x + step).clamp(0.0, room);
        if (target - visible.origin.x).abs() > f64::EPSILON {
            clip.scrollToPoint(NSPoint::new(target, visible.origin.y));
            strip.scroll.reflectScrolledClipView(&clip);
        }
    }
}

impl Drag for DotDrag {
    fn begin(&mut self, start: NSPoint) -> bool {
        let Some(strip) = self.controller.ivars().space_strip.get() else {
            return false;
        };
        let Some(document) = strip.scroll.documentView() else {
            return false;
        };
        let Some(image) = snapshot(&self.button, &document) else {
            return false;
        };
        let x = document.convertPoint_fromView(start, None).x;
        self.grab = x - image.frame().origin.x;
        self.button.setAlphaValue(0.0);
        self.snapshot = Some(image);
        true
    }

    fn update(&mut self, event: &NSEvent) -> bool {
        if !self.unchanged() {
            return false;
        }
        self.scroll_at_ends(event);
        let (Some(strip), Some(snapshot)) =
            (self.controller.ivars().space_strip.get(), &self.snapshot)
        else {
            return false;
        };
        let Some(document) = strip.scroll.documentView() else {
            return false;
        };
        let frame = snapshot.frame();
        let half = frame.size.width / 2.0;
        let (Some(low), Some(high)) = (
            self.slots.iter().copied().reduce(f64::min),
            self.slots.iter().copied().reduce(f64::max),
        ) else {
            return false;
        };
        let x = document
            .convertPoint_fromView(event.locationInWindow(), None)
            .x;
        // `clamp` panics if min > max, so use max/min.
        let leading = (x - self.grab).max(low - half).min(high - half);
        snapshot.setFrameOrigin(NSPoint::new(leading, frame.origin.y));
        snapshot.setAlphaValue(if far_from(&strip.scroll, event) {
            CANCELLING_ALPHA
        } else {
            1.0
        });
        let center = leading + half;
        let to = self
            .slots
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - center).abs().total_cmp(&(b.1 - center).abs()))
            .map_or(self.to, |(index, _)| index);
        if to != self.to {
            self.to = to;
            self.arrange(to);
        }
        true
    }

    fn finish(&mut self, event: &NSEvent) {
        let cancels = self
            .controller
            .ivars()
            .space_strip
            .get()
            .is_none_or(|strip| far_from(&strip.scroll, event));
        if cancels || self.to == self.from {
            self.cancel();
            return;
        }
        if let Some(snapshot) = self.snapshot.take() {
            snapshot.removeFromSuperview();
        }
        self.button.setAlphaValue(1.0);
        move_space(&self.space, self.to);
    }

    fn cancel(&mut self) {
        if let Some(snapshot) = self.snapshot.take() {
            snapshot.removeFromSuperview();
        }
        self.button.setAlphaValue(1.0);
        // A row rebuilt meanwhile is already right.
        if self.to != self.from && self.unchanged_row() {
            self.to = self.from;
            self.arrange(self.from);
        }
    }
}

/// Dragging a header of the all-spaces view.
struct HeaderDrag {
    controller: Retained<WindowController>,
    header: Retained<SpaceHeaderView>,
    space: SpaceId,
    profile: ProfileId,
    /// The profile's spaces when the press began.
    order: Vec<SpaceId>,
    from: usize,
    snapshot: Option<Retained<NSImageView>>,
    marker: Option<Retained<NSBox>>,
    /// From the image's top to the pointer.
    grab: f64,
    /// Where the space would go.
    to: usize,
}

impl HeaderDrag {
    /// The borders between the profile's spaces in the list's document, from above the first to
    /// below the last: the top of the first header, the middle of the gap above each other one,
    /// and the bottom of the list.
    fn borders(&self, document: &NSView) -> Vec<f64> {
        let ivars = self.controller.ivars();
        let headers = ivars.space_headers.borrow();
        let frame = |view: &NSView| view.convertRect_toView(view.bounds(), Some(document));
        let bottom_of = |view: &NSView| {
            let frame = frame(view);
            frame.origin.y + frame.size.height
        };
        let shown: Vec<Retained<NSView>> = ivars.tab_list.get().map_or_else(Vec::new, |list| {
            list.arrangedSubviews()
                .iter()
                .filter(|view| !view.isHidden())
                .collect()
        });
        let mut borders = Vec::new();
        for (index, id) in self.order.iter().enumerate() {
            let Some(header) = headers.iter().find(|h| h.id == *id) else {
                continue;
            };
            let top = frame(&header.view).origin.y;
            let above = shown
                .iter()
                .position(|view| is_same_object(&**view, &*header.view))
                .and_then(|position| position.checked_sub(1))
                .filter(|_| index > 0)
                .map(|position| bottom_of(&shown[position]));
            borders.push(above.map_or(top, |above| f64::midpoint(above, top)));
        }
        borders.extend(shown.iter().map(|view| bottom_of(view)).reduce(f64::max));
        borders
    }

    fn scroll_view(&self) -> Option<Retained<NSView>> {
        let document = self.controller.ivars().tab_list_document.get()?;
        document.enclosingScrollView().map(Retained::into_super)
    }
}

impl Drag for HeaderDrag {
    fn begin(&mut self, start: NSPoint) -> bool {
        self.controller.stop_list_motion();
        let Some(document) = self.controller.ivars().tab_list_document.get() else {
            return false;
        };
        let Some(image) = snapshot(&self.header, document) else {
            return false;
        };
        let y = document.convertPoint_fromView(start, None).y;
        self.grab = y - image.frame().origin.y;
        let marker = NSBox::new(self.controller.mtm());
        marker.setBoxType(NSBoxType::Custom);
        marker.setTitlePosition(NSTitlePosition::NoTitle);
        marker.setBorderWidth(0.0);
        marker.setCornerRadius(MARKER_HEIGHT / 2.0);
        // The headers' gray at full strength, so it stands out in the gaps; a fill made from it with
        // `label_fill_color` would be blended lighter by the sidebar's backdrop in the light theme.
        marker.setFillColor(&color::text());
        marker.setHidden(true);
        document.addSubview(&marker);
        self.header.setAlphaValue(DRAGGED_HEADER_ALPHA);
        self.snapshot = Some(image);
        self.marker = Some(marker);
        true
    }

    fn update(&mut self, event: &NSEvent) -> bool {
        let still_there = self
            .controller
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .any(|h| is_same_object(&*h.view, &*self.header));
        if !still_there || order_of(&self.profile) != self.order {
            return false;
        }
        let (Some(document), Some(snapshot), Some(marker)) = (
            self.controller.ivars().tab_list_document.get(),
            &self.snapshot,
            &self.marker,
        ) else {
            return false;
        };
        document.autoscroll(event);
        let borders = self.borders(document);
        let (Some(top), Some(bottom)) = (
            borders.iter().copied().reduce(f64::min),
            borders.iter().copied().reduce(f64::max),
        ) else {
            return false;
        };
        let frame = snapshot.frame();
        let half = frame.size.height / 2.0;
        let y = document
            .convertPoint_fromView(event.locationInWindow(), None)
            .y;
        // The document is flipped: y grows downward. `clamp` panics if min > max.
        let image_top = (y - self.grab).max(top - half).min(bottom - half);
        snapshot.setFrameOrigin(NSPoint::new(frame.origin.x, image_top));
        let cancelling = self
            .scroll_view()
            .is_some_and(|view| far_from(&view, event));
        snapshot.setAlphaValue(if cancelling { CANCELLING_ALPHA } else { 1.0 });
        let center = image_top + half;
        let nearest = borders
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - center).abs().total_cmp(&(b.1 - center).abs()));
        let Some((border, border_y)) = nearest else {
            return false;
        };
        self.to = if border > self.from {
            border - 1
        } else {
            border
        };
        marker.setHidden(self.to == self.from || cancelling);
        marker.setFrame(NSRect::new(
            NSPoint::new(frame.origin.x, border_y - MARKER_HEIGHT / 2.0),
            NSSize::new(frame.size.width, MARKER_HEIGHT),
        ));
        true
    }

    fn finish(&mut self, event: &NSEvent) {
        let cancels = self.scroll_view().is_none_or(|view| far_from(&view, event));
        let to = self.to;
        let moves = !cancels && to != self.from;
        self.cancel();
        if moves {
            move_space(&self.space, to);
        }
    }

    fn cancel(&mut self) {
        if let Some(snapshot) = self.snapshot.take() {
            snapshot.removeFromSuperview();
        }
        if let Some(marker) = self.marker.take() {
            marker.removeFromSuperview();
        }
        self.header.setAlphaValue(1.0);
    }
}

/// A press on a space's dot, unless Control is held (which opens its menu).
pub(crate) fn press_space_dot(button: &IconButton, event: &NSEvent) -> bool {
    !event
        .modifierFlags()
        .contains(objc2_app_kit::NSEventModifierFlags::Control)
        && super::controller_for_view(button).is_some_and(|app| app.press_space_dot(button, event))
}

impl WindowController {
    /// A press on a space's dot: a drag along the row moves the space among its profile's
    /// others, and a click selects it. Returns false for a dot that cannot be dragged (a
    /// profile's, or the only space of its profile), which then behaves as a plain button.
    pub(crate) fn press_space_dot(&self, button: &IconButton, event: &NSEvent) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let Some(mut drag) = self.dot_drag(button) else {
            return false;
        };
        button.highlight(true);
        let press = press_drag::follow(window, event, Axis::Horizontal, &mut drag);
        button.highlight(false);
        if matches!(press, Press::Click(_))
            && pointer_over(button)
            && let Ok(position) = usize::try_from(button.tag())
        {
            self.space_strip_pressed(position);
        }
        button.sync_hover();
        true
    }

    fn dot_drag(&self, button: &IconButton) -> Option<DotDrag> {
        let strip = self.ivars().space_strip.get()?;
        let items = strip.items.borrow();
        let item = items
            .iter()
            .find(|item| is_same_object(&*item.dot.button, button))?;
        let StripEntry::Space(space) = &item.entry else {
            return None;
        };
        let profile = space::profile_of(space)?;
        let order = order_of(&profile);
        let from = order.iter().position(|id| id == space)?;
        if order.len() < 2 {
            return None;
        }
        let group: Vec<Retained<IconButton>> = order
            .iter()
            .filter_map(|id| {
                items
                    .iter()
                    .find(|item| item.entry == StripEntry::Space(id.clone()))
                    .map(|item| item.dot.button.clone())
            })
            .collect();
        if group.len() != order.len() {
            return None;
        }
        let arranged = strip.stack.arrangedSubviews();
        let first = arranged
            .iter()
            .position(|view| is_same_object(&*view, &*group[0]))?;
        let document = strip.scroll.documentView()?;
        let slots = group
            .iter()
            .map(|button| {
                let frame = button.convertRect_toView(button.bounds(), Some(&document));
                frame.origin.x + frame.size.width / 2.0
            })
            .collect();
        let last = group.last()?;
        #[expect(
            clippy::float_cmp,
            reason = "NSStackViewSpacingUseDefault is a marker value"
        )]
        let gap_after = strip.stack.customSpacingAfterView(last) != NSStackViewSpacingUseDefault;
        Some(DotDrag {
            controller: self.retain(),
            button: group[from].clone(),
            space: space.clone(),
            profile,
            order,
            arranged: strip.arranged.borrow().clone(),
            group,
            first,
            gap_after,
            slots,
            from,
            to: from,
            snapshot: None,
            grab: 0.0,
        })
    }

    /// A press on a header of the all-spaces view: a drag up or down moves the space among its
    /// profile's others, and a click does what clicking the header does. Returns false for a
    /// header that cannot be dragged.
    pub(crate) fn press_space_header(&self, view: &SpaceHeaderView, event: &NSEvent) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let Some(mut drag) = self.header_drag(view) else {
            return false;
        };
        let start = event.locationInWindow();
        match press_drag::follow(window, event, Axis::Vertical, &mut drag) {
            Press::Click(end)
                if (end.x - start.x).hypot(end.y - start.y) <= CLICK_SLOP && pointer_over(view) =>
            {
                self.space_header_pressed(view);
            }
            _ => {}
        }
        self.refresh_sidebar_hover();
        true
    }

    fn header_drag(&self, view: &SpaceHeaderView) -> Option<HeaderDrag> {
        if self.is_private() || !self.shows_all_spaces() {
            return None;
        }
        let space = self
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view) && h.drags())
            .map(|h| h.id.clone())?;
        let profile = space::profile_of(&space)?;
        let order = order_of(&profile);
        let from = order.iter().position(|id| *id == space)?;
        if order.len() < 2 {
            return None;
        }
        Some(HeaderDrag {
            controller: self.retain(),
            header: view.retain(),
            space,
            profile,
            order,
            from,
            snapshot: None,
            marker: None,
            grab: 0.0,
            to: from,
        })
    }
}
