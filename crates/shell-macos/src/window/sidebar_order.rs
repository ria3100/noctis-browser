// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The window's input to `noctis_core::sidebar_rows`, shared by the sidebar's layout and by
//! tab numbering.

use std::collections::HashSet;

use noctis_core::sidebar_rows::{self, Row, SidebarSpace, SidebarTab};
use objc2::DefinedClass;

use super::site_stacks::{self, site_host, tab_url};
use super::{Tab, TabId, WindowController, tab_groups};
use crate::space;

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
            return sidebar_rows::rows(&[list], None, |_, _| HashSet::new());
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
        sidebar_rows::rows(&spaces, ivars.split.get(), |space, hosts| {
            self.grouped_sites(space, hosts, update_groups)
        })
    }

    /// The tabs the sidebar shows, top to bottom, for ⌘1–⌘9 and next/previous tab.
    pub(crate) fn visible_tabs(&self) -> Vec<TabId> {
        sidebar_rows::visible_tabs(&self.sidebar_rows(false))
    }
}
