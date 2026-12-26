// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What the row of space dots at the bottom of the sidebar shows and does: a dot for every space
//! of every profile, grouped by profile, with one dot for a profile that lists all its spaces.
//! Clicking a dot makes its space (or its profile's last used space) current. Its context menus
//! switch between the one-space and all-spaces views. `space_strip_swift` sends it to Swift.

use noctis_core::space_nav::StripEntry;
use objc2::rc::Retained;

use super::command::Command;
use super::spaces::MenuLine;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSMenu, NSWindow};

use std::cell::RefCell;
use std::collections::HashSet;

use super::tab_activity::{self, Dot};
use super::{TabId, WindowController, all_controllers};
use crate::space::{self, ProfileId, Space, SpaceId};

pub(super) const SPACE_STRIP_HEIGHT: f64 = 30.0;
/// Height of the line naming the current profile above the row.
pub(super) const PROFILE_NAME_HEIGHT: f64 = 16.0;

thread_local! {
    /// Spaces with site notifications posted while no watched window showed them; not saved.
    static UNREAD: RefCell<HashSet<SpaceId>> = RefCell::new(HashSet::new());
}

pub(crate) fn refresh_all_space_marks() {
    for controller in all_controllers() {
        controller.refresh_space_strip_marks();
    }
}

/// The entries the row shows: none when there would be a single dot.
pub(super) fn shown_entries(entries: Vec<StripEntry>) -> Vec<StripEntry> {
    let dots = entries
        .iter()
        .filter(|e| **e != StripEntry::Separator)
        .count();
    if dots > 1 { entries } else { Vec::new() }
}

/// Whether the item for `entry` stands for `space`.
pub(super) fn entry_has(entry: &StripEntry, space: &SpaceId) -> bool {
    match entry {
        StripEntry::Space(id) => id == space,
        StripEntry::Profile(profile) => space::profile_of(space).as_ref() == Some(profile),
        StripEntry::Separator => false,
    }
}

/// "Personal (Main and Work)": the profile's name and its spaces'.
pub(super) fn profile_label(profile: &ProfileId, spaces: &[Space]) -> String {
    let names: Vec<String> = spaces
        .iter()
        .filter(|s| s.profile == *profile)
        .map(|s| s.name.clone())
        .collect();
    tr!(
        "spaces-strip-profile",
        profile = space::profile_name(profile),
        spaces = space::list_text(&names)
    )
}

/// Which of two marks a profile's dot shows: needing attention, else working, else unread.
fn stronger(a: Dot, b: Dot) -> Dot {
    let rank = |dot: Dot| match dot {
        Dot::Hidden => 0,
        Dot::Unread => 1,
        Dot::Busy => 2,
        Dot::Attention => 3,
    };
    if rank(b) > rank(a) { b } else { a }
}

impl WindowController {
    /// Sends the row to Swift, noting that the current space is seen.
    pub(crate) fn refresh_space_strip(&self) {
        self.note_space_seen();
        self.refresh_swift_space_strip();
    }

    /// The menu of a profile's dot and name; its items act on the profile's first space.
    pub(crate) fn profile_context_menu(&self, profile: &ProfileId) -> Option<Retained<NSMenu>> {
        let first = space::spaces_of(profile).into_iter().next()?;
        let space = || Some(first.id.as_str().to_owned());
        let item = |title: String, command: Command| MenuLine::Command { title, command };
        Some(self.menu_from_lines(&[
            item(tr!("menu-new-space"), Command::NewSpace { space: space() }),
            item(
                tr!("menu-show-all-spaces"),
                Command::ToggleAllSpaces { space: space() },
            ),
            MenuLine::Separator,
            item(
                tr!("menu-edit-profile"),
                Command::EditProfile { space: space() },
            ),
            MenuLine::Separator,
            item(
                tr!("menu-delete-profile"),
                Command::DeleteProfile { space: space() },
            ),
        ]))
    }

    /// The mark of a space's dot, or the strongest of a profile's spaces.
    pub(super) fn entry_mark(&self, entry: &StripEntry) -> Dot {
        match entry {
            StripEntry::Space(space) => self.space_mark(space),
            StripEntry::Profile(profile) => space::spaces_of(profile)
                .iter()
                .map(|s| self.space_mark(&s.id))
                .fold(Dot::Hidden, stronger),
            StripEntry::Separator => Dot::Hidden,
        }
    }

    /// Needing attention (a terminal, or an agent waiting for confirmation), else working (the
    /// space's terminals or any of its tabs), else unread site notifications.
    pub(super) fn space_mark(&self, space: &SpaceId) -> Dot {
        let tabs = self.ivars().tabs.borrow();
        let in_space = || tabs.iter().filter(|t| t.scope.space() == Some(space));
        if crate::agent::awaits_approval(space) || self.terminals_need_attention(space) {
            Dot::Attention
        } else if self.terminals_working(space) || in_space().any(tab_activity::tab_busy) {
            Dot::Busy
        } else if UNREAD.with(|unread| unread.borrow().contains(space)) {
            Dot::Unread
        } else {
            Dot::Hidden
        }
    }

    /// Key in the frontmost app.
    fn is_watched(&self) -> bool {
        NSApplication::sharedApplication(self.mtm()).isActive()
            && self.window().is_some_and(NSWindow::isKeyWindow)
    }

    /// Clears the current space's unread mark once this window is watched.
    pub(crate) fn note_space_seen(&self) {
        if !self.is_watched() {
            return;
        }
        let Some(space) = self.current_space() else {
            return;
        };
        if UNREAD.with(|unread| unread.borrow_mut().remove(&space)) {
            refresh_all_space_marks();
        }
    }

    /// A site notification came from `tab`: its space is marked unread unless a watched window
    /// shows it.
    pub(crate) fn site_notification_posted(&self, tab: TabId) {
        let space = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab)
            .and_then(|t| t.scope.space().cloned());
        let Some(space) = space else {
            return;
        };
        let watched = all_controllers()
            .iter()
            .any(|c| c.is_watched() && c.current_space().as_ref() == Some(&space));
        if !watched && UNREAD.with(|unread| unread.borrow_mut().insert(space)) {
            refresh_all_space_marks();
        }
    }

    /// Updates the dots' marks and the names that include them.
    pub(crate) fn refresh_space_strip_marks(&self) {
        self.refresh_space_header_marks();
        self.refresh_swift_space_strip();
    }

    /// The menu of the row's empty part and of New Space.
    pub(super) fn space_strip_menu(&self) -> Retained<NSMenu> {
        self.menu_from_lines(&[
            MenuLine::Command {
                title: tr!("menu-new-space"),
                command: Command::NewSpace { space: None },
            },
            MenuLine::Command {
                title: tr!("menu-show-all-spaces"),
                command: Command::ToggleAllSpaces { space: None },
            },
        ])
    }

    /// A dot was clicked: its space becomes current, or for a profile's dot the current space if it
    /// is in the profile, else the profile's last used space. In the all-spaces view the list then
    /// scrolls to that space's header.
    pub(super) fn strip_entry_pressed(&self, entry: StripEntry) {
        let current = self.current_space();
        let target = match entry {
            StripEntry::Space(space) => Some(space),
            StripEntry::Profile(profile) => current
                .filter(|c| space::profile_of(c).as_ref() == Some(&profile))
                .or_else(|| {
                    let recent = self.ivars().tabs.borrow().layout().recent_spaces();
                    space::space_in_profile(&profile, &recent)
                }),
            StripEntry::Separator => None,
        };
        let Some(target) = target else {
            return;
        };
        self.switch_space_with_slide(&target);
        if !self.shows_all_spaces() {
            return;
        }
        self.update_swift_sidebar(&crate::swift_ui::contract::SidebarUpdate::RevealSpace {
            space: target.as_str().to_owned(),
        });
    }
}

/// The tooltip and VoiceOver name of a dot labeled `label`, which names its mark.
pub(super) fn dot_description(label: &str, dot: Dot) -> String {
    let mark = match dot {
        Dot::Hidden => "none",
        Dot::Busy => "busy",
        Dot::Attention => "attention",
        Dot::Unread => "unread",
    };
    tr!("spaces-strip-item", name = label, mark = mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_dot_is_not_shown() {
        let one = vec![StripEntry::Profile(ProfileId::new("p"))];
        assert_eq!(shown_entries(one), Vec::<StripEntry>::new());
        let two = vec![
            StripEntry::Space(SpaceId::new("a")),
            StripEntry::Separator,
            StripEntry::Space(SpaceId::new("b")),
        ];
        assert_eq!(shown_entries(two.clone()), two);
    }

    #[test]
    fn the_strongest_mark_wins() {
        let marks = [Dot::Unread, Dot::Busy, Dot::Hidden];
        assert!(marks.into_iter().fold(Dot::Hidden, stronger) == Dot::Busy);
        assert!(stronger(Dot::Attention, Dot::Busy) == Dot::Attention);
    }
}
