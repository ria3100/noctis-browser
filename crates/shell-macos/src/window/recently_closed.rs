// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! History > Recently Closed: closed tabs of the front normal window and closed normal windows.

use noctis_core::tab_layout::Placement;
use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSImage, NSMenu, NSMenuItem};
use objc2_foundation::{NSCopying, NSSize, NSString};

use super::{WindowController, WindowKind};
use crate::cocoa::{TargetAction, menu_item};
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
    pub(crate) index: usize,
    pub(crate) saved: SavedTab,
    pub(crate) favicon: Option<Retained<NSImage>>,
    pub(crate) closed_at: Retained<objc2_foundation::NSDate>,
}

thread_local! {
    /// Newest last.
    static CLOSED_WINDOWS: RefCell<Vec<SavedWindow>> = const { RefCell::new(Vec::new()) };
}

/// Forgets closed tabs and windows of `space` (every space when `None`); a closed window keeps
/// its tabs of other spaces.
pub(crate) fn forget(space: Option<&SpaceId>) {
    let matches =
        |tab: &crate::session::SavedTab| space.is_none_or(|s| tab.space.as_ref() == Some(s));
    CLOSED_WINDOWS.with_borrow_mut(|windows| {
        for window in windows.iter_mut() {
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
            window.split = window.split.and_then(|(left, right)| {
                Some((kept_index(&kept, left)?, kept_index(&kept, right)?))
            });
            window
                .terminals
                .retain(|saved| space.is_some_and(|s| *s != saved.space));
            window
                .open_terminals
                .retain(|id| space.is_some_and(|s| s != id));
        }
        windows.retain(|window| !window.tabs.is_empty());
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
        windows.push(saved);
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
        for (position, tab) in closed.iter().enumerate().rev().take(MENU_TABS) {
            let item = menu_item(mtm, &short(&tab.saved.title, &tab.saved.url), None, "");
            item.set_target_action(controller, sel!(reopenClosedTabFromMenu:));
            item.setTag(isize::try_from(position).unwrap_or(isize::MAX));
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
    let windows: Vec<(String, usize)> = CLOSED_WINDOWS.with_borrow(|windows| {
        windows
            .iter()
            .map(|w| {
                let active = w
                    .selected
                    .iter()
                    .filter_map(|index| w.tabs.get(*index))
                    .find(|t| t.space == w.current)
                    .or_else(|| w.tabs.first());
                let title = active.map_or_else(String::new, |t| short(&t.title, &t.url));
                (title, w.tabs.len())
            })
            .collect()
    });
    if !windows.is_empty() {
        if any {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        for (position, (title, count)) in windows.iter().enumerate().rev() {
            let item = menu_item(
                mtm,
                &tr!("menu-closed-window", title = title.as_str(), count = *count),
                None,
                "",
            );
            if let Some(controller) = &controller {
                item.set_target_action(controller, sel!(reopenClosedWindowFromMenu:));
            }
            item.setTag(isize::try_from(position).unwrap_or(isize::MAX));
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

    pub(crate) fn reopen_closed_window_at(&self, position: usize) {
        let saved = CLOSED_WINDOWS.with_borrow_mut(|windows| {
            (position < windows.len()).then(|| windows.remove(position))
        });
        if let Some(saved) = saved {
            crate::app::open_browser_window(self.mtm(), Some(saved), None, WindowKind::Normal);
        }
    }
}

/// Position from a menu item's tag.
pub(crate) fn position(sender: Option<&AnyObject>) -> Option<usize> {
    let item = sender?.downcast_ref::<NSMenuItem>()?;
    usize::try_from(item.tag()).ok()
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
