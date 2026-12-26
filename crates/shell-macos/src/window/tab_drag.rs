// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reordering sidebar tabs by drag, and moving them in and out of folders.
//!
//! The tab moves to whichever target is nearest the center of the dragged row's snapshot:
//! - a tab row: that position and that row's folder (or out of folders)
//! - a folder header: the top of that folder, expanding it if collapsed
//! - the end of the list: out of folders, to the end of the space
//! - the other row of the Split View pair: swaps left and right
//! - outside the Split View pair: ends Split View and moves there
//! - dropped onto the middle of another row: forms a Split View (that tab left, dragged tab
//!   right). The row is outlined while hovered; other rows shift only once the snapshot's
//!   center passes their middle.
//!
//! Pinned tabs reorder only among pinned tabs and never enter folders.
//!
//! Dragging a tab onto the left or right edge of the page forms a Split View with the tab that was
//! shown before the drag, the dragged tab on that side.

use noctis_core::split_pairs::Pair;
use noctis_core::tab_layout::{Placement, Section};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSBox, NSBoxType, NSEvent, NSImage, NSImageView, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::app::save_all_sessions;
use crate::swift_ui::contract::{SidebarDrop, TabDrop};
use crate::ui::animation_duration;
use crate::ui::tokens::{color, fill, motion, radius};
use crate::window::sidebar::{TAB_ROW_HEIGHT, TabRowView};
use crate::window::sidebar_swift::{tab_key, tab_of_key};
use crate::window::{TabId, WindowController};

#[derive(Clone, PartialEq, Debug)]
enum DropTarget {
    /// Index into `tabs`.
    Row(usize),
    Folder(String),
    End,
}

pub(crate) struct TabDrag {
    pub(crate) id: TabId,
    pub(crate) start_y: f64,
    /// Image of the row that follows the cursor; `None` until the drag starts moving.
    pub(crate) snapshot: Option<Retained<NSImageView>>,
    /// Distance from the snapshot's top to the grab point, in list coordinates.
    pub(crate) grab_offset: f64,
    /// Row hovered in its middle; dropping forms a Split View with it.
    pub(crate) merge: Option<TabId>,
    /// Tab shown before the drag, paired with the dragged tab when dropped on a page edge.
    pub(crate) previous: Option<TabId>,
    /// Page edge under the cursor (`true` for the right), with the highlight shown over that half.
    pub(crate) edge: Option<(bool, Retained<NSBox>)>,
    /// How the tabs were when a drag in the Swift list began, to go back to with Esc.
    origin: Option<Origin>,
}

struct Origin {
    arrangement: Vec<(TabId, Section)>,
    /// The pair the dragged tab was in.
    pair: Option<Pair<TabId>>,
}

/// Vertical movement (pt) after which a press becomes a drag.
pub(crate) const TAB_DRAG_THRESHOLD: f64 = 4.0;

/// Seconds; used for rows shifting during the drag and the dropped row settling.
pub(crate) const TAB_MOVE_ANIMATION_DURATION: f64 = motion::SHORT;

/// Snapshot center within this distance (pt) of another row's center counts as hovering it.
const TAB_MERGE_ZONE: f64 = TAB_ROW_HEIGHT / 4.0;

const TAB_MERGE_BORDER_WIDTH: f64 = 2.0;

/// Part of the page width, at each side, where dropping a tab forms a Split View.
const PAGE_EDGE_FRACTION: f64 = 0.2;

const PAGE_EDGE_HIGHLIGHT_RADIUS: f64 = radius::PANEL;

impl WindowController {
    pub(crate) fn begin_tab_drag(&self, row: &TabRowView, event: &NSEvent) {
        self.stop_list_motion();
        let index = self
            .ivars()
            .tab_rows
            .borrow()
            .iter()
            .position(|r| std::ptr::eq(&raw const *r.background, row));
        let Some(id) = index.and_then(|i| self.ivars().tabs.borrow().get(i).map(|t| t.id)) else {
            return;
        };
        self.ivars().tab_drag.replace(Some(TabDrag {
            id,
            start_y: event.locationInWindow().y,
            snapshot: None,
            grab_offset: 0.0,
            merge: None,
            previous: self.active_tab().filter(|active| *active != id),
            edge: None,
            origin: None,
        }));
        self.activate_tab(id);
    }

    /// Moves the snapshot with the cursor and moves the tab to the nearest target; other rows
    /// animate into the freed space.
    pub(crate) fn continue_tab_drag(&self, event: &NSEvent) {
        let (Some(tab_list), Some(document)) = (
            self.ivars().tab_list.get(),
            self.ivars().tab_list_document.get(),
        ) else {
            return;
        };
        if self.track_page_edge(event) {
            return;
        }
        // Autoscrolls when the cursor nears the edge of a scrolling list.
        document.autoscroll(event);
        let point = document.convertPoint_fromView(event.locationInWindow(), None);

        let mut guard = self.ivars().tab_drag.borrow_mut();
        let Some(drag) = guard.as_mut() else {
            return;
        };
        let Some(from) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .position(|t| t.id == drag.id)
        else {
            return;
        };
        // Rows should match `tabs` one to one, but use `get` so a mismatch doesn't panic.
        let row_frame = |index: usize| {
            let rows = self.ivars().tab_rows.borrow();
            let row = &rows.get(index)?.background;
            Some(row.convertRect_toView(row.bounds(), Some(document)))
        };

        if drag.snapshot.is_none() {
            if (event.locationInWindow().y - drag.start_y).abs() < TAB_DRAG_THRESHOLD {
                return;
            }
            let Some(frame) = row_frame(from) else {
                return;
            };
            let rows = self.ivars().tab_rows.borrow();
            let Some(row) = rows.get(from).map(|r| &r.background) else {
                return;
            };
            let bounds = row.bounds();
            let Some(bitmap) = row.bitmapImageRepForCachingDisplayInRect(bounds) else {
                return;
            };
            row.cacheDisplayInRect_toBitmapImageRep(bounds, &bitmap);
            let image = NSImage::initWithSize(NSImage::alloc(), bounds.size);
            image.addRepresentation(&bitmap);
            let snapshot = NSImageView::imageViewWithImage(&image, self.mtm());
            snapshot.setFrame(frame);
            document.addSubview(&snapshot);
            row.setAlphaValue(0.0);
            drag.grab_offset = point.y - frame.origin.y;
            drag.snapshot = Some(snapshot);
        }
        let Some(snapshot) = &drag.snapshot else {
            return;
        };

        // Follow the cursor, clamped to the range of targets.
        let targets = self.drop_targets(from, document);
        let (Some(top), Some(bottom), Some(first)) = (
            targets.iter().map(|(y, _)| *y).reduce(f64::min),
            targets.iter().map(|(y, _)| *y).reduce(f64::max),
            row_frame(from),
        ) else {
            return;
        };
        let half = first.size.height / 2.0;
        // `clamp` panics if min > max, so use max/min.
        let y = (point.y - drag.grab_offset)
            .max(top - half)
            .min(bottom - half);
        snapshot.setFrameOrigin(NSPoint::new(first.origin.x, y));

        let id = drag.id;
        let (target, merge) = self.choose_drop(id, from, targets, y + half, first.origin.y + half);
        let previous = std::mem::replace(&mut drag.merge, merge);
        drop(guard);
        if previous != merge {
            self.mark_merge_target(previous, false);
            self.mark_merge_target(merge, true);
        }
        if let Some(target) = target
            && self.move_dragged_tab(id, from, &target)
        {
            self.refresh_tab_list();
            let tab_list_for_animation = tab_list.retain();
            let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
                // SAFETY: AppKit passes a context that is valid during the animation.
                let context = unsafe { context.as_ref() };
                context.setDuration(animation_duration(TAB_MOVE_ANIMATION_DURATION));
                context.setAllowsImplicitAnimation(true);
                tab_list_for_animation.layoutSubtreeIfNeeded();
            });
            NSAnimationContext::runAnimationGroup(&changes);
        }
    }

    /// Picks the target nearest the snapshot center `center` (`slot` is the dragged row's center).
    /// Returns the move target and the hovered tab for a Split View. Over another row's middle the
    /// tab doesn't move; it moves once past the middle. The Split View partner swaps immediately.
    fn choose_drop(
        &self,
        id: TabId,
        from: usize,
        targets: Vec<(f64, DropTarget)>,
        center: f64,
        slot: f64,
    ) -> (Option<DropTarget>, Option<TabId>) {
        let nearest = targets
            .into_iter()
            .min_by(|a, b| (a.0 - center).abs().total_cmp(&(b.0 - center).abs()));
        match nearest {
            Some((row_y, DropTarget::Row(index))) if index != from => {
                let other = self.ivars().tabs.borrow().get(index).map(|t| t.id);
                let partner = other.is_some() && self.split_partner_of(id) == other;
                let passed = (row_y - slot).signum() == (center - row_y).signum();
                let pairs = other.is_some_and(|other| self.can_pair(id, other));
                if !partner && (center - row_y).abs() <= TAB_MERGE_ZONE {
                    (None, other.filter(|_| pairs))
                } else if partner || passed {
                    (Some(DropTarget::Row(index)), None)
                } else {
                    (None, None)
                }
            }
            other => (other.map(|(_, target)| target), None),
        }
    }

    fn mark_merge_target(&self, id: Option<TabId>, on: bool) {
        let Some(id) = id else {
            return;
        };
        let Some(index) = self.ivars().tabs.borrow().iter().position(|t| t.id == id) else {
            return;
        };
        if let Some(row) = self.ivars().tab_rows.borrow().get(index) {
            row.background.setBorderColor(&color::text());
            row.background
                .setBorderWidth(if on { TAB_MERGE_BORDER_WIDTH } else { 0.0 });
        }
    }

    /// Targets for the dragged tab and their center y in list coordinates: visible rows in the same
    /// space with the same pinned state, folder headers, and the end of the list.
    fn drop_targets(&self, from: usize, document: &NSView) -> Vec<(f64, DropTarget)> {
        let center = |view: &NSView| {
            let frame = view.convertRect_toView(view.bounds(), Some(document));
            frame.origin.y + frame.size.height / 2.0
        };
        let tabs = self.ivars().tabs.borrow();
        let rows = self.ivars().tab_rows.borrow();
        let Some(dragged) = tabs.get(from) else {
            return Vec::new();
        };
        let mut targets: Vec<(f64, DropTarget)> = tabs
            .iter()
            .zip(rows.iter())
            .enumerate()
            .filter(|(_, (tab, row))| {
                tab.scope == dragged.scope
                    && tab.pinned == dragged.pinned
                    && !row.background.isHidden()
            })
            .map(|(index, (_, row))| (center(&row.background), DropTarget::Row(index)))
            .collect();
        if dragged.pinned {
            return targets;
        }
        let space = dragged.scope.space();
        for header in self.ivars().folder_headers.borrow().iter() {
            if Some(&header.space) == space && !header.view.isHidden() {
                targets.push((center(&header.view), DropTarget::Folder(header.id.clone())));
            }
        }
        // The end target is the space's New Tab row, else one row below the lowest target; the
        // dragged row never goes further down.
        let new_tab = space.and_then(|space| self.new_tab_row_center(space, document));
        if let Some(last) = targets.iter().map(|(y, _)| *y).reduce(f64::max) {
            targets.push((new_tab.unwrap_or(last + TAB_ROW_HEIGHT), DropTarget::End));
        }
        targets
    }

    /// Returns true if the tab moved.
    fn move_dragged_tab(&self, id: TabId, from: usize, target: &DropTarget) -> bool {
        if let DropTarget::Row(index) = target
            && self.swap_split_by_drag(id, from, *index)
        {
            return true;
        }
        // Moving a paired tab outside its pair ends that pair.
        let leaves_split = self.split_partner_of(id).is_some() && *target != DropTarget::Row(from);
        if leaves_split {
            self.unsplit(id);
        }
        let splits = self.split_sides();
        let (section, placement) = {
            let tabs = self.ivars().tabs.borrow();
            let Some(dragged) = tabs.get(from) else {
                return false;
            };
            if *target == DropTarget::Row(from) {
                // The order is unchanged, but leaving the pair still requires a refresh.
                return leaves_split;
            }
            // Section a row is shown in; the right tab of a Split View is shown with the left tab.
            let shown_section = |tab: &super::Tab| {
                let lead = splits
                    .iter()
                    .find(|(_, right)| *right == tab.id)
                    .and_then(|(left, _)| tabs.find(*left))
                    .unwrap_or(tab);
                match &lead.folder {
                    Some(folder) if !lead.pinned => Section::Folder(folder.clone()),
                    _ => Section::Loose,
                }
            };
            match target {
                DropTarget::Row(index) => {
                    let Some(other) = tabs.get(*index) else {
                        return false;
                    };
                    let section = if dragged.pinned {
                        Section::Pinned
                    } else {
                        shown_section(other)
                    };
                    let placement = if *index > from {
                        Placement::After(other.id)
                    } else {
                        Placement::Before(other.id)
                    };
                    (section, placement)
                }
                DropTarget::Folder(folder) => (Section::Folder(folder.clone()), Placement::Start),
                DropTarget::End => (Section::Loose, Placement::End),
            }
        };
        let folder = match &section {
            Section::Folder(folder) => Some(folder.clone()),
            Section::Pinned | Section::Loose => None,
        };
        let (scope, to) = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            tabs.move_tab(id, section, placement);
            let to = tabs.iter().position(|t| t.id == id).unwrap_or(from);
            (tabs.find(id).map(|t| t.scope.clone()), to)
        };
        let mut rows = self.ivars().tab_rows.borrow_mut();
        if from < rows.len() {
            let row = rows.remove(from);
            let to = to.min(rows.len());
            rows.insert(to, row);
        }
        drop(rows);
        if let (Some(folder), Some(space)) =
            (&folder, scope.as_ref().and_then(crate::space::Scope::space))
        {
            super::tab_groups::expand_folder(space, folder);
        }
        true
    }

    /// Swaps left and right when a Split View tab is dropped on its partner's row. Positions and
    /// folders are swapped too, so the pair stays in place. Returns true if swapped.
    fn swap_split_by_drag(&self, id: TabId, from: usize, to: usize) -> bool {
        let Some(partner) = self.split_partner_of(id) else {
            return false;
        };
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let mut rows = self.ivars().tab_rows.borrow_mut();
            if from == to || tabs.get(to).map(|t| t.id) != Some(partner) {
                return false;
            }
            // Each keeps the place and section of the other.
            tabs.swap(id, partner);
            // The Swift list has no rows here.
            if from.max(to) < rows.len() {
                rows.swap(from, to);
            }
        }
        self.ivars().splits.borrow_mut().swap(id);
        self.layout_content();
        // The terminal and agent columns follow the left tab, which has changed.
        self.sync_tab_panels();
        true
    }

    /// Shows or hides the page edge highlight for the cursor. Returns whether it is over an edge.
    fn track_page_edge(&self, event: &NSEvent) -> bool {
        self.track_page_edge_at(event.locationInWindow())
    }

    /// Shows or hides the page edge highlight for `point` in the window. Returns whether it is
    /// over an edge.
    fn track_page_edge_at(&self, point: NSPoint) -> bool {
        let Some(container) = self.ivars().container.get() else {
            return false;
        };
        let mut guard = self.ivars().tab_drag.borrow_mut();
        let Some(drag) = guard.as_mut() else {
            return false;
        };
        let point = container.convertPoint_fromView(point, None);
        let size = container.bounds().size;
        let inside = point.y >= 0.0 && point.y <= size.height && point.x <= size.width;
        let usable = drag
            .previous
            .is_some_and(|previous| self.can_pair(previous, drag.id))
            && self.split_partner().is_none()
            && inside;
        let on_right = if !usable {
            None
        } else if point.x >= 0.0 && point.x < size.width * PAGE_EDGE_FRACTION {
            Some(false)
        } else if point.x > size.width * (1.0 - PAGE_EDGE_FRACTION) {
            Some(true)
        } else {
            None
        };
        if drag.edge.as_ref().map(|(right, _)| *right) == on_right {
            return on_right.is_some();
        }
        if let Some((_, highlight)) = drag.edge.take() {
            highlight.removeFromSuperview();
        }
        if let Some(right) = on_right {
            let half = size.width / 2.0;
            let highlight = NSBox::new(self.mtm());
            highlight.setBoxType(NSBoxType::Custom);
            highlight.setBorderWidth(0.0);
            highlight.setCornerRadius(PAGE_EDGE_HIGHLIGHT_RADIUS);
            highlight.setFillColor(&fill::color(fill::SELECTED));
            highlight.setFrame(NSRect::new(
                NSPoint::new(if right { half } else { 0.0 }, 0.0),
                NSSize::new(half, size.height),
            ));
            container.addSubview(&highlight);
            drag.edge = Some((right, highlight));
        }
        on_right.is_some()
    }

    /// Dropped on a page edge: Split View with the tab shown before the drag. Returns whether it
    /// was.
    fn split_at_page_edge(&self, drag: &mut TabDrag) -> bool {
        let (Some((right, highlight)), Some(previous)) = (drag.edge.take(), drag.previous) else {
            return false;
        };
        highlight.removeFromSuperview();
        if !self.can_pair(previous, drag.id) {
            return false;
        }
        let pair = if right {
            (previous, drag.id)
        } else {
            (drag.id, previous)
        };
        self.pair_dropped_tab(pair, drag.id);
        true
    }

    /// Pairs the dragged tab `dragged` as `(left, right)` and shows the pair.
    fn pair_dropped_tab(&self, (left, right): (TabId, TabId), dragged: TabId) {
        self.ivars().splits.borrow_mut().join(left, right);
        self.activate_tab(dragged);
        self.refresh_tab_list();
    }

    /// A drag of tab `id` began in the Swift list; on a page edge it pairs with `previous`, the
    /// tab shown when it was pressed.
    pub(crate) fn begin_swift_tab_drag(&self, id: TabId, previous: Option<TabId>) {
        let origin = Origin {
            arrangement: self.ivars().tabs.borrow().layout().arrangement(id),
            pair: self.ivars().splits.borrow().of(id),
        };
        let old = self.ivars().tab_drag.replace(Some(TabDrag {
            id,
            start_y: 0.0,
            snapshot: None,
            grab_offset: 0.0,
            merge: None,
            previous: previous.filter(|previous| *previous != id),
            edge: None,
            origin: Some(origin),
        }));
        if let Some((_, highlight)) = old.and_then(|old| old.edge) {
            highlight.removeFromSuperview();
        }
    }

    /// The drag of the tab Swift knows as `key` ended without a drop.
    pub(crate) fn cancel_swift_tab_drag(&self, key: u64) {
        let Some(drag) = self.end_swift_tab_drag(key) else {
            return;
        };
        let now = self.ivars().tabs.borrow().layout().arrangement(drag.id);
        if drag.origin.is_some_and(|origin| origin.arrangement != now) {
            save_all_sessions();
        }
    }

    /// Ends the drag of the tab Swift knows as `key` and undoes what it moved.
    pub(crate) fn revert_swift_tab_drag(&self, key: u64) {
        let Some(origin) = self.end_swift_tab_drag(key).and_then(|drag| drag.origin) else {
            return;
        };
        self.ivars()
            .tabs
            .borrow_mut()
            .rearrange(&origin.arrangement);
        let pair = origin
            .pair
            .filter(|pair| self.can_pair(pair.left, pair.right));
        if let Some(pair) = pair {
            self.ivars().splits.borrow_mut().join(pair.left, pair.right);
            self.set_split_ratio(pair.left, pair.ratio);
            if let Some(active) = self.active_tab() {
                self.activate_tab(active);
            }
        }
        self.refresh_tab_list();
        save_all_sessions();
    }

    fn end_swift_tab_drag(&self, key: u64) -> Option<TabDrag> {
        let drag = {
            let mut guard = self.ivars().tab_drag.borrow_mut();
            if guard.as_ref().is_some_and(|d| tab_key(d.id) == key) {
                guard.take()
            } else {
                None
            }
        };
        let mut drag = drag?;
        if let Some((_, highlight)) = drag.edge.take() {
            highlight.removeFromSuperview();
        }
        Some(drag)
    }

    /// Moves a tab dragged in the Swift list, after checking the target is one the drag allows.
    pub(crate) fn move_swift_dragged_tab(&self, id: TabId, target: &SidebarDrop) {
        let target = {
            let tabs = self.ivars().tabs.borrow();
            let Some(from) = tabs.iter().position(|t| t.id == id) else {
                return;
            };
            let Some(dragged) = tabs.get(from) else {
                return;
            };
            let target = match target {
                SidebarDrop::Row { id: other } => {
                    let index = tabs
                        .iter()
                        .position(|t| tab_key(t.id) == *other)
                        .filter(|index| *index != from);
                    index
                        .and_then(|index| tabs.get(index).map(|other| (index, other)))
                        .filter(|(_, other)| {
                            other.scope == dragged.scope && other.pinned == dragged.pinned
                        })
                        .map(|(index, _)| DropTarget::Row(index))
                }
                SidebarDrop::Folder { folder } => dragged
                    .scope
                    .space()
                    .filter(|space| {
                        !dragged.pinned
                            && super::tab_groups::folders(Some(space))
                                .iter()
                                .any(|f| f.id == *folder)
                    })
                    .map(|_| DropTarget::Folder(folder.clone())),
                SidebarDrop::End => (!dragged.pinned).then_some(DropTarget::End),
            };
            target.map(|target| (from, target))
        };
        if let Some((from, target)) = target
            && self.move_dragged_tab(id, from, &target)
        {
            self.refresh_tab_list();
        } else {
            // Swift waits for a list after each move it asks for.
            self.refresh_swift_sidebar();
        }
    }

    /// The tab dragged in the Swift list is outside it, at `point` in the window.
    pub(crate) fn drag_swift_tab_outside(&self, id: TabId, point: NSPoint) {
        if self
            .ivars()
            .tab_drag
            .borrow()
            .as_ref()
            .is_some_and(|d| d.id == id)
        {
            self.track_page_edge_at(point);
        }
    }

    /// Ends a drag in the Swift list, forming a Split View or a folder where it was dropped.
    pub(crate) fn drop_swift_tab(&self, id: TabId, onto: &TabDrop) {
        if let TabDrop::Outside { x, y } = onto {
            self.drag_swift_tab_outside(id, NSPoint::new(*x, *y));
        }
        let Some(mut drag) = self.ivars().tab_drag.replace(None).filter(|d| d.id == id) else {
            return;
        };
        match onto {
            TabDrop::InPlace => {}
            TabDrop::SplitView { tab } => {
                if let Some(target) = tab_of_key(*tab).filter(|target| self.can_pair(*target, id)) {
                    self.pair_dropped_tab((target, id), id);
                }
            }
            TabDrop::Folder { tab } => {
                if let Some(target) = tab_of_key(*tab) {
                    self.folder_dropped_tab(target, id);
                }
            }
            TabDrop::Outside { .. } => {
                self.split_at_page_edge(&mut drag);
            }
        }
        if let Some((_, highlight)) = drag.edge.take() {
            highlight.removeFromSuperview();
        }
        save_all_sessions();
    }

    pub(crate) fn end_tab_drag(&self) {
        let Some(mut drag) = self.ivars().tab_drag.replace(None) else {
            return;
        };
        if self.split_at_page_edge(&mut drag) {
            self.mark_merge_target(drag.merge.take(), false);
        }
        // Dropped on a row's middle: Split View with that tab left, the dragged tab right.
        if let Some(target) = drag.merge {
            self.mark_merge_target(Some(target), false);
            self.pair_dropped_tab((target, drag.id), drag.id);
            if let Some(tab_list) = self.ivars().tab_list.get() {
                tab_list.layoutSubtreeIfNeeded();
            }
        }
        let (Some(snapshot), Some(document)) =
            (drag.snapshot, self.ivars().tab_list_document.get())
        else {
            return;
        };
        let Some(index) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .position(|t| t.id == drag.id)
        else {
            snapshot.removeFromSuperview();
            return;
        };
        let Some(row) = self
            .ivars()
            .tab_rows
            .borrow()
            .get(index)
            .map(|r| r.background.clone())
        else {
            snapshot.removeFromSuperview();
            return;
        };
        let target = row.convertRect_toView(row.bounds(), Some(document));
        let snapshot_for_animation = snapshot.clone();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context that is valid during the animation.
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(TAB_MOVE_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            snapshot_for_animation.setFrame(target);
        });
        let completion = RcBlock::new(move || {
            snapshot.removeFromSuperview();
            row.setAlphaValue(1.0);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
        save_all_sessions();
    }
}
