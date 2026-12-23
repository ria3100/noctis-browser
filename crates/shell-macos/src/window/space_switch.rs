// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The window's current space: switching to another space, Previous and Next Space, the
//! sidebar's one-space and all-spaces views, and the tabs the sidebar shows.
//!
//! A space without tabs shows a new tab page, opened when the space becomes current. That tab is
//! closed again if the window moves to another space before it was used, so passing through empty
//! spaces leaves no tabs behind.

use noctis_core::sidebar_rows;
use objc2::DefinedClass;
use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSMenuItem};

use super::tabs::Teardown;
use super::{Tab, TabId, WindowController};
use crate::app::save_all_sessions;
use crate::cocoa::WebViewExt;
use crate::space::{self, Direction, Scope, SidebarMode, SpaceId};

/// Still the new tab page it opened with.
fn is_unused(tab: &Tab) -> bool {
    tab.pending.is_none()
        && !tab.chat_open
        && !tab.web_view.is_loading()
        && tab
            .web_view
            .url()
            .and_then(|url| url.absoluteString())
            .is_none_or(|url| {
                let url = url.to_string();
                url.is_empty() || url == "about:blank"
            })
}

impl WindowController {
    /// The spaces the sidebar lists; none in private windows.
    pub(crate) fn shown_spaces(&self) -> Vec<SpaceId> {
        self.listed_space()
            .map_or_default(|current| space::shown_spaces(&current))
    }

    /// See [`noctis_core::space_nav::shows_all_spaces`].
    pub(crate) fn shows_all_spaces(&self) -> bool {
        self.listed_space()
            .is_some_and(|current| space::shows_all_spaces(&current))
    }

    /// Makes `target` current, showing the tab it last had selected, else a new tab page.
    pub(crate) fn switch_space(&self, target: &SpaceId) {
        if self.is_private() || space::get(target).is_none() {
            return;
        }
        let old = self.current_scope();
        let scope = Scope::Space(target.clone());
        if old == scope {
            return;
        }
        if let Some(id) = self.space_selection(target) {
            // Leaving the old space is handled there.
            self.activate_tab(id);
            return;
        }
        // What activating a tab does for the tab it replaces.
        if let Some(previous) = self.active_tab() {
            self.touch_tab(previous);
            self.picture_in_picture_on_leave(previous);
        }
        let unused = self.ivars().auto_tab.take();
        self.ivars().tabs.borrow_mut().set_current(&scope);
        self.open_space_page();
        self.close_if_unused(unused, &old);
        save_all_sessions();
    }

    /// The tab switching to `space` shows: the one last selected there, else the first the sidebar
    /// lists for it (the first in order when all are folded away); `None` without tabs. Hidden
    /// tabs don't count.
    pub(crate) fn space_selection(&self, space: &SpaceId) -> Option<TabId> {
        let scope = Scope::Space(space.clone());
        if let Some(id) = self.ivars().tabs.borrow().layout().selected_in(&scope) {
            return Some(id);
        }
        let rows = self.with_listed_space(space, || self.sidebar_rows(false));
        let tabs = self.ivars().tabs.borrow();
        sidebar_rows::visible_tabs(&rows)
            .into_iter()
            .find(|id| tabs.find(*id).is_some_and(|tab| tab.scope == scope))
            .or_else(|| tabs.layout().tabs_in(&scope).first().copied())
    }

    /// Before the window opens: the space its first tab opens in.
    pub(crate) fn start_in_space(&self, space: &SpaceId) {
        self.ivars()
            .tabs
            .borrow_mut()
            .set_current(&Scope::Space(space.clone()));
    }

    /// Opens a new tab page in the current space, to be closed if left unused.
    pub(crate) fn open_space_page(&self) {
        let web_view = self.add_tab(self.current_scope(), None);
        self.ivars().auto_tab.set(self.tab_of(&web_view));
    }

    /// Called after the current space changed from `old`.
    pub(crate) fn left_space(&self, old: &Scope) {
        self.interrupt_space_swipe();
        let unused = self.ivars().auto_tab.take();
        self.close_if_unused(unused, old);
    }

    fn close_if_unused(&self, id: Option<TabId>, space: &Scope) {
        let Some(id) = id else {
            return;
        };
        let unused = self
            .ivars()
            .tabs
            .borrow()
            .find(id)
            .is_some_and(|tab| tab.scope == *space && is_unused(tab));
        if !unused {
            return;
        }
        if let Some((_, tab)) = self.take_tab(id) {
            self.release_tab(&tab, Teardown::Closed);
        }
        self.sync_tab_panels();
        self.refresh_tab_list();
    }

    /// Where Previous or Next Space moves; `None` at either end and in private windows.
    pub(crate) fn space_step_target(&self, direction: Direction) -> Option<SpaceId> {
        let current = self.current_space()?;
        let recent = self.ivars().tabs.borrow().layout().recent_spaces();
        space::step(&current, direction, &recent)
    }

    pub(crate) fn step_space(&self, direction: Direction) {
        if let Some(target) = self.space_step_target(direction) {
            self.switch_space_with_slide(&target);
        }
    }

    /// The space to show when `removed` (all of a profile's spaces, or one) are deleted; `None`
    /// when the current space stays.
    pub(crate) fn space_after_removal(&self, removed: &[SpaceId]) -> Option<SpaceId> {
        let current = self.current_space().filter(|c| removed.contains(c))?;
        let recent = self.ivars().tabs.borrow().layout().recent_spaces();
        space::after_removal(&current, removed, &recent)
    }

    /// Switches `space`'s profile between listing one space and all its spaces.
    pub(crate) fn toggle_sidebar_mode(&self, space: &SpaceId) {
        self.end_space_slide();
        let (Some(profile), true) = (space::profile_of(space), space::can_show_all(space)) else {
            return;
        };
        let mode = match space::sidebar_mode(space) {
            SidebarMode::OneSpace => SidebarMode::AllSpaces,
            SidebarMode::AllSpaces => SidebarMode::OneSpace,
        };
        space::set_sidebar_mode(&profile, mode);
        for controller in super::all_controllers() {
            controller.refresh_tab_list();
        }
    }

    /// Enables and checks the space switching items; `None` for other items.
    pub(crate) fn validate_space_item(&self, item: &NSMenuItem) -> Option<bool> {
        let action = item.action()?;
        let state = |on: bool| {
            item.setState(if on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        };
        if action == objc2::sel!(selectPreviousSpace:) {
            Some(self.space_step_target(Direction::Previous).is_some())
        } else if action == objc2::sel!(selectNextSpace:) {
            Some(self.space_step_target(Direction::Next).is_some())
        } else if action == objc2::sel!(switchToSpace:) {
            let target = usize::try_from(item.tag())
                .ok()
                .and_then(|index| space::all().into_iter().nth(index));
            state(target.as_ref().map(|s| &s.id) == self.current_space().as_ref());
            Some(!self.is_private() && target.is_some())
        } else if action == objc2::sel!(moveSpaceUp:) || action == objc2::sel!(moveSpaceDown:) {
            let direction = if action == objc2::sel!(moveSpaceUp:) {
                Direction::Previous
            } else {
                Direction::Next
            };
            let space = self.space_for_tag(Some(item.tag()));
            Some(
                !self.is_private()
                    && space.is_some_and(|s| super::space_order::can_move(&s.id, direction)),
            )
        } else if action == objc2::sel!(toggleSidebarMode:) {
            state(self.shows_all_spaces());
            Some(
                self.current_space()
                    .is_some_and(|current| space::can_show_all(&current)),
            )
        } else if action == objc2::sel!(toggleProfileSidebarMode:) {
            let space = self.space_for_tag(Some(item.tag()));
            state(
                space
                    .as_ref()
                    .is_some_and(|s| space::sidebar_mode(&s.id) == SidebarMode::AllSpaces),
            );
            Some(space.is_some_and(|s| space::can_show_all(&s.id)))
        } else {
            None
        }
    }
}
