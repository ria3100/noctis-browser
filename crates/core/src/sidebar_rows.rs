// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The sidebar's rows from top to bottom. The sidebar lays its views out in this order, and
//! ⌘1–⌘9 and next/previous tab count the tabs it leaves visible.

use std::collections::HashSet;

use crate::spaces::SpaceId;

/// A tab as the sidebar lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarTab<Id> {
    pub id: Id,
    pub pinned: bool,
    pub folder: Option<String>,
    /// The site its tabs are grouped by; `None` when it is never grouped.
    pub host: Option<String>,
}

/// One space's part of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarSpace<Id> {
    /// `None` for a private window's list, which has no header and no site groups.
    pub space: Option<SpaceId>,
    /// Not listed: its header and rows stay but are hidden.
    pub listed: bool,
    /// Its tabs, folders and groups are hidden under its header.
    pub collapsed: bool,
    /// In the space's tab order.
    pub tabs: Vec<SidebarTab<Id>>,
    /// Folder IDs in order, with whether each is collapsed.
    pub folders: Vec<(String, bool)>,
    pub collapsed_groups: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row<Id> {
    /// The line above a space's header that sets it apart from the listed space before it.
    Divider {
        space: SpaceId,
        hidden: bool,
    },
    Space {
        space: SpaceId,
        hidden: bool,
    },
    Folder {
        space: Option<SpaceId>,
        folder: String,
        hidden: bool,
    },
    /// A group of tabs from one site, followed by its members' rows.
    Group {
        space: SpaceId,
        host: String,
        members: Vec<Id>,
        collapsed: bool,
        hidden: bool,
    },
    Tab {
        id: Id,
        hidden: bool,
    },
    /// "New Tab" below the space's last row; not a tab, so never counted or selected.
    NewTab {
        space: SpaceId,
        hidden: bool,
    },
}

/// The rows for `spaces`. Each space's header comes after a divider, shown only when a listed
/// space comes before it. In each space, pinned tabs come first, then each folder with its tabs,
/// then the other tabs, where tabs from a site in `grouped` are listed under one group at the
/// first one's position, then "New Tab" (spaces only, hidden with the space's tabs). The right
/// tab of the Split View pair `split` follows the left one and shares its place. `grouped` gets
/// a space and the sites of its tabs that can be grouped (in order, repeated per tab) and returns
/// the sites to group.
pub fn rows<Id: Copy + Eq>(
    spaces: &[SidebarSpace<Id>],
    split: Option<(Id, Id)>,
    mut grouped: impl FnMut(&SpaceId, &[&str]) -> HashSet<String>,
) -> Vec<Row<Id>> {
    let mut rows = Vec::new();
    let mut listed_before = false;
    for space in spaces {
        let hidden = !space.listed || space.collapsed;
        if let Some(id) = &space.space {
            rows.push(Row::Divider {
                space: id.clone(),
                hidden: !space.listed || !listed_before,
            });
            listed_before |= space.listed;
            rows.push(Row::Space {
                space: id.clone(),
                hidden: !space.listed,
            });
        }
        let tabs = split_ordered(&space.tabs, split);
        let in_folder = |tab: &SidebarTab<Id>, folder: &str| {
            !tab.pinned && tab.folder.as_deref() == Some(folder)
        };
        let tab_row = |tab: &SidebarTab<Id>, hidden| Row::Tab { id: tab.id, hidden };
        rows.extend(
            tabs.iter()
                .filter(|tab| tab.pinned)
                .map(|tab| tab_row(tab, hidden)),
        );
        for (folder, collapsed) in &space.folders {
            rows.push(Row::Folder {
                space: space.space.clone(),
                folder: folder.clone(),
                hidden,
            });
            rows.extend(
                tabs.iter()
                    .filter(|tab| in_folder(tab, folder))
                    .map(|tab| tab_row(tab, hidden || *collapsed)),
            );
        }
        let loose: Vec<&SidebarTab<Id>> = tabs
            .iter()
            .filter(|tab| !tab.pinned && !space.folders.iter().any(|(f, _)| in_folder(tab, f)))
            .collect();
        let Some(id) = &space.space else {
            rows.extend(loose.iter().map(|tab| tab_row(tab, hidden)));
            continue;
        };
        let hosts: Vec<&str> = loose.iter().filter_map(|tab| tab.host.as_deref()).collect();
        let stacked = grouped(id, &hosts);
        let mut placed: HashSet<&str> = HashSet::new();
        for tab in &loose {
            let Some(host) = tab.host.as_deref().filter(|h| stacked.contains(*h)) else {
                rows.push(tab_row(tab, hidden));
                continue;
            };
            if !placed.insert(host) {
                continue;
            }
            let members: Vec<Id> = loose
                .iter()
                .filter(|t| t.host.as_deref() == Some(host))
                .map(|t| t.id)
                .collect();
            let collapsed = space.collapsed_groups.iter().any(|h| h == host);
            rows.push(Row::Group {
                space: id.clone(),
                host: host.to_owned(),
                members: members.clone(),
                collapsed,
                hidden,
            });
            rows.extend(members.into_iter().map(|id| Row::Tab {
                id,
                hidden: hidden || collapsed,
            }));
        }
        rows.push(Row::NewTab {
            space: id.clone(),
            hidden,
        });
    }
    rows
}

/// The tabs of `rows` that are not hidden, top to bottom.
pub fn visible_tabs<Id: Copy>(rows: &[Row<Id>]) -> Vec<Id> {
    rows.iter()
        .filter_map(|row| match row {
            Row::Tab { id, hidden: false } => Some(*id),
            _ => None,
        })
        .collect()
}

/// `tabs` with the right tab of `split` moved after the left one, taking its section; neither is
/// grouped by site.
fn split_ordered<Id: Copy + Eq>(
    tabs: &[SidebarTab<Id>],
    split: Option<(Id, Id)>,
) -> Vec<SidebarTab<Id>> {
    let mut tabs = tabs.to_vec();
    let Some((left, right)) = split else {
        return tabs;
    };
    let (Some(l), Some(r)) = (
        tabs.iter().position(|t| t.id == left),
        tabs.iter().position(|t| t.id == right),
    ) else {
        return tabs;
    };
    let right_tab = tabs.remove(r);
    let l = if r < l { l - 1 } else { l };
    tabs[l].host = None;
    let paired = SidebarTab {
        id: right_tab.id,
        pinned: tabs[l].pinned,
        folder: tabs[l].folder.clone(),
        host: None,
    };
    tabs.insert(l + 1, paired);
    tabs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u32) -> SidebarTab<u32> {
        SidebarTab {
            id,
            pinned: false,
            folder: None,
            host: None,
        }
    }

    fn on(id: u32, host: &str) -> SidebarTab<u32> {
        SidebarTab {
            host: Some(host.into()),
            ..tab(id)
        }
    }

    fn space(id: &str, tabs: Vec<SidebarTab<u32>>) -> SidebarSpace<u32> {
        SidebarSpace {
            space: Some(SpaceId::new(id)),
            listed: true,
            collapsed: false,
            tabs,
            folders: Vec::new(),
            collapsed_groups: Vec::new(),
        }
    }

    /// Groups sites with 3 or more tabs.
    fn three_or_more(_: &SpaceId, hosts: &[&str]) -> HashSet<String> {
        hosts
            .iter()
            .filter(|h| hosts.iter().filter(|o| o == h).count() >= 3)
            .map(|h| (*h).to_owned())
            .collect()
    }

    #[test]
    fn groups_list_their_tabs_at_the_first_ones_place() {
        let tabs = vec![on(1, "a"), on(2, "b"), on(3, "a"), tab(4), on(5, "a")];
        let rows = rows(&[space("s", tabs)], None, three_or_more);
        assert_eq!(visible_tabs(&rows), [1, 3, 5, 2, 4]);
        assert!(
            matches!(&rows[2], Row::Group { host, members, .. } if host == "a" && *members == [1, 3, 5])
        );
    }

    #[test]
    fn collapsed_groups_folders_and_spaces_hide_their_tabs() {
        let mut grouped = space("s", vec![on(1, "a"), on(2, "a"), on(3, "a"), tab(4)]);
        grouped.collapsed_groups = vec!["a".into()];
        let mut folder = space(
            "t",
            vec![
                SidebarTab {
                    folder: Some("f".into()),
                    ..tab(5)
                },
                tab(6),
            ],
        );
        folder.folders = vec![("f".into(), true)];
        let mut collapsed = space("u", vec![tab(7)]);
        collapsed.collapsed = true;
        let mut unlisted = space("v", vec![tab(8)]);
        unlisted.listed = false;
        let rows = rows(&[grouped, folder, collapsed, unlisted], None, three_or_more);
        assert_eq!(visible_tabs(&rows), [4, 6]);
        assert!(rows.contains(&Row::Space {
            space: SpaceId::new("u"),
            hidden: false
        }));
        assert!(rows.contains(&Row::Space {
            space: SpaceId::new("v"),
            hidden: true
        }));
    }

    #[test]
    fn pinned_then_folders_then_others() {
        let mut s = space(
            "s",
            vec![
                tab(1),
                SidebarTab {
                    folder: Some("f".into()),
                    ..tab(2)
                },
                SidebarTab {
                    pinned: true,
                    ..tab(3)
                },
                SidebarTab {
                    folder: Some("gone".into()),
                    ..tab(4)
                },
            ],
        );
        s.folders = vec![("f".into(), false)];
        assert_eq!(visible_tabs(&rows(&[s], None, three_or_more)), [3, 2, 1, 4]);
    }

    #[test]
    fn the_right_split_tab_follows_the_left_one_and_is_not_grouped() {
        let tabs = vec![
            on(1, "a"),
            SidebarTab {
                pinned: true,
                ..tab(2)
            },
            on(3, "a"),
            on(4, "a"),
            on(5, "a"),
        ];
        let rows = rows(&[space("s", tabs)], Some((2, 3)), three_or_more);
        assert_eq!(visible_tabs(&rows), [2, 3, 1, 4, 5]);
    }

    #[test]
    fn each_space_ends_with_new_tab_which_is_not_counted() {
        let mut folder_last = space(
            "s",
            vec![
                tab(1),
                SidebarTab {
                    folder: Some("f".into()),
                    ..tab(2)
                },
            ],
        );
        folder_last.folders = vec![("f".into(), false)];
        let empty = space("e", Vec::new());
        let mut collapsed = space("c", vec![tab(3)]);
        collapsed.collapsed = true;
        let mut unlisted = space("u", vec![tab(4)]);
        unlisted.listed = false;
        let rows = rows(
            &[folder_last, empty, collapsed, unlisted],
            None,
            three_or_more,
        );
        let new_tab = |id: &str, hidden| Row::NewTab {
            space: SpaceId::new(id),
            hidden,
        };
        // After the loose tab that follows the folder, and right below an empty space's header.
        assert_eq!(
            rows[4],
            Row::Tab {
                id: 1,
                hidden: false
            }
        );
        assert_eq!(rows[5], new_tab("s", false));
        assert_eq!(rows[8], new_tab("e", false));
        assert_eq!(rows[12], new_tab("c", true));
        assert_eq!(rows[16], new_tab("u", true));
        assert_eq!(visible_tabs(&rows), [2, 1]);
    }

    #[test]
    fn new_tab_follows_groups_and_the_split_pair() {
        let tabs = vec![on(1, "a"), on(2, "a"), on(3, "a"), tab(4), tab(5)];
        let rows = rows(&[space("s", tabs)], Some((4, 5)), three_or_more);
        assert!(matches!(
            rows.last(),
            Some(Row::NewTab { hidden: false, .. })
        ));
        assert_eq!(visible_tabs(&rows), [1, 2, 3, 4, 5]);
    }

    fn dividers(rows: &[Row<u32>]) -> Vec<(&str, bool)> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Divider { space, hidden } => Some((space.as_str(), *hidden)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn listed_spaces_are_divided_from_the_one_before() {
        let mut collapsed = space("b", vec![tab(2)]);
        collapsed.collapsed = true;
        let all = [space("a", vec![tab(1)]), collapsed, space("c", Vec::new())];
        let rows = rows(&all, None, three_or_more);
        // Not above the first space, and between collapsed spaces as well.
        assert_eq!(dividers(&rows), [("a", true), ("b", false), ("c", false)]);
        assert!(matches!(&rows[0], Row::Divider { .. }));
        assert!(matches!(&rows[1], Row::Space { .. }));
    }

    #[test]
    fn a_single_listed_space_has_no_divider() {
        let mut first = space("a", vec![tab(1)]);
        first.listed = false;
        let mut last = space("c", vec![tab(3)]);
        last.listed = false;
        let rows = rows(
            &[first, space("b", vec![tab(2)]), last],
            None,
            three_or_more,
        );
        assert_eq!(dividers(&rows), [("a", true), ("b", true), ("c", true)]);
    }

    #[test]
    fn private_lists_have_no_header_or_groups() {
        let private = SidebarSpace {
            space: None,
            ..space("x", vec![on(1, "a"), on(2, "a"), on(3, "a")])
        };
        let rows = rows(&[private], None, three_or_more);
        assert_eq!(rows.len(), 3);
        assert_eq!(visible_tabs(&rows), [1, 2, 3]);
    }
}
