// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! History > Recently Closed: closed tabs of the front normal window and closed normal windows.

use noctis_core::tab_layout::Placement;
use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSImage, NSMenu, NSMenuItem};
use objc2_foundation::{NSCopying, NSSize, NSString};

use super::command::{Command, command_item, set_item_command};
use super::{WindowController, WindowKind};
use crate::cocoa::menu_item;
use crate::session::{SavedTab, SavedWindow};
use crate::space::SpaceId;

/// Tabs listed in the menu, newest first.
const MENU_TABS: usize = 15;
/// Closed windows kept for reopening.
const MAX_CLOSED_WINDOWS: usize = 5;
const TITLE_MAX_CHARS: usize = 60;
const ICON_SIZE: f64 = 16.0;

/// A closed tab with its former index, reopened with ⇧⌘T or from the menu.
pub(crate) struct ClosedTab {
    /// Names it in menus and on the new tab page while the list changes.
    pub(crate) id: u64,
    pub(crate) index: usize,
    pub(crate) saved: SavedTab,
    pub(crate) favicon: Option<Retained<NSImage>>,
    pub(crate) closed_at: Retained<objc2_foundation::NSDate>,
}

struct ClosedWindow {
    id: u64,
    saved: SavedWindow,
}

thread_local! {
    /// Newest last.
    static CLOSED_WINDOWS: RefCell<Vec<ClosedWindow>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

/// A new ID for a closed tab or window.
pub(crate) fn next_id() -> u64 {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// Forgets closed tabs and windows of `space` (every space when `None`); a closed window keeps
/// its tabs of other spaces.
pub(crate) fn forget(space: Option<&SpaceId>) {
    let matches =
        |tab: &crate::session::SavedTab| space.is_none_or(|s| tab.space.as_ref() == Some(s));
    CLOSED_WINDOWS.with_borrow_mut(|windows| {
        for ClosedWindow { saved: window, .. } in windows.iter_mut() {
            let kept: Vec<bool> = window.tabs.iter().map(|tab| !matches(tab)).collect();
            let mut index = 0;
            window.tabs.retain(|_| {
                index += 1;
                kept[index - 1]
            });
            window.selected = window
                .selected
                .iter()
                .filter_map(|index| kept_index(&kept, *index))
                .collect();
            if window
                .current
                .as_ref()
                .is_some_and(|c| space.is_none_or(|s| s == c))
            {
                window.current = None;
            }
            window.splits = window
                .splits
                .iter()
                .filter_map(|pair| {
                    Some(noctis_core::split_pairs::Pair {
                        left: kept_index(&kept, pair.left)?,
                        right: kept_index(&kept, pair.right)?,
                        ratio: pair.ratio,
                    })
                })
                .collect();
            window
                .terminals
                .retain(|saved| space.is_some_and(|s| *s != saved.space));
            window
                .open_terminals
                .retain(|id| space.is_some_and(|s| s != id));
        }
        windows.retain(|window| !window.saved.tabs.is_empty());
    });
    for controller in super::all_controllers() {
        controller
            .ivars()
            .closed_tabs
            .borrow_mut()
            .retain(|closed| !matches(&closed.saved));
        controller.refresh_new_tab_page();
    }
}

/// Index of tab `index` among the kept tabs; `None` if it was removed.
fn kept_index(kept: &[bool], index: usize) -> Option<usize> {
    kept.get(index)
        .copied()?
        .then(|| kept[..index].iter().filter(|k| **k).count())
}

impl WindowController {
    /// Raw IDs of this window's tabs in `space` (all tabs when `None`).
    pub(crate) fn tab_ids_in_space(&self, space: Option<&SpaceId>) -> Vec<u64> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| space.is_none_or(|s| tab.scope.space() == Some(s)))
            .map(|tab| tab.id.raw())
            .collect()
    }
}

pub(crate) fn remember_window(saved: SavedWindow) {
    if saved.tabs.is_empty() {
        return;
    }
    CLOSED_WINDOWS.with_borrow_mut(|windows| {
        windows.push(ClosedWindow {
            id: next_id(),
            saved,
        });
        if windows.len() > MAX_CLOSED_WINDOWS {
            windows.remove(0);
        }
    });
}

fn front_normal_controller() -> Option<Retained<WindowController>> {
    super::front_controller()
        .filter(|c| !c.is_private())
        .or_else(|| {
            super::all_controllers()
                .into_iter()
                .rev()
                .find(|c| !c.is_private())
        })
}

fn short(title: &str, url: &str) -> String {
    let text = if title.trim().is_empty() { url } else { title };
    if text.chars().count() > TITLE_MAX_CHARS {
        let cut: String = text.chars().take(TITLE_MAX_CHARS - 1).collect();
        format!("{cut}…")
    } else {
        text.to_owned()
    }
}

/// Rebuilds the submenu right before it opens.
pub(crate) fn fill_menu(menu: &NSMenu, mtm: MainThreadMarker) {
    menu.removeAllItems();
    let controller = front_normal_controller();
    let mut any = false;
    if let Some(controller) = &controller {
        let closed = controller.ivars().closed_tabs.borrow();
        for tab in closed.iter().rev().take(MENU_TABS) {
            let item = command_item(
                mtm,
                &short(&tab.saved.title, &tab.saved.url),
                controller,
                &Command::ReopenClosedTab { closed: tab.id },
            );
            item.setToolTip(Some(&NSString::from_str(&tab.saved.url)));
            let icon = tab
                .favicon
                .as_ref()
                // Copied, since the size is set below and the default icon is shared.
                .map_or_else(
                    || super::sidebar::default_favicon().copy(),
                    |image| image.copy(),
                );
            icon.setSize(NSSize::new(ICON_SIZE, ICON_SIZE));
            item.setImage(Some(&icon));
            menu.addItem(&item);
            any = true;
        }
    }
    let windows: Vec<(u64, String, usize)> = CLOSED_WINDOWS.with_borrow(|windows| {
        windows
            .iter()
            .map(|ClosedWindow { id, saved: w }| {
                let active = w
                    .selected
                    .iter()
                    .filter_map(|index| w.tabs.get(*index))
                    .find(|t| t.space == w.current)
                    .or_else(|| w.tabs.first());
                let title = active.map_or_else(String::new, |t| short(&t.title, &t.url));
                (*id, title, w.tabs.len())
            })
            .collect()
    });
    if !windows.is_empty() {
        if any {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        for (id, title, count) in windows.iter().rev() {
            let item = menu_item(
                mtm,
                &tr!("menu-closed-window", title = title.as_str(), count = *count),
                None,
                "",
            );
            if let Some(controller) = &controller {
                set_item_command(
                    &item,
                    controller,
                    &Command::ReopenClosedWindow { closed: *id },
                );
            }
            menu.addItem(&item);
            any = true;
        }
    }
    if !any {
        let item = menu_item(mtm, &tr!("menu-recently-closed-empty"), None, "");
        item.setEnabled(false);
        menu.addItem(&item);
    }
}

impl WindowController {
    /// Reopens the closed tab at `position` (in `closed_tabs`) at its former index.
    pub(crate) fn reopen_closed_tab_at(&self, position: usize) {
        let closed = {
            let mut list = self.ivars().closed_tabs.borrow_mut();
            (position < list.len()).then(|| list.remove(position))
        };
        let Some(closed) = closed else {
            return;
        };
        let scope = self.scope_for_new_tab(closed.saved.space.as_ref());
        let configuration = self.configuration_for(&scope);
        // Before the first tab of the same space now at or after the former index.
        let placement = {
            let tabs = self.ivars().tabs.borrow();
            let layout = tabs.layout();
            layout
                .order()
                .into_iter()
                .skip(closed.index)
                .find(|t| layout.scope_of(*t) == Some(&scope))
                .map_or(Placement::End, Placement::Before)
        };
        let (id, _) = self.insert_tab(
            scope,
            &configuration,
            None,
            Some(closed.saved),
            super::Activation::Background,
            placement,
        );
        self.activate_tab(id);
        if let Some(window) = self.ivars().window.get()
            && let Some(web_view) = self.active_web_view()
        {
            window.makeFirstResponder(Some(&web_view));
        }
    }

    /// Reopens the closed tab `id` if this window still has it.
    pub(crate) fn reopen_closed_tab_by_id(&self, id: u64) {
        let position = self
            .ivars()
            .closed_tabs
            .borrow()
            .iter()
            .position(|closed| closed.id == id);
        if let Some(position) = position {
            self.reopen_closed_tab_at(position);
        }
    }
}

/// Reopens the closed window `id` if it is still kept.
pub(crate) fn reopen_window(mtm: MainThreadMarker, id: u64) {
    let saved = CLOSED_WINDOWS.with_borrow_mut(|windows| {
        let position = windows.iter().position(|w| w.id == id)?;
        Some(windows.remove(position).saved)
    });
    if let Some(saved) = saved {
        crate::app::open_browser_window(mtm, Some(saved), None, WindowKind::Normal);
    }
}

#[cfg(test)]
mod tests {
    use super::kept_index;

    #[test]
    fn kept_indices_skip_removed_tabs() {
        let kept = [true, false, true, true];
        assert_eq!(kept_index(&kept, 0), Some(0));
        assert_eq!(kept_index(&kept, 1), None);
        assert_eq!(kept_index(&kept, 3), Some(2));
        assert_eq!(kept_index(&kept, 4), None);
    }
}
