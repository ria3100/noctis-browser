// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reordering sidebar tabs by drag, and moving them in and out of folders.
//!
//! The Swift list follows the pointer and picks the target; this moves the tab there:
//! - a tab row: that position and that row's folder (or out of folders)
//! - a folder header: the top of that folder, expanding it if collapsed
//! - the end of the list: out of folders, to the end of the space
//! - the other row of the Split View pair: swaps left and right
//! - outside the Split View pair: ends Split View and moves there
//!
//! Dropping it onto another row forms a folder, or a Split View (that tab left, dragged tab right).
//!
//! Pinned tabs reorder only among pinned tabs and never enter folders.
//!
//! Dragging a tab onto the left or right edge of the page forms a Split View with the tab that was
//! shown before the drag, the dragged tab on that side.

use noctis_core::split_pairs::Pair;
use noctis_core::tab_layout::{Placement, Section};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSBox, NSBoxType};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::app::save_all_sessions;
use crate::swift_ui::contract::{SidebarDrop, TabDrop};
use crate::ui::tokens::{fill, radius};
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
    /// Tab shown before the drag, paired with the dragged tab when dropped on a page edge.
    pub(crate) previous: Option<TabId>,
    /// Page edge under the cursor (`true` for the right), with the highlight shown over that half.
    pub(crate) edge: Option<(bool, Retained<NSBox>)>,
    /// How the tabs were when the drag began, to go back to with Esc.
    origin: Origin,
}

struct Origin {
    arrangement: Vec<(TabId, Section)>,
    /// The pair the dragged tab was in.
    pair: Option<Pair<TabId>>,
}

/// Part of the page width, at each side, where dropping a tab forms a Split View.
const PAGE_EDGE_FRACTION: f64 = 0.2;

const PAGE_EDGE_HIGHLIGHT_RADIUS: f64 = radius::PANEL;

impl WindowController {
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
        let scope = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            tabs.move_tab(id, section, placement);
            tabs.find(id).map(|t| t.scope.clone())
        };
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
            if from == to || tabs.get(to).map(|t| t.id) != Some(partner) {
                return false;
            }
            // Each keeps the place and section of the other.
            tabs.swap(id, partner);
        }
        self.ivars().splits.borrow_mut().swap(id);
        self.layout_content();
        // The terminal and agent columns follow the left tab, which has changed.
        self.sync_tab_panels();
        true
    }

    /// Shows or hides the page edge highlight for `point` in the window. Returns whether it is
    /// over an edge.
    fn track_page_edge(&self, point: NSPoint) -> bool {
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
            previous: previous.filter(|previous| *previous != id),
            edge: None,
            origin,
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
        if drag.origin.arrangement != now {
            save_all_sessions();
        }
    }

    /// Ends the drag of the tab Swift knows as `key` and undoes what it moved.
    pub(crate) fn revert_swift_tab_drag(&self, key: u64) {
        let Some(origin) = self.end_swift_tab_drag(key).map(|drag| drag.origin) else {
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
        self.refit_held_sidebar();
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
            self.track_page_edge(point);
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
        self.refit_held_sidebar();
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
}
