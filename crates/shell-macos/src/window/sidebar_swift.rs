// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The sidebar's list drawn in Swift (`NOCTIS_SWIFT_UI=1`). The scroll view around it, the order
//! of the rows, the menus and what each click does stay here.

use std::cell::RefCell;
use std::collections::HashMap;

use noctis_core::sidebar_rows::Row;
use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, Message};
use objc2_app_kit::{NSImage, NSMenu, NSView};
use objc2_foundation::NSPoint;

use super::sidebar::{SIDEBAR_PADDING, TAB_ROW_HEIGHT};
use super::sidebar::{SidebarSnapshot, TabRowContent};
use super::snapshot::Change;
use super::spaces::{ListView, first_character, gaps_after};
use super::tab_activity::Dot;
use super::{TabId, WindowController, space_order, tab_groups};
use crate::space::{self, SpaceId};
use crate::swift_ui::contract::{
    Action, PrivateNewTab, PrivateNewTabAction, SidebarAction, SidebarDot, SidebarIcon, SidebarRow,
    SidebarTab, SidebarTabsChange, SidebarTarget, SidebarUpdate,
};
use crate::swift_ui::{CommandOwner, SwiftView};

/// Favicons are sent this many pixels wide: 16 points at 2x.
const FAVICON_PIXELS: f64 = 32.0;
/// The list's spacing between rows, which space headers may replace with their own gap.
const ROW_GAP: f64 = crate::ui::tokens::spacing::STANDARD;

/// The Swift list and the favicons it has been sent.
pub(crate) struct SidebarSwift {
    view: SwiftView,
    icons: RefCell<Icons>,
}

/// Favicons by image, with the key Swift knows each by. The images are kept so a key never names
/// another image at the same address.
#[derive(Clone, Default)]
struct Icons {
    next: u64,
    keys: HashMap<usize, (Retained<NSImage>, u64)>,
}

impl Icons {
    /// The key of `image` (0 for none), with its PNG added to `new` if Swift does not have it.
    fn key(&mut self, image: Option<&Retained<NSImage>>, new: &mut Vec<SidebarIcon>) -> u64 {
        let Some(image) = image else {
            return 0;
        };
        let address = Retained::as_ptr(image) as usize;
        if let Some((_, key)) = self.keys.get(&address) {
            return *key;
        }
        let Some(png) = crate::cocoa::png_data(image, FAVICON_PIXELS) else {
            return 0;
        };
        self.next += 1;
        let key = self.next;
        self.keys.insert(address, (image.clone(), key));
        new.push(SidebarIcon {
            key,
            png: crate::swift_ui::base64(&png),
        });
        key
    }

    /// Forgets the images no row uses, as Swift does after a full snapshot.
    fn keep(&mut self, used: &[u64]) {
        self.keys.retain(|_, (_, key)| used.contains(key));
    }
}

impl WindowController {
    /// Makes the Swift list, or None without `NOCTIS_SWIFT_UI=1` or if it could not be made.
    pub(super) fn make_swift_sidebar(&self) -> Option<Retained<NSView>> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let mut icons = Icons::default();
        let snapshot = self.sidebar_snapshot();
        let (first, _) = self.swift_sidebar_snapshot(&snapshot, &mut icons);
        let window = Weak::from(self);
        let view = crate::swift_ui::make_sidebar_view(
            CommandOwner::window(self),
            &first,
            move |action| {
                if let (Some(window), Action::Sidebar { action }) = (window.load(), action) {
                    window.perform_sidebar(action);
                }
            },
        )?;
        let ns_view = view.view.clone();
        let _ = self.ivars().sidebar_swift.set(SidebarSwift {
            view,
            icons: RefCell::new(icons),
        });
        Some(ns_view)
    }

    /// Whether the list is drawn in Swift.
    pub(crate) fn sidebar_in_swift(&self) -> bool {
        self.ivars().sidebar_swift.get().is_some()
    }

    /// Sends the whole list.
    pub(super) fn refresh_swift_sidebar(&self) {
        let Some(swift) = self.ivars().sidebar_swift.get() else {
            return;
        };
        let restore = if self.is_private() {
            None
        } else {
            self.list_position_to_restore()
        };
        self.regroup_sites();
        let snapshot = self.sidebar_snapshot();
        let (full, used) = self.swift_sidebar_snapshot(&snapshot, &mut swift.icons.borrow_mut());
        swift.icons.borrow_mut().keep(&used);
        swift.view.update(&SidebarUpdate::Full { snapshot: full });
        self.show_sidebar_snapshot(snapshot);
        if let Some(y) = restore {
            // After Swift has the new rows, which reach it on a later turn.
            let window = Weak::from(self);
            crate::swift_ui::defer_to_swift(move || {
                if let Some(window) = window.load() {
                    window.scroll_list_to(y);
                }
            });
        }
    }

    pub(super) fn update_swift_sidebar(&self, update: &SidebarUpdate) {
        if let Some(swift) = self.ivars().sidebar_swift.get() {
            swift.view.update(update);
        }
    }

    /// The list for a slide: the current one, or `space`'s as if it were current, with the tab it
    /// would select highlighted. Favicons Swift lacks come with it without counting as sent, since
    /// only the slide's copy receives them.
    pub(super) fn swift_slide_snapshot(
        &self,
        space: Option<&SpaceId>,
    ) -> Option<crate::swift_ui::contract::SidebarSnapshot> {
        let swift = self.ivars().sidebar_swift.get()?;
        let mut icons = swift.icons.borrow().clone();
        let Some(space) = space else {
            let snapshot = self.sidebar_snapshot();
            return Some(self.swift_sidebar_snapshot(&snapshot, &mut icons).0);
        };
        let selected = self.space_selection(space).map(tab_key);
        let (mut full, _) = self.with_listed_space(space, || {
            let snapshot = self.sidebar_snapshot();
            self.swift_sidebar_snapshot(&snapshot, &mut icons)
        });
        for tab in &mut full.tabs {
            tab.active = Some(tab.id) == selected;
        }
        Some(full)
    }

    /// Sends the tab rows whose content changed, or the whole list if its rows may have.
    pub(super) fn refresh_swift_tab_rows(
        &self,
        snapshot: SidebarSnapshot,
        change: Option<Change<TabId>>,
    ) {
        let Some(swift) = self.ivars().sidebar_swift.get() else {
            return;
        };
        let changed = match change {
            Some(Change::Stale) => return,
            Some(Change::Items(changed)) => changed,
            Some(Change::Structure) | None => {
                self.refresh_swift_sidebar();
                return;
            }
        };
        if !changed.is_empty() {
            let mut icons = Vec::new();
            let tabs = snapshot
                .rows
                .iter()
                .filter(|(id, _)| changed.contains(id))
                .map(|(_, content)| swift_tab(content, &mut swift.icons.borrow_mut(), &mut icons))
                .collect();
            swift.view.update(&SidebarUpdate::Tabs {
                change: SidebarTabsChange {
                    seq: snapshot.seq,
                    tabs,
                    icons,
                },
            });
        }
        self.show_sidebar_snapshot(snapshot);
    }

    /// The contract's snapshot for `snapshot`, with the favicon keys it uses.
    fn swift_sidebar_snapshot(
        &self,
        snapshot: &SidebarSnapshot,
        icons: &mut Icons,
    ) -> (crate::swift_ui::contract::SidebarSnapshot, Vec<u64>) {
        let mut new = Vec::new();
        let tabs: Vec<SidebarTab> = snapshot
            .rows
            .iter()
            .map(|(_, content)| swift_tab(content, icons, &mut new))
            .collect();
        let icon_of = |id: &TabId| {
            snapshot
                .rows
                .iter()
                .zip(&tabs)
                .find(|((tab, _), _)| tab == id)
                .map_or(0, |(_, tab)| tab.icon)
        };
        let structure = &snapshot.structure;
        let compact = structure.compact;
        let gaps = gaps_above(&structure.rows, compact);
        let all_spaces = self.shows_all_spaces();
        let current = self.listed_space();
        let mut group_names = structure.group_names.iter();
        let rows = structure
            .rows
            .iter()
            .enumerate()
            .filter_map(|(position, row)| match row {
                Row::Space { space: id, hidden } => {
                    let space = space::get(id)?;
                    Some(SidebarRow::Space {
                        space: id.as_str().to_owned(),
                        initial: first_character(&space.name),
                        collapsible: all_spaces,
                        collapsed: all_spaces && self.ivars().tabs.borrow().is_collapsed(id),
                        current: current.as_ref() == Some(id),
                        dot: swift_dot(self.space_dot(id)),
                        mark: swift_dot(self.initial_mark(id)),
                        hidden: *hidden,
                        gap: gaps[position],
                        name: space.name,
                        profile: profile_key(id),
                    })
                }
                Row::Folder {
                    space: Some(space),
                    folder,
                    hidden,
                } => {
                    let found = tab_groups::folders(Some(space))
                        .into_iter()
                        .find(|f| f.id == *folder)?;
                    Some(SidebarRow::Folder {
                        space: space.as_str().to_owned(),
                        folder: folder.clone(),
                        name: found.name,
                        collapsed: found.collapsed,
                        hidden: *hidden,
                    })
                }
                Row::Folder { space: None, .. } => None,
                Row::Group {
                    space,
                    host,
                    members,
                    collapsed,
                    hidden,
                } => Some(SidebarRow::Group {
                    space: space.as_str().to_owned(),
                    host: host.clone(),
                    name: crate::ui::display_text(group_names.next()?).into_owned(),
                    count: u32::try_from(members.len()).unwrap_or(u32::MAX),
                    icon: members.first().map_or(0, icon_of),
                    collapsed: *collapsed,
                    hidden: *hidden,
                }),
                Row::Tab { id, hidden } => Some(SidebarRow::Tab {
                    id: tab_key(*id),
                    hidden: *hidden,
                    split: match structure.split {
                        Some((left, _)) if left == *id => 1,
                        Some((_, right)) if right == *id => 2,
                        _ => 0,
                    },
                }),
                Row::NewTab { space: id, hidden } => Some(SidebarRow::NewTab {
                    space: id.as_str().to_owned(),
                    name: space::get(id).map_or_else(String::new, |s| s.name),
                    hidden: *hidden,
                }),
            })
            .collect();
        let used = tabs.iter().map(|tab| tab.icon).collect();
        (
            crate::swift_ui::contract::SidebarSnapshot {
                seq: snapshot.seq,
                rows,
                tabs,
                icons: new,
                compact,
            },
            used,
        )
    }

    fn perform_sidebar(&self, action: SidebarAction) {
        let tab = tab_of_key;
        match action {
            SidebarAction::SelectTab { id } => {
                if let Some(id) = tab(id) {
                    self.activate_tab(id);
                }
            }
            SidebarAction::BeginTabDrag { id, previous } => {
                if let Some(id) = tab(id) {
                    self.begin_swift_tab_drag(id, tab(previous).filter(|_| previous != 0));
                }
            }
            // The tab may be gone already.
            SidebarAction::CancelTabDrag { id } => self.cancel_swift_tab_drag(id),
            SidebarAction::CloseTab { id } => {
                if let Some(id) = tab(id) {
                    self.close_tab_by_id(id);
                }
            }
            SidebarAction::UnpinTab { id } => {
                if let Some(id) = tab(id) {
                    self.toggle_pin(id);
                }
            }
            SidebarAction::ToggleMute { id } => {
                if let Some(id) = tab(id) {
                    self.toggle_mute(id);
                }
            }
            SidebarAction::ToggleSpace { space } => {
                if let Some(space) = space::get(&SpaceId::new(space)) {
                    self.toggle_space_collapse(&space.id);
                }
            }
            SidebarAction::ToggleFolder { space, folder } => {
                Self::toggle_folder(&SpaceId::new(space), &folder);
            }
            SidebarAction::ToggleGroup { space, host } => {
                self.toggle_stack(SpaceId::new(space), host);
            }
            SidebarAction::NewTab { space } => match space::get(&SpaceId::new(space)) {
                Some(space) => self.new_tab_in_space(&space),
                None => self.open_blank_tab(),
            },
            SidebarAction::Menu { target, x, y } => {
                if let Some(menu) = self.sidebar_menu(target) {
                    self.pop_up_sidebar_menu(&menu, x, y);
                }
            }
            SidebarAction::MoveTab { id, target } => {
                if let Some(id) = tab(id) {
                    self.move_swift_dragged_tab(id, &target);
                }
            }
            SidebarAction::DragTabOutside { id, x, y } => {
                if let Some(id) = tab(id) {
                    self.drag_swift_tab_outside(id, NSPoint::new(x, y));
                }
            }
            SidebarAction::DropTab {
                id,
                merge,
                outside,
                x,
                y,
            } => {
                if let Some(id) = tab(id) {
                    let merge = tab(merge).filter(|_| merge != 0);
                    self.drop_swift_tab(id, merge, outside.then(|| NSPoint::new(x, y)));
                }
            }
            SidebarAction::MoveSpace {
                space,
                position,
                order,
            } => {
                if let Ok(position) = usize::try_from(position) {
                    space_order::move_space_in_order(&SpaceId::new(space), position, &order);
                }
            }
        }
    }

    fn sidebar_menu(&self, target: SidebarTarget) -> Option<Retained<NSMenu>> {
        match target {
            SidebarTarget::Tab { id } => {
                let id = tab_of_key(id)?;
                self.ivars().tabs.borrow().find(id)?;
                Some(self.tab_context_menu(id))
            }
            SidebarTarget::Space { space } => self.space_context_menu(&SpaceId::new(space), false),
            SidebarTarget::Folder { space, folder } => {
                let space = SpaceId::new(space);
                tab_groups::folders(Some(&space))
                    .iter()
                    .any(|f| f.id == folder)
                    .then(|| self.folder_menu(&space, &folder))
            }
            SidebarTarget::Group { space, host } => {
                Some(self.stack_menu(&SpaceId::new(space), &host))
            }
            SidebarTarget::NewTab { space } => {
                Some(self.new_tab_row_menu(Some(&SpaceId::new(space))))
            }
            SidebarTarget::List => Some(self.tab_list_context_menu()),
        }
    }

    /// Opens `menu` at `x`, `y` in the list (top-left origin).
    fn pop_up_sidebar_menu(&self, menu: &NSMenu, x: f64, y: f64) {
        let Some(view) = self
            .ivars()
            .sidebar_swift
            .get()
            .map(|s| s.view.view.retain())
        else {
            return;
        };
        let y = if view.isFlipped() {
            y
        } else {
            view.bounds().size.height - y
        };
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(x, y), Some(&view));
    }
}

fn swift_tab(content: &TabRowContent, icons: &mut Icons, new: &mut Vec<SidebarIcon>) -> SidebarTab {
    SidebarTab {
        id: tab_key(content.close.id),
        label: content.label.clone(),
        active: content.active,
        icon: icons.key(content.favicon.as_ref(), new),
        pinned: content.close.pinned,
        busy: content.close.busy,
        muted: content.muted,
        playing: content.playing,
        indent: content.indent,
    }
}

/// The gap above each of `rows` when shown: a space header's from the spacing around spaces, the
/// list's spacing for other rows.
fn gaps_above(rows: &[Row<TabId>], compact: bool) -> Vec<f64> {
    let shown: Vec<(ListView, bool)> = rows
        .iter()
        .map(|row| match row {
            Row::Space { hidden, .. } => (ListView::Header, !hidden),
            Row::NewTab { hidden, .. } => (ListView::Other, !hidden && !compact),
            Row::Folder { hidden, .. } | Row::Group { hidden, .. } | Row::Tab { hidden, .. } => {
                (ListView::Other, !hidden)
            }
        })
        .collect();
    let after = gaps_after(&shown);
    (0..rows.len())
        .map(|position| {
            let above = (0..position).rev().find(|&i| shown[i].1);
            above
                .and_then(|i| after[i])
                .or_else(|| position.checked_sub(1).and_then(|i| after[i]))
                .unwrap_or(ROW_GAP)
        })
        .collect()
}

pub(super) fn swift_dot(dot: Dot) -> SidebarDot {
    match dot {
        Dot::Hidden => SidebarDot::None,
        Dot::Busy => SidebarDot::Busy,
        Dot::Attention => SidebarDot::Attention,
        Dot::Unread => SidebarDot::Unread,
    }
}

/// How Swift names a tab.
/// The ID of `space`'s profile, empty if it has none.
fn profile_key(space: &SpaceId) -> String {
    space::profile_of(space).map_or_else(String::new, |profile| profile.as_str().to_owned())
}

pub(super) fn tab_key(id: TabId) -> u64 {
    u64::try_from(id.tag()).unwrap_or(0)
}

fn tab_of_key(key: u64) -> Option<TabId> {
    TabId::from_tag(isize::try_from(key).ok()?)
}

/// A private window's New Tab row and what it last showed.
pub(super) struct PrivateNewTabSwift {
    view: SwiftView,
    shown: PrivateNewTab,
}

impl WindowController {
    fn private_new_tab_row(&self) -> PrivateNewTab {
        PrivateNewTab {
            title: tr!("menu-new-tab"),
            compact: self.ivars().sidebar_compact.get(),
        }
    }

    /// Puts the Swift New Tab row at the top of a private window's `sidebar`; None without
    /// `NOCTIS_SWIFT_UI=1` or if it could not be made.
    pub(super) fn add_swift_private_new_tab_row(
        &self,
        sidebar: &NSView,
    ) -> Option<Retained<NSView>> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let row = self.private_new_tab_row();
        let window = Weak::from(self);
        let view = crate::swift_ui::make_private_new_tab_view(
            CommandOwner::window(self),
            &row,
            move |action| {
                if let (Some(window), Action::PrivateNewTab { action }) = (window.load(), action) {
                    window.perform_private_new_tab(&action);
                }
            },
        )?;
        let ns_view = view.view.clone();
        sidebar.addSubview(&ns_view);
        for constraint in [
            ns_view
                .topAnchor()
                .constraintEqualToAnchor_constant(&sidebar.topAnchor(), SIDEBAR_PADDING),
            ns_view
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), SIDEBAR_PADDING),
            ns_view
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -SIDEBAR_PADDING),
            ns_view
                .heightAnchor()
                .constraintEqualToConstant(TAB_ROW_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        *self.ivars().private_new_tab_swift.borrow_mut() =
            Some(PrivateNewTabSwift { view, shown: row });
        Some(ns_view)
    }

    /// Hides the private window's New Tab title in the narrow sidebar.
    pub(super) fn refresh_swift_private_new_tab_row(&self) {
        let row = self.private_new_tab_row();
        let mut shown = self.ivars().private_new_tab_swift.borrow_mut();
        if let Some(swift) = shown.as_mut()
            && swift.shown != row
        {
            swift.view.update(&row);
            swift.shown = row;
        }
    }

    fn perform_private_new_tab(&self, action: &PrivateNewTabAction) {
        match action {
            PrivateNewTabAction::Press => self.open_blank_tab(),
            PrivateNewTabAction::Menu { x, y } => {
                let Some(view) = self
                    .ivars()
                    .private_new_tab_swift
                    .borrow()
                    .as_ref()
                    .map(|swift| swift.view.view.clone())
                else {
                    return;
                };
                let menu = self.new_tab_row_menu(None);
                let point = if view.isFlipped() {
                    NSPoint::new(*x, *y)
                } else {
                    NSPoint::new(*x, view.bounds().size.height - y)
                };
                menu.popUpMenuPositioningItem_atLocation_inView(None, point, Some(&view));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, hidden: bool) -> Row<TabId> {
        Row::Tab {
            id: tab_of_key(id).unwrap(),
            hidden,
        }
    }

    fn header(name: &str, hidden: bool) -> Row<TabId> {
        Row::Space {
            space: SpaceId::new(name),
            hidden,
        }
    }

    #[test]
    fn spaces_are_set_apart_by_their_gaps() {
        let rows = [
            header("a", false),
            tab(1, false),
            header("b", false),
            header("c", false),
            tab(2, true),
        ];
        let gaps = gaps_above(&rows, false);
        assert_eq!(gaps[1], ROW_GAP);
        assert_eq!(gaps[2], crate::ui::tokens::spacing::SECTION);
        // Right after another header (a collapsed space), the gap is small.
        assert_eq!(gaps[3], crate::ui::tokens::spacing::SMALL);
    }

    #[test]
    fn swift_names_tabs_by_their_tags() {
        let id = tab_of_key(7).unwrap();
        assert_eq!(tab_key(id), 7);
        assert_eq!(tab_of_key(u64::MAX), None);
    }
}
