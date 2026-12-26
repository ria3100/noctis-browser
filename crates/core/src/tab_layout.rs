// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A window's tabs, kept per space: their order, which tab each space has selected, and which
//! space is current.
//!
//! Within a space, tabs are kept in sidebar order by construction: pinned tabs, then each folder's
//! tabs in folder order, then the rest. Tabs opened without showing them (by agents) are kept apart
//! and listed after every shown tab. The window's order is its spaces' tabs in space order.

use std::ops::Range;

use crate::spaces::{Scope, SpaceId};
use crate::tabs::{Neighbor, index_for_number, neighbor_index};

/// Where a tab is listed within its space.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Pinned,
    /// A tab folder, by folder ID.
    Folder(String),
    Loose,
}

/// Where in its section a tab goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement<Id> {
    Start,
    End,
    /// Before or after another tab; the nearest end of the section when that tab is listed in
    /// another section, and the end when it is in another space.
    Before(Id),
    After(Id),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry<Id> {
    id: Id,
    section: Section,
}

#[derive(Clone, Debug)]
struct SpaceTabs<Id> {
    scope: Scope,
    /// Folder IDs in sidebar order.
    folders: Vec<String>,
    /// Ordered by section rank (see `rank`).
    shown: Vec<Entry<Id>>,
    hidden: Vec<Entry<Id>>,
    selected: Option<Id>,
    collapsed: bool,
}

impl<Id: Copy + Eq> SpaceTabs<Id> {
    fn new(scope: Scope) -> Self {
        Self {
            scope,
            folders: Vec::new(),
            shown: Vec::new(),
            hidden: Vec::new(),
            selected: None,
            collapsed: false,
        }
    }

    /// Tabs in a folder the space does not have are listed with the loose tabs.
    fn rank(&self, section: &Section) -> usize {
        match section {
            Section::Pinned => 0,
            Section::Folder(folder) => self
                .folders
                .iter()
                .position(|f| f == folder)
                .map_or(usize::MAX, |index| index + 1),
            Section::Loose => usize::MAX,
        }
    }

    fn range(&self, rank: usize) -> Range<usize> {
        let start = self
            .shown
            .partition_point(|entry| self.rank(&entry.section) < rank);
        let end = self
            .shown
            .partition_point(|entry| self.rank(&entry.section) <= rank);
        start..end
    }

    fn position(&self, id: Id) -> Option<usize> {
        self.shown.iter().position(|entry| entry.id == id)
    }

    fn contains(&self, id: Id) -> bool {
        self.shown.iter().chain(&self.hidden).any(|e| e.id == id)
    }

    /// The shown tab now at `index`, else the last one.
    fn successor(&self, index: usize) -> Option<Id> {
        self.shown
            .get(index)
            .or_else(|| self.shown.last())
            .map(|e| e.id)
    }

    fn insert_shown(&mut self, entry: Entry<Id>, placement: Placement<Id>) {
        let range = self.range(self.rank(&entry.section));
        let at = match placement {
            Placement::Start => range.start,
            Placement::End => range.end,
            Placement::Before(other) => self.position(other).unwrap_or(range.end),
            Placement::After(other) => self.position(other).map_or(range.end, |i| i + 1),
        };
        self.shown.insert(at.clamp(range.start, range.end), entry);
    }

    /// Puts the entry at `index` into `section`, keeping its order relative to the tabs already
    /// there.
    fn reassign(&mut self, index: usize, section: Section) {
        let rank = self.rank(&section);
        let earlier = self.shown[..index]
            .iter()
            .filter(|e| self.rank(&e.section) == rank)
            .count();
        let mut entry = self.shown.remove(index);
        entry.section = section;
        let at = self.range(rank).start + earlier;
        self.shown.insert(at, entry);
    }

    /// Restores section order after the folder order changed.
    fn regroup(&mut self) {
        let mut shown = std::mem::take(&mut self.shown);
        shown.sort_by_key(|entry| self.rank(&entry.section));
        self.shown = shown;
    }
}

/// See the module documentation.
#[derive(Clone, Debug)]
pub struct Layout<Id> {
    spaces: Vec<SpaceTabs<Id>>,
    current: Option<Scope>,
    /// Spaces that were current, most recent first.
    recent: Vec<Scope>,
}

impl<Id: Copy + Eq> Default for Layout<Id> {
    fn default() -> Self {
        Self {
            spaces: Vec::new(),
            current: None,
            recent: Vec::new(),
        }
    }
}

impl<Id: Copy + Eq> Layout<Id> {
    fn space(&self, scope: &Scope) -> Option<&SpaceTabs<Id>> {
        self.spaces.iter().find(|s| s.scope == *scope)
    }

    fn space_mut(&mut self, scope: &Scope) -> &mut SpaceTabs<Id> {
        let index = if let Some(index) = self.spaces.iter().position(|s| s.scope == *scope) {
            index
        } else {
            self.spaces.push(SpaceTabs::new(scope.clone()));
            self.spaces.len() - 1
        };
        &mut self.spaces[index]
    }

    fn space_of_mut(&mut self, id: Id) -> Option<&mut SpaceTabs<Id>> {
        self.spaces.iter_mut().find(|s| s.contains(id))
    }

    fn entry(&self, id: Id) -> Option<&Entry<Id>> {
        self.spaces
            .iter()
            .flat_map(|s| s.shown.iter().chain(&s.hidden))
            .find(|e| e.id == id)
    }

    /// Orders the spaces as `order`, adding the missing ones. Spaces not in `order` are dropped
    /// once they have no tabs; until then they stay at the end.
    pub fn set_spaces(&mut self, order: &[Scope]) {
        let mut old = std::mem::take(&mut self.spaces);
        for scope in order {
            let space = match old.iter().position(|s| s.scope == *scope) {
                Some(index) => old.remove(index),
                None => SpaceTabs::new(scope.clone()),
            };
            self.spaces.push(space);
        }
        self.spaces.extend(
            old.into_iter()
                .filter(|s| !s.shown.is_empty() || !s.hidden.is_empty()),
        );
        if let Some(current) = &self.current
            && self.space(current).is_none()
        {
            self.current = None;
        }
        let spaces = &self.spaces;
        self.recent
            .retain(|scope| spaces.iter().any(|s| s.scope == *scope));
    }

    /// Sets the space's folder order (folder IDs), moving tabs to match.
    pub fn set_folders(&mut self, scope: &Scope, folders: Vec<String>) {
        let space = self.space_mut(scope);
        if space.folders != folders {
            space.folders = folders;
            space.regroup();
        }
    }

    /// Removes a folder from the space; its tabs become loose tabs, listed first among them.
    pub fn remove_folder(&mut self, scope: &Scope, folder: &str) {
        let space = self.space_mut(scope);
        space.folders.retain(|f| f != folder);
        for entry in space.shown.iter_mut().chain(space.hidden.iter_mut()) {
            if entry.section == Section::Folder(folder.to_owned()) {
                entry.section = Section::Loose;
            }
        }
        space.regroup();
    }

    /// Adds a tab to `scope` (creating the space's entry if needed). A `hidden` tab is listed
    /// after every shown tab.
    pub fn insert(
        &mut self,
        scope: &Scope,
        id: Id,
        section: Section,
        placement: Placement<Id>,
        hidden: bool,
    ) {
        let entry = Entry { id, section };
        let space = self.space_mut(scope);
        if hidden {
            space.hidden.push(entry);
        } else {
            space.insert_shown(entry, placement);
        }
    }

    /// Removes a tab, returning its index in `order` before removal. When it was the selected tab
    /// of a space other than the current one, the shown tab that takes its place there (else the
    /// last) becomes selected; the current space's selection is cleared, as the window shows the
    /// next tab itself (see `successor_in`).
    pub fn remove(&mut self, id: Id) -> Option<usize> {
        let index = self.order().iter().position(|t| *t == id)?;
        let current = self.current.clone();
        let space = self.space_of_mut(id)?;
        let shown_index = space.position(id);
        space.shown.retain(|e| e.id != id);
        space.hidden.retain(|e| e.id != id);
        if space.selected == Some(id) {
            space.selected = shown_index
                .filter(|_| current.as_ref() != Some(&space.scope))
                .and_then(|index| space.successor(index));
        }
        Some(index)
    }

    /// Moves a tab to another section of its space, keeping its order relative to the tabs there
    /// (a tab pinned goes after the pinned tabs, a tab unpinned before the loose tabs).
    pub fn set_section(&mut self, id: Id, section: Section) -> bool {
        let Some(space) = self.space_of_mut(id) else {
            return false;
        };
        if let Some(entry) = space.hidden.iter_mut().find(|e| e.id == id) {
            entry.section = section;
            return true;
        }
        match space.position(id) {
            Some(index) => {
                space.reassign(index, section);
                true
            }
            None => false,
        }
    }

    /// Moves a shown tab to `placement` in `section` of its space.
    pub fn move_tab(&mut self, id: Id, section: Section, placement: Placement<Id>) -> bool {
        let Some(space) = self.space_of_mut(id) else {
            return false;
        };
        let Some(index) = space.position(id) else {
            return false;
        };
        let mut entry = space.shown.remove(index);
        entry.section = section;
        space.insert_shown(entry, placement);
        true
    }

    /// The shown tabs of `id`'s space with their sections, for `rearrange`.
    pub fn arrangement(&self, id: Id) -> Vec<(Id, Section)> {
        self.spaces
            .iter()
            .find(|s| s.contains(id))
            .map(|s| s.shown.iter())
            .into_iter()
            .flatten()
            .map(|entry| (entry.id, entry.section.clone()))
            .collect()
    }

    /// Puts the tabs of `arrangement` that are still shown in its space back in its order and
    /// sections. Tabs it does not name follow them.
    pub fn rearrange(&mut self, arrangement: &[(Id, Section)]) -> bool {
        let Some(space) = arrangement
            .iter()
            .find_map(|(id, _)| self.spaces.iter().position(|s| s.position(*id).is_some()))
            .map(|index| &mut self.spaces[index])
        else {
            return false;
        };
        let place = |id: Id| arrangement.iter().position(|(other, _)| *other == id);
        for entry in &mut space.shown {
            if let Some(index) = place(entry.id) {
                entry.section = arrangement[index].1.clone();
            }
        }
        space
            .shown
            .sort_by_key(|entry| place(entry.id).unwrap_or(usize::MAX));
        space.regroup();
        true
    }

    /// Swaps two shown tabs of the same space; each takes the other's place and section.
    pub fn swap(&mut self, a: Id, b: Id) -> bool {
        let Some(space) = self.space_of_mut(a) else {
            return false;
        };
        let (Some(i), Some(j)) = (space.position(a), space.position(b)) else {
            return false;
        };
        space.shown[i].id = b;
        space.shown[j].id = a;
        true
    }

    /// Lists a hidden tab with the shown ones, at the end of its section.
    pub fn show(&mut self, id: Id) -> bool {
        let Some(space) = self.space_of_mut(id) else {
            return false;
        };
        let Some(index) = space.hidden.iter().position(|e| e.id == id) else {
            return false;
        };
        let entry = space.hidden.remove(index);
        space.insert_shown(entry, Placement::End);
        true
    }

    /// Selects a tab in its space and makes that space current.
    pub fn select(&mut self, id: Id) -> bool {
        let Some(space) = self.space_of_mut(id) else {
            return false;
        };
        space.selected = Some(id);
        let scope = space.scope.clone();
        self.make_current(scope);
        true
    }

    /// Selects a tab in its space without changing the current space.
    pub fn select_in_space(&mut self, id: Id) -> bool {
        let Some(space) = self.space_of_mut(id) else {
            return false;
        };
        space.selected = Some(id);
        true
    }

    /// Makes a space current without selecting a tab in it (it may have none).
    pub fn set_current(&mut self, scope: &Scope) {
        self.space_mut(scope);
        self.make_current(scope.clone());
    }

    fn make_current(&mut self, scope: Scope) {
        self.recent.retain(|s| *s != scope);
        self.recent.insert(0, scope.clone());
        self.current = Some(scope);
    }

    /// Restores the order of recently current spaces (most recent first) ahead of the spaces
    /// current since; spaces the layout doesn't have are skipped.
    pub fn restore_recent(&mut self, recent: &[Scope]) {
        for scope in recent {
            if self.space(scope).is_some() && !self.recent.contains(scope) {
                self.recent.push(scope.clone());
            }
        }
    }

    /// Spaces that were current, most recent first.
    pub fn recent_spaces(&self) -> Vec<SpaceId> {
        self.recent
            .iter()
            .filter_map(|scope| scope.space().cloned())
            .collect()
    }

    pub fn current(&self) -> Option<&Scope> {
        self.current.as_ref()
    }

    /// The current space's selected tab.
    pub fn active(&self) -> Option<Id> {
        self.space(self.current.as_ref()?)?.selected
    }

    pub fn selected_in(&self, scope: &Scope) -> Option<Id> {
        self.space(scope)?.selected
    }

    pub fn scope_of(&self, id: Id) -> Option<&Scope> {
        self.spaces
            .iter()
            .find(|s| s.contains(id))
            .map(|s| &s.scope)
    }

    pub fn section_of(&self, id: Id) -> Option<&Section> {
        self.entry(id).map(|e| &e.section)
    }

    pub fn is_hidden(&self, id: Id) -> bool {
        self.spaces
            .iter()
            .any(|s| s.hidden.iter().any(|e| e.id == id))
    }

    pub fn contains(&self, id: Id) -> bool {
        self.entry(id).is_some()
    }

    /// Spaces in order, including those without tabs.
    pub fn spaces(&self) -> impl Iterator<Item = &Scope> {
        self.spaces.iter().map(|s| &s.scope)
    }

    /// Shown tabs of `scope`, in order.
    pub fn tabs_in(&self, scope: &Scope) -> Vec<Id> {
        self.space(scope)
            .map_or_default(|s| s.shown.iter().map(|e| e.id).collect())
    }

    /// Shown tabs of every space in order.
    pub fn shown(&self) -> Vec<Id> {
        self.spaces
            .iter()
            .flat_map(|s| s.shown.iter().map(|e| e.id))
            .collect()
    }

    /// Every tab: the shown ones, then the hidden ones.
    pub fn order(&self) -> Vec<Id> {
        let hidden = self
            .spaces
            .iter()
            .flat_map(|s| s.hidden.iter().map(|e| e.id));
        self.shown().into_iter().chain(hidden).collect()
    }

    pub fn len(&self) -> usize {
        self.spaces
            .iter()
            .map(|s| s.shown.len() + s.hidden.len())
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The tab of `scope` to select after the one at `index` among its shown tabs was removed:
    /// the tab now at that index, else the last one.
    pub fn successor_in(&self, scope: &Scope, index: usize) -> Option<Id> {
        self.space(scope)?.successor(index)
    }
}

/// The tab of `visible` next to `id`, wrapping around; the first or last when `id` is not
/// visible.
pub fn neighbor<Id: Copy + Eq>(visible: &[Id], id: Id, neighbor: Neighbor) -> Option<Id> {
    match visible.iter().position(|t| *t == id) {
        Some(current) => {
            neighbor_index(current, visible.len(), neighbor).map(|index| visible[index])
        }
        None => match neighbor {
            Neighbor::Next => visible.first().copied(),
            Neighbor::Previous => visible.last().copied(),
        },
    }
}

/// The tab of `visible` selected by ⌘`number`.
pub fn numbered<Id: Copy>(visible: &[Id], number: usize) -> Option<Id> {
    index_for_number(number, visible.len()).map(|index| visible[index])
}

impl<Id: Copy + Eq> Layout<Id> {
    pub fn is_collapsed(&self, scope: &Scope) -> bool {
        self.space(scope).is_some_and(|s| s.collapsed)
    }

    pub fn set_collapsed(&mut self, scope: &Scope, collapsed: bool) {
        self.space_mut(scope).collapsed = collapsed;
    }

    /// Collapsed spaces, in order.
    pub fn collapsed(&self) -> Vec<&Scope> {
        self.spaces
            .iter()
            .filter(|s| s.collapsed)
            .map(|s| &s.scope)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces::SpaceId;

    fn space(name: &str) -> Scope {
        Scope::Space(SpaceId::new(name))
    }

    fn folder(name: &str) -> Section {
        Section::Folder(name.to_owned())
    }

    /// Spaces `a` and `b`; `a` has folders `f` and `g`.
    fn layout() -> Layout<u32> {
        let mut layout = Layout::default();
        layout.set_spaces(&[space("a"), space("b")]);
        layout.set_folders(&space("a"), vec!["f".into(), "g".into()]);
        layout
    }

    fn add(layout: &mut Layout<u32>, scope: &str, id: u32, section: Section) {
        layout.insert(&space(scope), id, section, Placement::End, false);
    }

    #[test]
    fn tabs_are_listed_by_space_then_section() {
        let mut l = layout();
        add(&mut l, "b", 1, Section::Loose);
        add(&mut l, "a", 2, Section::Loose);
        add(&mut l, "a", 3, folder("g"));
        add(&mut l, "a", 4, Section::Pinned);
        add(&mut l, "a", 5, folder("f"));
        add(&mut l, "a", 6, folder("unknown"));
        add(&mut l, "a", 7, Section::Loose);
        assert_eq!(l.order(), vec![4, 5, 3, 2, 6, 7, 1]);
        assert_eq!(l.tabs_in(&space("b")), vec![1]);
    }

    #[test]
    fn placement_stays_within_the_section() {
        let mut l = layout();
        add(&mut l, "a", 1, Section::Pinned);
        add(&mut l, "a", 2, Section::Loose);
        add(&mut l, "a", 3, Section::Loose);
        let a = space("a");
        // After a pinned tab: the start of the loose tabs.
        l.insert(&a, 4, Section::Loose, Placement::After(1), false);
        assert_eq!(l.order(), vec![1, 4, 2, 3]);
        l.insert(&a, 5, Section::Loose, Placement::After(2), false);
        assert_eq!(l.order(), vec![1, 4, 2, 5, 3]);
        l.insert(&a, 6, Section::Loose, Placement::Before(4), false);
        assert_eq!(l.order(), vec![1, 6, 4, 2, 5, 3]);
        // A tab of another space: the end.
        add(&mut l, "b", 7, Section::Loose);
        l.insert(&a, 8, Section::Loose, Placement::After(7), false);
        assert_eq!(l.tabs_in(&a), vec![1, 6, 4, 2, 5, 3, 8]);
        l.insert(&a, 9, Section::Pinned, Placement::Start, false);
        assert_eq!(l.tabs_in(&a)[..2], [9, 1]);
    }

    #[test]
    fn sections_change_in_place() {
        let mut l = layout();
        for id in 1..=4 {
            add(&mut l, "a", id, Section::Loose);
        }
        add(&mut l, "a", 5, Section::Pinned);
        assert_eq!(l.order(), vec![5, 1, 2, 3, 4]);
        // Pinned goes after the pinned tabs, unpinned before the loose ones.
        l.set_section(3, Section::Pinned);
        assert_eq!(l.order(), vec![5, 3, 1, 2, 4]);
        l.set_section(5, Section::Loose);
        assert_eq!(l.order(), vec![3, 5, 1, 2, 4]);
        l.set_section(2, folder("f"));
        l.set_section(4, folder("f"));
        assert_eq!(l.order(), vec![3, 2, 4, 5, 1]);
        assert_eq!(l.section_of(4), Some(&folder("f")));
        // Deleting a folder moves its tabs out in order.
        l.remove_folder(&space("a"), "f");
        assert_eq!(l.order(), vec![3, 2, 4, 5, 1]);
        assert_eq!(l.section_of(2), Some(&Section::Loose));
        assert!(l.set_section(2, folder("g")));
        assert_eq!(l.order(), vec![3, 2, 4, 5, 1]);
    }

    #[test]
    fn folder_order_changes_regroup_tabs() {
        let mut l = layout();
        add(&mut l, "a", 1, folder("f"));
        add(&mut l, "a", 2, folder("g"));
        add(&mut l, "a", 3, folder("f"));
        assert_eq!(l.order(), vec![1, 3, 2]);
        l.set_folders(&space("a"), vec!["g".into(), "f".into()]);
        assert_eq!(l.order(), vec![2, 1, 3]);
        // A removed folder's tabs are listed with the loose tabs.
        add(&mut l, "a", 4, Section::Loose);
        l.set_folders(&space("a"), vec!["f".into()]);
        assert_eq!(l.order(), vec![1, 3, 2, 4]);
    }

    #[test]
    fn an_arrangement_can_be_put_back() {
        let mut l = layout();
        add(&mut l, "a", 1, folder("f"));
        for id in 2..=4 {
            add(&mut l, "a", id, Section::Loose);
        }
        add(&mut l, "b", 9, Section::Loose);
        let before = l.arrangement(3);
        l.move_tab(3, folder("f"), Placement::Start);
        l.swap(2, 4);
        l.remove(4);
        add(&mut l, "a", 5, Section::Loose);
        assert!(l.rearrange(&before));
        assert_eq!(l.order(), vec![1, 2, 3, 5, 9]);
        assert_eq!(l.section_of(3), Some(&Section::Loose));
        assert!(!l.rearrange(&[(42, Section::Loose)]));
    }

    #[test]
    fn moving_and_swapping() {
        let mut l = layout();
        for id in 1..=4 {
            add(&mut l, "a", id, Section::Loose);
        }
        add(&mut l, "a", 5, folder("f"));
        assert!(l.move_tab(4, Section::Loose, Placement::Before(2)));
        assert_eq!(l.order(), vec![5, 1, 4, 2, 3]);
        assert!(l.move_tab(1, folder("f"), Placement::Start));
        assert_eq!(l.order(), vec![1, 5, 4, 2, 3]);
        assert!(l.swap(1, 3));
        assert_eq!(l.order(), vec![3, 5, 4, 2, 1]);
        assert_eq!(l.section_of(3), Some(&folder("f")));
        assert_eq!(l.section_of(1), Some(&Section::Loose));
        add(&mut l, "b", 6, Section::Loose);
        assert!(!l.swap(1, 6));
    }

    #[test]
    fn hidden_tabs_come_last_and_are_never_successors() {
        let mut l = layout();
        add(&mut l, "a", 1, Section::Loose);
        l.insert(&space("a"), 2, Section::Loose, Placement::End, true);
        add(&mut l, "b", 3, Section::Loose);
        assert_eq!(l.order(), vec![1, 3, 2]);
        assert_eq!(l.shown(), vec![1, 3]);
        assert!(l.is_hidden(2));
        assert_eq!(numbered(&l.shown(), 9), Some(3));
        assert_eq!(neighbor(&l.shown(), 3, Neighbor::Next), Some(1));
        assert_eq!(l.remove(3), Some(1));
        assert_eq!(l.successor_in(&space("a"), 1), Some(1));
        assert!(l.show(2));
        assert_eq!(l.order(), vec![1, 2]);
        assert!(!l.is_hidden(2));
    }

    #[test]
    fn selection_is_kept_per_space() {
        let mut l = layout();
        add(&mut l, "a", 1, Section::Loose);
        add(&mut l, "a", 2, Section::Loose);
        add(&mut l, "b", 3, Section::Loose);
        assert_eq!(l.active(), None);
        l.select(2);
        l.select(3);
        assert_eq!(l.current(), Some(&space("b")));
        assert_eq!(l.active(), Some(3));
        assert_eq!(l.selected_in(&space("a")), Some(2));
        assert_eq!(l.remove(3), Some(2));
        assert_eq!(l.active(), None);
        assert_eq!(l.successor_in(&space("b"), 0), None);
        assert!(l.select_in_space(1));
        assert_eq!(l.current(), Some(&space("b")));
        assert_eq!(l.selected_in(&space("a")), Some(1));
    }

    #[test]
    fn successors_stay_in_the_space() {
        let mut l = layout();
        for id in 1..=3 {
            add(&mut l, "a", id, Section::Loose);
        }
        add(&mut l, "b", 4, Section::Loose);
        assert_eq!(l.remove(2), Some(1));
        assert_eq!(l.successor_in(&space("a"), 1), Some(3));
        assert_eq!(l.remove(3), Some(1));
        assert_eq!(l.successor_in(&space("a"), 1), Some(1));
    }

    #[test]
    fn recent_spaces_come_most_recent_first() {
        let mut l = layout();
        add(&mut l, "a", 1, Section::Loose);
        add(&mut l, "b", 2, Section::Loose);
        l.select(1);
        l.select(2);
        l.set_current(&space("c"));
        l.select(2);
        let id = |name: &str| SpaceId::new(name);
        assert_eq!(l.recent_spaces(), [id("b"), id("c"), id("a")]);
        l.remove(1);
        l.set_spaces(&[space("b")]);
        assert_eq!(l.recent_spaces(), [id("b")]);
    }

    #[test]
    fn removing_the_selected_tab_of_another_space_selects_its_successor() {
        let mut l = layout();
        for id in 1..=4 {
            add(&mut l, "b", id, Section::Loose);
        }
        l.insert(&space("b"), 9, Section::Loose, Placement::End, true);
        add(&mut l, "a", 10, Section::Loose);
        l.select(10);
        let selected = |l: &Layout<u32>| l.selected_in(&space("b"));
        // Middle: the tab that takes its place.
        l.select_in_space(2);
        l.remove(2);
        assert_eq!(selected(&l), Some(3));
        // First.
        l.select_in_space(1);
        l.remove(1);
        assert_eq!(selected(&l), Some(3));
        // Last: the one before it, never the hidden tab.
        l.select_in_space(4);
        l.remove(4);
        assert_eq!(selected(&l), Some(3));
        // A tab that isn't selected leaves the selection alone.
        add(&mut l, "b", 5, Section::Loose);
        l.remove(5);
        assert_eq!(selected(&l), Some(3));
        // The only shown tab, with a hidden one left: nothing.
        l.remove(3);
        assert_eq!(selected(&l), None);
        assert_eq!(l.tabs_in(&space("b")), Vec::<u32>::new());
        // The current space is left to the window, which shows the next tab itself.
        assert_eq!(l.active(), Some(10));
        add(&mut l, "a", 11, Section::Loose);
        l.remove(10);
        assert_eq!(l.active(), None);
        assert_eq!(l.successor_in(&space("a"), 0), Some(11));
    }

    #[test]
    fn restored_recent_spaces_skip_unknown_ones_and_follow_spaces_current_since() {
        let mut l = layout();
        l.set_spaces(&[space("a"), space("b"), space("c")]);
        let id = |name: &str| SpaceId::new(name);
        l.restore_recent(&[space("b"), space("gone"), space("a"), space("b")]);
        assert_eq!(l.recent_spaces(), [id("b"), id("a")]);
        l.set_current(&space("c"));
        assert_eq!(l.recent_spaces(), [id("c"), id("b"), id("a")]);
        let mut l = layout();
        l.set_current(&space("a"));
        l.restore_recent(&[space("b"), space("a")]);
        assert_eq!(l.recent_spaces(), [id("a"), id("b")]);
        l.restore_recent(&[]);
        assert_eq!(l.recent_spaces(), [id("a"), id("b")]);
    }

    #[test]
    fn numbers_and_neighbors_count_visible_tabs() {
        let visible = [1, 2, 3];
        assert_eq!(numbered(&visible, 2), Some(2));
        assert_eq!(numbered(&visible, 9), Some(3));
        assert_eq!(numbered(&visible, 4), None);
        assert_eq!(neighbor(&visible, 3, Neighbor::Next), Some(1));
        assert_eq!(neighbor(&visible, 4, Neighbor::Next), Some(1));
        assert_eq!(neighbor(&visible, 4, Neighbor::Previous), Some(3));
    }

    #[test]
    fn spaces_without_tabs() {
        let mut l = layout();
        add(&mut l, "a", 1, Section::Loose);
        l.set_current(&space("b"));
        assert_eq!(l.current(), Some(&space("b")));
        assert_eq!(l.active(), None);
        assert_eq!(l.tabs_in(&space("b")), Vec::<u32>::new());
        assert_eq!(l.spaces().count(), 2);
        // A new space is added empty; a deleted one goes once its tabs are gone.
        l.set_spaces(&[space("c"), space("a")]);
        assert_eq!(
            l.spaces().cloned().collect::<Vec<_>>(),
            vec![space("c"), space("a")]
        );
        assert_eq!(l.current(), None);
        l.set_spaces(&[space("c")]);
        assert_eq!(l.spaces().count(), 2);
        l.remove(1);
        l.set_spaces(&[space("c")]);
        assert_eq!(l.spaces().count(), 1);
        assert!(l.is_empty());
    }

    #[test]
    fn private_windows_have_one_list() {
        let mut l: Layout<u32> = Layout::default();
        l.set_spaces(&[Scope::Private]);
        l.insert(&Scope::Private, 1, Section::Loose, Placement::End, false);
        l.insert(
            &Scope::Private,
            2,
            Section::Loose,
            Placement::After(1),
            false,
        );
        l.select(2);
        assert_eq!(l.current(), Some(&Scope::Private));
        assert_eq!(l.order(), vec![1, 2]);
        assert_eq!(l.scope_of(1), Some(&Scope::Private));
    }

    #[test]
    fn collapsed_spaces() {
        let mut l = layout();
        l.set_collapsed(&space("b"), true);
        assert!(l.is_collapsed(&space("b")));
        assert!(!l.is_collapsed(&space("a")));
        assert_eq!(l.collapsed(), vec![&space("b")]);
    }
}
