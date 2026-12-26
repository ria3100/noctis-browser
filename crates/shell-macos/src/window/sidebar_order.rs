// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The window's input to `noctis_core::sidebar_rows`, shared by the sidebar's layout and by
//! tab numbering.

use std::collections::HashSet;

use noctis_core::sidebar_rows::{self, Row, SidebarSpace, SidebarTab};
use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2_foundation::NSPoint;

use super::sidebar::TabRowView;
use super::site_stacks::{self, site_host, tab_url};
use super::{Tab, TabId, WindowController, tab_groups};
use crate::space::{self, ProfileId, SpaceId};

/// Scroll positions are kept per listed space, or per profile in the all-spaces view.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ListKey {
    Space(SpaceId),
    Profile(ProfileId),
}

impl WindowController {
    /// The sidebar's rows, top to bottom. `update_groups` lets site groups form or dissolve;
    /// otherwise the groups last laid out are kept.
    pub(crate) fn sidebar_rows(&self, update_groups: bool) -> Vec<Row<TabId>> {
        let ivars = self.ivars();
        let tabs = ivars.tabs.borrow();
        let sidebar_tab = |tab: &Tab, host: Option<String>| SidebarTab {
            id: tab.id,
            pinned: tab.pinned,
            folder: tab.folder.clone(),
            host,
        };
        if self.is_private() {
            let list = SidebarSpace {
                space: None,
                listed: true,
                collapsed: false,
                tabs: tabs.iter().map(|tab| sidebar_tab(tab, None)).collect(),
                folders: Vec::new(),
                collapsed_groups: Vec::new(),
            };
            return sidebar_rows::rows(&[list], &self.split_sides(), |_, _| HashSet::new());
        }
        let shown = self.shown_spaces();
        let collapsible = self.shows_all_spaces();
        let grouping = site_stacks::enabled();
        let spaces: Vec<SidebarSpace<TabId>> = space::all()
            .into_iter()
            .map(|space| SidebarSpace {
                listed: shown.contains(&space.id),
                collapsed: collapsible && tabs.is_collapsed(&space.id),
                tabs: tabs
                    .iter()
                    .filter(|tab| tab.scope.space() == Some(&space.id))
                    .map(|tab| {
                        let host = grouping.then(|| site_host(&tab_url(tab))).flatten();
                        sidebar_tab(tab, host)
                    })
                    .collect(),
                folders: tab_groups::folders(Some(&space.id))
                    .into_iter()
                    .map(|folder| (folder.id, folder.collapsed))
                    .collect(),
                collapsed_groups: self.collapsed_groups(&space.id),
                space: Some(space.id),
            })
            .collect();
        drop(tabs);
        sidebar_rows::rows(&spaces, &self.split_sides(), |space, hosts| {
            self.grouped_sites(space, hosts, update_groups)
        })
    }

    pub(crate) fn tab_row_background(&self, id: TabId) -> Option<Retained<TabRowView>> {
        let ivars = self.ivars();
        let tabs = ivars.tabs.borrow();
        let rows = ivars.tab_rows.borrow();
        tabs.iter()
            .zip(rows.iter())
            .find(|(tab, _)| tab.id == id)
            .map(|(_, row)| row.background.clone())
    }

    /// What the list's scroll position is kept for: the listed space, or its profile in the
    /// all-spaces view.
    fn list_key(&self) -> Option<ListKey> {
        let space = self.listed_space()?;
        if self.shows_all_spaces() {
            space::profile_of(&space).map(ListKey::Profile)
        } else {
            Some(ListKey::Space(space))
        }
    }

    /// Called before the list is laid out: when it now lists something else, remembers where
    /// the old list was scrolled to and returns where the new one was.
    pub(crate) fn list_position_to_restore(&self) -> Option<f64> {
        let ivars = self.ivars();
        let key = self.list_key();
        let previous = ivars.list_key.replace(key.clone());
        if previous == key {
            return None;
        }
        let clip = ivars
            .tab_list_document
            .get()?
            .enclosingScrollView()?
            .contentView();
        let mut positions = ivars.list_positions.borrow_mut();
        if let Some(previous) = previous {
            positions.insert(previous, clip.bounds().origin.y);
        }
        Some(
            key.and_then(|key| positions.get(&key).copied())
                .unwrap_or(0.0),
        )
    }

    /// Where `space`'s list was last scrolled to, from its top; 0 for one not shown yet.
    pub(crate) fn list_position_of(&self, space: &SpaceId) -> f64 {
        let key = self.with_listed_space(space, || self.list_key());
        key.and_then(|key| self.ivars().list_positions.borrow().get(&key).copied())
            .unwrap_or(0.0)
    }

    /// Where the list is scrolled to now, from its top.
    pub(crate) fn list_top(&self) -> f64 {
        self.ivars()
            .tab_list_document
            .get()
            .and_then(|document| document.enclosingScrollView())
            .map_or(0.0, |scroll| scroll.contentView().bounds().origin.y)
    }

    /// Scrolls the laid-out list to `y` from its top, as far as it goes.
    pub(crate) fn scroll_list_to(&self, y: f64) {
        let Some(document) = self.ivars().tab_list_document.get() else {
            return;
        };
        let Some(scroll) = document.enclosingScrollView() else {
            return;
        };
        document.layoutSubtreeIfNeeded();
        let clip = scroll.contentView();
        let bottom = (document.frame().size.height - clip.bounds().size.height).max(0.0);
        clip.scrollToPoint(NSPoint::new(0.0, y.clamp(0.0, bottom)));
        scroll.reflectScrolledClipView(&clip);
    }

    /// The tabs the sidebar shows, top to bottom, for ⌘1–⌘9 and next/previous tab.
    pub(crate) fn visible_tabs(&self) -> Vec<TabId> {
        sidebar_rows::visible_tabs(&self.sidebar_rows(false))
    }
}
