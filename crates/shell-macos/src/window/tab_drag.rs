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

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSColor, NSEvent, NSImage, NSImageView, NSView};
use objc2_foundation::NSPoint;

use crate::app::save_all_sessions;
use crate::ui::animation_duration;
use crate::window::sidebar::{TAB_ROW_HEIGHT, TabRowView};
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
}

/// Vertical movement (pt) after which a press becomes a drag.
pub(crate) const TAB_DRAG_THRESHOLD: f64 = 4.0;

/// Seconds; used for rows shifting during the drag and the dropped row settling.
pub(crate) const TAB_MOVE_ANIMATION_DURATION: f64 = 0.15;

/// Snapshot center within this distance (pt) of another row's center counts as hovering it.
const TAB_MERGE_ZONE: f64 = TAB_ROW_HEIGHT / 4.0;

const TAB_MERGE_BORDER_WIDTH: f64 = 2.0;

impl WindowController {
    pub(crate) fn begin_tab_drag(&self, row: &TabRowView, event: &NSEvent) {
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
                if !partner && (center - row_y).abs() <= TAB_MERGE_ZONE {
                    (None, other)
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
            row.background
                .setBorderColor(&NSColor::controlAccentColor());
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
                tab.space == dragged.space
                    && tab.pinned == dragged.pinned
                    && !row.background.isHidden()
            })
            .map(|(index, (_, row))| (center(&row.background), DropTarget::Row(index)))
            .collect();
        if dragged.pinned {
            return targets;
        }
        let space = dragged.space.as_deref();
        for header in self.ivars().folder_headers.borrow().iter() {
            if Some(header.space.as_str()) == space && !header.view.isHidden() {
                targets.push((center(&header.view), DropTarget::Folder(header.id.clone())));
            }
        }
        // The end target is one row below the lowest target.
        if let Some(last) = targets.iter().map(|(y, _)| *y).reduce(f64::max) {
            targets.push((last + TAB_ROW_HEIGHT, DropTarget::End));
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
        // Moving a paired tab outside the pair ends Split View, keeping only the active tab.
        let leaves_split = self.split_partner_of(id).is_some() && *target != DropTarget::Row(from);
        if leaves_split {
            self.unsplit();
        }
        let split = self.ivars().split.get();
        let mut tabs = self.ivars().tabs.borrow_mut();
        let Some(dragged) = tabs.get(from) else {
            return false;
        };
        let pinned = dragged.pinned;
        let space = dragged.space.clone();
        // Folder a row is shown in; the right tab of a Split View is shown with the left tab.
        let shown_folder = |index: usize| {
            let tab = tabs.get(index)?;
            let lead = split
                .filter(|(_, right)| *right == tab.id)
                .and_then(|(left, _)| tabs.iter().find(|t| t.id == left))
                .unwrap_or(tab);
            lead.folder.clone().filter(|_| !lead.pinned)
        };
        let (to, folder) = match target {
            DropTarget::Row(index) => (*index, shown_folder(*index)),
            DropTarget::Folder(folder) => {
                let first = tabs.iter().position(|t| {
                    t.id != id && !t.pinned && t.folder.as_deref() == Some(folder.as_str())
                });
                (first.unwrap_or(from), Some(folder.clone()))
            }
            DropTarget::End => {
                let last = tabs.iter().rposition(|t| t.space == space);
                (last.unwrap_or(from), None)
            }
        };
        let folder = if pinned {
            tabs[from].folder.clone()
        } else {
            folder
        };
        if to == from && tabs[from].folder == folder {
            // The order is unchanged, but leaving the pair still requires a refresh.
            return leaves_split;
        }
        let mut tab = tabs.remove(from);
        let to = to.min(tabs.len());
        tab.folder.clone_from(&folder);
        tabs.insert(to, tab);
        drop(tabs);
        let mut rows = self.ivars().tab_rows.borrow_mut();
        let row = rows.remove(from);
        let to = to.min(rows.len());
        rows.insert(to, row);
        drop(rows);
        if let (Some(folder), Some(space)) = (&folder, &space) {
            super::tab_groups::expand_folder(space, folder);
        }
        true
    }

    /// Swaps left and right when a Split View tab is dropped on its partner's row. Positions and
    /// folders are swapped too, so the pair stays in place. Returns true if swapped.
    fn swap_split_by_drag(&self, id: TabId, from: usize, to: usize) -> bool {
        let Some((left, right)) = self.ivars().split.get() else {
            return false;
        };
        let partner = if id == left {
            right
        } else if id == right {
            left
        } else {
            return false;
        };
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let mut rows = self.ivars().tab_rows.borrow_mut();
            if from == to || from.max(to) >= tabs.len().min(rows.len()) || tabs[to].id != partner {
                return false;
            }
            let (folder_from, folder_to) = (tabs[from].folder.clone(), tabs[to].folder.clone());
            tabs.swap(from, to);
            rows.swap(from, to);
            tabs[from].folder = folder_from;
            tabs[to].folder = folder_to;
        }
        self.ivars().split.set(Some((right, left)));
        self.layout_content();
        // The terminal and agent columns follow the left tab, which has changed.
        self.sync_tab_panels();
        true
    }

    pub(crate) fn end_tab_drag(&self) {
        let Some(drag) = self.ivars().tab_drag.replace(None) else {
            return;
        };
        // Dropped on a row's middle: Split View with that tab left, the dragged tab right.
        if let Some(target) = drag.merge {
            self.mark_merge_target(Some(target), false);
            self.ivars().split.set(Some((target, drag.id)));
            self.activate_tab(drag.id);
            self.refresh_tab_list();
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
