// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A window's tabs: their data, and their order, selection and current space as kept by
//! [`Layout`].
//!
//! `Tab::scope`, `pinned`, `folder` and `hidden` mirror the layout and are written only here.

use std::collections::HashMap;

use noctis_core::tab_layout::{Layout, Placement, Section};

use super::{Tab, TabId, WindowKind};
use crate::space::{self, Scope, SpaceId};

#[derive(Default)]
pub(crate) struct TabList {
    tabs: HashMap<TabId, Tab>,
    layout: Layout<TabId>,
}

fn section_of(tab: &Tab) -> Section {
    match (&tab.folder, tab.pinned) {
        (_, true) => Section::Pinned,
        (Some(folder), false) => Section::Folder(folder.clone()),
        (None, false) => Section::Loose,
    }
}

impl TabList {
    pub(crate) fn new(kind: WindowKind) -> Self {
        let mut list = Self::default();
        if kind == WindowKind::Private {
            list.layout.set_spaces(&[Scope::Private]);
        } else {
            list.sync_spaces();
        }
        list
    }

    pub(crate) fn layout(&self) -> &Layout<TabId> {
        &self.layout
    }

    /// In sidebar order: shown tabs by space and section, then hidden tabs.
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &Tab> {
        self.layout
            .order()
            .into_iter()
            .filter_map(|id| self.tabs.get(&id))
    }

    /// In no particular order.
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.tabs.values_mut()
    }

    /// The tab at `index` in sidebar order.
    pub(crate) fn get(&self, index: usize) -> Option<&Tab> {
        let id = *self.layout.order().get(index)?;
        self.find(id)
    }

    pub(crate) fn find(&self, id: TabId) -> Option<&Tab> {
        self.tabs.get(&id)
    }

    /// The current space's selected tab.
    pub(crate) fn active(&self) -> Option<TabId> {
        self.layout.active()
    }

    /// Adds a tab in its scope and section, as given by its fields.
    pub(crate) fn add(&mut self, tab: Tab, placement: Placement<TabId>) {
        self.layout
            .insert(&tab.scope, tab.id, section_of(&tab), placement, tab.hidden);
        self.tabs.insert(tab.id, tab);
    }

    /// Removes a tab, returning its former index in sidebar order.
    pub(crate) fn take(&mut self, id: TabId) -> Option<(usize, Tab)> {
        let index = self.layout.remove(id)?;
        Some((index, self.tabs.remove(&id)?))
    }

    /// In no particular order.
    pub(crate) fn drain(&mut self) -> Vec<Tab> {
        for id in self.tabs.keys() {
            self.layout.remove(*id);
        }
        self.tabs.drain().map(|(_, tab)| tab).collect()
    }

    pub(crate) fn select(&mut self, id: TabId) {
        self.layout.select(id);
    }

    /// Selects a tab without making its space current.
    pub(crate) fn select_in_space(&mut self, id: TabId) {
        self.layout.select_in_space(id);
    }

    pub(crate) fn restore_recent(&mut self, recent: &[Scope]) {
        self.layout.restore_recent(recent);
    }

    pub(crate) fn set_current(&mut self, scope: &Scope) {
        self.layout.set_current(scope);
    }

    /// Lists a hidden tab in the sidebar. Returns false if it was not hidden.
    pub(crate) fn show(&mut self, id: TabId) -> bool {
        self.edit(|layout| layout.show(id))
    }

    pub(crate) fn set_section(&mut self, id: TabId, section: Section) -> bool {
        self.edit(|layout| layout.set_section(id, section))
    }

    pub(crate) fn move_tab(
        &mut self,
        id: TabId,
        section: Section,
        placement: Placement<TabId>,
    ) -> bool {
        self.edit(|layout| layout.move_tab(id, section, placement))
    }

    pub(crate) fn swap(&mut self, a: TabId, b: TabId) -> bool {
        self.edit(|layout| layout.swap(a, b))
    }

    /// Puts back an order taken with `Layout::arrangement`.
    pub(crate) fn rearrange(&mut self, arrangement: &[(TabId, Section)]) -> bool {
        self.edit(|layout| layout.rearrange(arrangement))
    }

    pub(crate) fn remove_folder(&mut self, space: &SpaceId, folder: &str) {
        self.edit(|layout| {
            layout.remove_folder(&Scope::Space(space.clone()), folder);
            true
        });
    }

    pub(crate) fn is_collapsed(&self, space: &SpaceId) -> bool {
        self.layout.is_collapsed(&Scope::Space(space.clone()))
    }

    pub(crate) fn set_collapsed(&mut self, space: &SpaceId, collapsed: bool) {
        self.layout
            .set_collapsed(&Scope::Space(space.clone()), collapsed);
    }

    /// Collapsed spaces, in order.
    pub(crate) fn collapsed(&self) -> Vec<SpaceId> {
        self.layout
            .collapsed()
            .into_iter()
            .filter_map(|scope| scope.space().cloned())
            .collect()
    }

    /// Takes the order of spaces and of each space's folders from the registry and the folder
    /// lists, after they change.
    pub(crate) fn sync_spaces(&mut self) {
        if self.layout.spaces().any(Scope::is_private) {
            return;
        }
        let spaces: Vec<Scope> = space::all()
            .into_iter()
            .map(|s| Scope::Space(s.id))
            .collect();
        self.edit(|layout| {
            layout.set_spaces(&spaces);
            for scope in &spaces {
                let folders = super::tab_groups::folders(scope.space())
                    .into_iter()
                    .map(|f| f.id)
                    .collect();
                layout.set_folders(scope, folders);
            }
            true
        });
    }

    /// Applies a layout change and updates the tabs' mirrored fields.
    fn edit(&mut self, change: impl FnOnce(&mut Layout<TabId>) -> bool) -> bool {
        let changed = change(&mut self.layout);
        if changed {
            for tab in self.tabs.values_mut() {
                if let Some(section) = self.layout.section_of(tab.id) {
                    tab.pinned = *section == Section::Pinned;
                    tab.folder = match section {
                        Section::Folder(folder) => Some(folder.clone()),
                        Section::Pinned | Section::Loose => None,
                    };
                }
                tab.hidden = self.layout.is_hidden(tab.id);
            }
        }
        changed
    }
}
