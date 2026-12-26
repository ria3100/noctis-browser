// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Space headers in the sidebar, and creating, editing and deleting spaces.

mod deletion;
mod editor_sheet;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{NSMenu, NSMenuItem, NSWorkspace};
use objc2_foundation::{NSString, NSURL};

use crate::cocoa::menu_item;
use crate::library;
use crate::space::{
    self, NewSpaceProfile, NewTabChoice, Profile, ProfileId, Scope, Space, SpaceId,
};
use crate::ui::tokens::spacing;
use crate::window::command::{Command, command_item, set_item_command};
use crate::window::tabs::Teardown;
use crate::window::{TabId, WindowController, all_controllers};

/// Spacing after the view before the first listed header.
const FIRST_HEADER_TOP_GAP: f64 = spacing::TIGHT;
/// Spacing above a header after the rows of the space before it, which sets the spaces apart.
const SPACE_GAP: f64 = spacing::SECTION;
/// Spacing above a header right after a collapsed space's header.
const COLLAPSED_SPACE_GAP: f64 = spacing::SMALL;

/// What an editor sheet edits.
#[derive(Clone)]
enum Edited {
    /// A new space, going into `profile`, or into a new profile when `None`.
    NewSpace {
        profile: Option<ProfileId>,
    },
    Space(Space),
    Profile(Profile),
}

/// The key is accepted if unchanged, or valid and unused in `profile`. A changed key of an
/// existing space must not name an existing folder, which the rename would refuse.
fn space_key_problem(edited: &Edited, profile: Option<&ProfileId>, key: &str) -> Option<String> {
    let edited = match edited {
        Edited::Space(space) => Some(space),
        _ => None,
    };
    if edited.is_some_and(|s| s.key == key) {
        None
    } else if let Some(message) = space::key_problem_message(key) {
        Some(message)
    } else if space::key_taken(profile, key, edited.map(|s| &s.id)) {
        Some(tr!("spaces-editor-key-taken"))
    } else if edited
        .is_some_and(|s| space::working_folder_with_key(&s.id, key).is_some_and(|dir| dir.exists()))
    {
        Some(tr!("spaces-editor-key-folder-exists"))
    } else {
        None
    }
}

/// As for spaces; a new or changed profile key must not name an existing folder either.
fn profile_key_problem(edited: &Edited, key: &str) -> Option<String> {
    let edited = match edited {
        Edited::Profile(profile) => Some(profile),
        _ => None,
    };
    if edited.is_some_and(|p| p.key == key) {
        None
    } else if let Some(message) = space::key_problem_message(key) {
        Some(message)
    } else if space::profile_key_taken(key, edited.map(|p| &p.id)) {
        Some(tr!("spaces-profile-key-taken"))
    } else if space::profile_folder_with_key(key).is_some_and(|dir| dir.exists()) {
        Some(tr!("spaces-profile-key-folder-exists"))
    } else {
        None
    }
}

/// What a confirmed editor sheet holds.
struct Filled {
    edited: Edited,
    /// The space's name and key; absent in the profile sheet.
    space: Option<(String, String)>,
    /// The profile's name and key: the profile sheet's, or a new profile's.
    profile: Option<(String, String)>,
    new_tab_agent: NewTabChoice,
}

impl WindowController {
    /// The dot by the chevron; the narrow sidebar shows the mark by the initial instead.
    pub(super) fn space_dot(&self, space_id: &SpaceId) -> super::tab_activity::Dot {
        if self.ivars().sidebar_compact.get() {
            super::tab_activity::Dot::Hidden
        } else if self.terminals_working(space_id) {
            super::tab_activity::Dot::Busy
        } else if self.terminals_need_attention(space_id) {
            super::tab_activity::Dot::Attention
        } else {
            super::tab_activity::Dot::Hidden
        }
    }

    /// Menu for empty space in the tab list. Rows and headers have their own menus.
    pub(crate) fn tab_list_context_menu(&self) -> Retained<NSMenu> {
        let menu = self.new_tab_row_menu(self.current_space().as_ref());
        if let Some(first) = menu.itemAtIndex(0) {
            set_item_command(&first, self, &Command::NewTab);
        }
        menu
    }

    /// The menu of `space`'s New Tab row, and of the list's empty part for the current space.
    pub(crate) fn new_tab_row_menu(&self, space: Option<&SpaceId>) -> Retained<NSMenu> {
        let new_tab = |space: Option<String>| MenuLine::Command {
            title: tr!("menu-new-tab"),
            command: match space {
                Some(space) => Command::NewTabInSpace { space: Some(space) },
                None => Command::NewTab,
            },
        };
        let space = space
            .filter(|_| !self.is_private())
            .and_then(space::get)
            .map(|s| s.id.as_str().to_owned());
        let Some(space) = space else {
            return self.menu_from_lines(&[new_tab(None)]);
        };
        self.menu_from_lines(&[
            new_tab(Some(space.clone())),
            MenuLine::Separator,
            MenuLine::Command {
                title: tr!("sidebar-folder-new"),
                command: Command::NewFolderInSpace {
                    space: Some(space.clone()),
                },
            },
            MenuLine::Command {
                title: tr!("menu-new-space"),
                command: Command::NewSpace { space: Some(space) },
            },
        ])
    }

    pub(crate) fn space_context_menu(
        &self,
        space: &SpaceId,
        on_dot: bool,
    ) -> Option<Retained<NSMenu>> {
        space::get(space)?;
        let recipes: Vec<(String, String)> = crate::agent_recipes::recipes()
            .into_iter()
            .filter(|r| r.space == *space)
            .map(|r| (r.id, r.name))
            .collect();
        let lines = space_menu_lines(&SpaceMenuState {
            space: space.as_str(),
            recipes: &recipes,
            several_profiles: space::has_several_profiles(),
            on_dot,
        });
        Some(self.menu_from_lines(&lines))
    }

    /// The AppKit menu for `lines`, its items targeting this window.
    pub(crate) fn menu_from_lines(&self, lines: &[MenuLine]) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        for line in lines {
            match line {
                MenuLine::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
                MenuLine::Disabled { title } => {
                    let item = menu_item(mtm, title, None, "");
                    item.setEnabled(false);
                    menu.addItem(&item);
                }
                MenuLine::Command { title, command } => {
                    menu.addItem(&command_item(mtm, title, self, command));
                }
                MenuLine::Submenu { title, lines } => {
                    let item = menu_item(mtm, title, None, "");
                    item.setSubmenu(Some(&self.menu_from_lines(lines)));
                    menu.addItem(&item);
                }
            }
        }
        menu
    }

    pub(crate) fn toggle_space_collapse(&self, space: &SpaceId) {
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let collapsed = tabs.is_collapsed(space);
            tabs.set_collapsed(space, !collapsed);
        }
        self.refresh_tab_list();
        crate::app::save_all_sessions();
    }

    /// Updates the marks and dots the headers show.
    pub(crate) fn refresh_space_header_marks(&self) {
        self.refresh_swift_sidebar();
    }

    /// Only in the narrow sidebar, where the row of dots is gone.
    pub(super) fn initial_mark(&self, space: &SpaceId) -> super::tab_activity::Dot {
        if self.ivars().sidebar_compact.get() {
            self.space_mark(space)
        } else {
            super::tab_activity::Dot::Hidden
        }
    }

    pub(crate) fn new_tab_in_space(&self, space: &Space) {
        self.ivars()
            .tabs
            .borrow_mut()
            .set_collapsed(&space.id, false);
        self.add_tab(Scope::Space(space.id.clone()), None);
        self.select_address_bar();
    }

    /// The New Space sheet with `profile` chosen, else the current space's.
    pub(crate) fn present_new_space(&self, profile: Option<ProfileId>) {
        let profile = profile
            .or_else(|| {
                self.current_space()
                    .and_then(|space| space::profile_of(&space))
            })
            .or_else(|| space::profiles().into_iter().next());
        self.present_editor_sheet(&Edited::NewSpace { profile });
    }

    pub(crate) fn present_edit_space(&self, space: &Space) {
        self.present_editor_sheet(&Edited::Space(space.clone()));
    }

    pub(crate) fn present_edit_profile(&self, profile: &ProfileId) {
        if let Some(profile) = space::profile(profile) {
            self.present_editor_sheet(&Edited::Profile(profile));
        }
    }

    pub(crate) fn show_working_folder_of(&self, space: &SpaceId) {
        let Some(folder) = crate::window::terminals::prepare_space_folder(space) else {
            self.notify(&tr!("spaces-working-folder-failed"), "");
            return;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
        NSWorkspace::sharedWorkspace().openURL(&url);
    }

    /// Tells the user why a key was not changed. Shown after the editor sheet closes.
    fn show_key_change_error(&self, error: &crate::user_profile::KeyChangeError) {
        eprintln!("noctis: could not change the key: {error:?}");
        let message = error.message();
        let this = self.retain();
        crate::cocoa::after(0.0, move || {
            this.notify(&tr!("spaces-key-change-failed"), &message);
        });
    }

    /// Saves what a confirmed editor sheet holds.
    fn apply_editor(&self, filled: &Filled) {
        let new_tab_agent = filled.new_tab_agent;
        match &filled.edited {
            Edited::NewSpace { profile } => {
                let Some((name, key)) = &filled.space else {
                    return;
                };
                let target = match (profile, &filled.profile) {
                    (Some(profile), _) => NewSpaceProfile::Existing(profile.clone()),
                    (None, Some((name, key))) => NewSpaceProfile::New {
                        name: name.clone(),
                        key: key.clone(),
                    },
                    (None, None) => return,
                };
                match space::add(target, name, key, new_tab_agent) {
                    Ok(created) => {
                        spaces_changed();
                        self.new_tab_in_space(&created);
                    }
                    Err(error) => eprintln!("noctis: could not add the space: {error:?}"),
                }
            }
            Edited::Space(original) => {
                let Some((name, key)) = &filled.space else {
                    return;
                };
                let _ = space::update(&Space {
                    name: name.clone(),
                    new_tab_agent,
                    ..original.clone()
                });
                if *key != original.key {
                    let owner = crate::user_profile::KeyOwner::Space(&original.id);
                    if let Err(error) = crate::user_profile::change_key(&owner, key) {
                        self.show_key_change_error(&error);
                    }
                }
                spaces_changed();
            }
            Edited::Profile(original) => {
                let Some((name, key)) = &filled.profile else {
                    return;
                };
                if *name != original.name {
                    let _ = space::rename_profile(&original.id, name);
                }
                if *key != original.key {
                    let owner = crate::user_profile::KeyOwner::Profile(&original.id);
                    if let Err(error) = crate::user_profile::change_key(&owner, key) {
                        self.show_key_change_error(&error);
                    }
                }
                spaces_changed();
            }
        }
    }

    /// Closes the tabs of space `id`, first moving to `fallback` if given; a window left without
    /// a selected tab shows a new tab page.
    fn remove_space_tabs(&self, id: &SpaceId, fallback: Option<&SpaceId>) {
        let doomed: Vec<TabId> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| t.scope.space() == Some(id))
            .map(|t| t.id)
            .collect();
        self.ivars().tabs.borrow_mut().set_collapsed(id, false);
        self.ivars()
            .closed_tabs
            .borrow_mut()
            .retain(|closed| closed.saved.space.as_ref() != Some(id));
        if let Some(fallback) = fallback {
            self.switch_space(fallback);
        }
        for id in doomed {
            if let Some((_, tab)) = self.take_tab(id) {
                self.release_tab(&tab, Teardown::Closed);
            }
        }
        if self.active_tab().is_none() {
            self.open_space_page();
        }
        self.sync_tab_panels();
        self.refresh_tab_list();
    }
}

/// What a view of the tab list is, as far as the spacing around space headers goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListView {
    Header,
    Other,
}

/// The spacing after each of `views` (with whether it is shown), `None` for the stack's default.
/// Spaces are set apart by `SPACE_GAP` above each shown header after the first, or by
/// `COLLAPSED_SPACE_GAP` right after a collapsed space's header; the first shown header gets
/// `FIRST_HEADER_TOP_GAP` after the view before it.
pub(super) fn gaps_after(views: &[(ListView, bool)]) -> Vec<Option<f64>> {
    let mut gaps = vec![None; views.len()];
    let mut header_shown = false;
    for (position, &(kind, shown)) in views.iter().enumerate() {
        if kind != ListView::Header || !shown {
            continue;
        }
        let shown_before = (0..position).rev().find(|&i| views[i].1);
        match shown_before {
            Some(above) if header_shown => {
                gaps[above] = Some(if views[above].0 == ListView::Header {
                    COLLAPSED_SPACE_GAP
                } else {
                    SPACE_GAP
                });
            }
            _ => {
                if let Some(previous) = position.checked_sub(1) {
                    gaps[previous] = Some(FIRST_HEADER_TOP_GAP);
                }
            }
        }
        header_shown = true;
    }
    gaps
}

/// The titles of the new tab choices, in `NewTabChoice::ALL` order.
fn new_tab_choice_titles(app_wide: bool) -> Vec<String> {
    let app_wide = if app_wide { "open" } else { "dont-open" };
    NewTabChoice::ALL
        .iter()
        .map(|option| match option {
            NewTabChoice::Default => tr!("spaces-new-tab-default", setting = app_wide),
            NewTabChoice::Open => tr!("spaces-new-tab-open"),
            NewTabChoice::DontOpen => tr!("spaces-new-tab-dont-open"),
        })
        .collect()
}

/// The first user-perceived character of `name` (a whole emoji or a letter with its marks).
pub(super) fn first_character(name: &str) -> String {
    let name = NSString::from_str(name.trim());
    if name.length() == 0 {
        return String::new();
    }
    let range = name.rangeOfComposedCharacterSequenceAtIndex(0);
    name.substringWithRange(range).to_string()
}

pub(crate) fn spaces_changed() {
    if let Some(mtm) = MainThreadMarker::new() {
        crate::menu::refresh_space_menu(mtm);
    }
    for controller in all_controllers() {
        controller.end_space_slide();
        controller.sync_spaces();
        controller.refresh_tab_list();
    }
    library::spaces_changed();
    crate::site_permissions_window::spaces_changed();
    super::agent_client_settings::refresh();
    crate::app::save_all_sessions();
}

/// Deletes a profile and its spaces, with everything that belongs to them, as [`delete_space`]
/// does for one space.
fn delete_profile(mtm: MainThreadMarker, profile: &ProfileId) {
    let spaces: Vec<SpaceId> = space::spaces_of(profile)
        .into_iter()
        .map(|s| s.id)
        .collect();
    if !space::has_several_profiles() {
        return;
    }
    for controller in all_controllers() {
        let fallback = controller.space_after_removal(&spaces);
        for space in &spaces {
            controller.discard_terminals(space);
            controller.remove_space_tabs(space, fallback.as_ref());
        }
    }
    let Some(removed) = space::remove_profile(profile) else {
        return;
    };
    for space in &removed.spaces {
        library::space_removed(&space.id, profile);
        super::recently_closed::forget(Some(&space.id));
        crate::user_profile::remove_space(&space.id);
    }
    super::recipes::recipes_changed();
    crate::user_profile::remove_profile(mtm, profile);
    spaces_changed();
}

/// Deletes a space: closes its tabs and removes what belongs to it. A profile left without spaces
/// goes too, with its site data, history and bookmarks.
///
/// Tabs and terminals close while the space is still registered, so what they save on closing goes
/// to its own profile and is deleted with it; later writes find no profile and are dropped.
fn delete_space(mtm: MainThreadMarker, target: &Space) {
    if space::all().len() < 2 {
        return;
    }
    let removed = [target.id.clone()];
    for controller in all_controllers() {
        let fallback = controller.space_after_removal(&removed);
        controller.discard_terminals(&target.id);
        controller.remove_space_tabs(&target.id, fallback.as_ref());
    }
    let Some(removed) = space::remove(&target.id) else {
        return;
    };
    library::space_removed(&target.id, &target.profile);
    super::recently_closed::forget(Some(&target.id));
    crate::user_profile::remove_space(&target.id);
    super::recipes::recipes_changed();
    if let Some(profile) = removed.profile {
        crate::user_profile::remove_profile(mtm, &profile.id);
    }
    spaces_changed();
}

/// Adds `groups` of (title, action) items to `menu`, separated by lines, each item tagged with `tag`.
/// One line of a menu described as a value, so what a menu lists can be tested without AppKit.
#[derive(Debug, PartialEq)]
pub(crate) enum MenuLine {
    Command { title: String, command: Command },
    Disabled { title: String },
    Separator,
    Submenu { title: String, lines: Vec<MenuLine> },
}

/// What a space's context menu depends on.
pub(crate) struct SpaceMenuState<'a> {
    pub(crate) space: &'a str,
    /// The space's recipes as (ID, name).
    pub(crate) recipes: &'a [(String, String)],
    pub(crate) several_profiles: bool,
    /// The dots also stand for the profile and its spaces as a whole.
    pub(crate) on_dot: bool,
}

/// The lines of a space's context menu. Items carry the space's or recipe's ID, so what they
/// do does not depend on positions when the menu was made.
pub(crate) fn space_menu_lines(state: &SpaceMenuState<'_>) -> Vec<MenuLine> {
    let space = || Some(state.space.to_owned());
    let item = |title: String, command: Command| MenuLine::Command { title, command };
    let mut recipes: Vec<MenuLine> = state
        .recipes
        .iter()
        .map(|(id, name)| item(name.clone(), Command::RunRecipe { recipe: id.clone() }))
        .collect();
    if recipes.is_empty() {
        recipes.push(MenuLine::Disabled {
            title: tr!("recipes-menu-none"),
        });
    }
    recipes.push(MenuLine::Separator);
    recipes.push(item(
        tr!("recipes-menu-manage"),
        Command::ShowRecipeSettings,
    ));
    let mut lines = vec![
        item(
            tr!("menu-new-tab"),
            Command::NewTabInSpace { space: space() },
        ),
        MenuLine::Submenu {
            title: tr!("menu-run-recipe"),
            lines: recipes,
        },
        MenuLine::Separator,
        item(
            tr!("menu-edit-space"),
            Command::EditSpace { space: space() },
        ),
        item(
            tr!("spaces-show-working-folder"),
            Command::ShowWorkingFolder { space: space() },
        ),
        MenuLine::Separator,
        item(
            tr!("menu-move-space-up"),
            Command::MoveSpace {
                space: space(),
                up: true,
            },
        ),
        item(
            tr!("menu-move-space-down"),
            Command::MoveSpace {
                space: space(),
                up: false,
            },
        ),
    ];
    if state.on_dot {
        lines.push(MenuLine::Separator);
        lines.push(item(
            tr!("menu-new-space"),
            Command::NewSpace { space: space() },
        ));
        lines.push(item(
            tr!("menu-show-all-spaces"),
            Command::ToggleAllSpaces { space: space() },
        ));
        if state.several_profiles {
            lines.push(MenuLine::Separator);
            lines.push(MenuLine::Submenu {
                title: tr!("spaces-profile-menu"),
                lines: vec![
                    item(
                        tr!("menu-edit-profile"),
                        Command::EditProfile { space: space() },
                    ),
                    item(
                        tr!("menu-delete-profile"),
                        Command::DeleteProfile { space: space() },
                    ),
                ],
            });
        }
    }
    lines.push(MenuLine::Separator);
    lines.push(item(
        tr!("menu-delete-space"),
        Command::DeleteSpace { space: space() },
    ));
    lines
}

#[cfg(test)]
mod tests {
    use super::ListView::{Header, Other};
    use super::{
        COLLAPSED_SPACE_GAP, FIRST_HEADER_TOP_GAP, ListView, SPACE_GAP, first_character, gaps_after,
    };

    fn recipe_titles(lines: &[super::MenuLine]) -> Vec<(String, Option<String>)> {
        lines
            .iter()
            .find_map(|line| match line {
                super::MenuLine::Submenu { title, lines } if *title == tr!("menu-run-recipe") => {
                    Some(lines)
                }
                _ => None,
            })
            .into_iter()
            .flatten()
            .filter_map(|line| match line {
                super::MenuLine::Command {
                    title,
                    command: super::super::command::Command::RunRecipe { recipe },
                } => Some((title.clone(), Some(recipe.clone()))),
                _ => None,
            })
            .collect()
    }

    fn has_profile_submenu(lines: &[super::MenuLine]) -> bool {
        lines.iter().any(|line| {
            matches!(line, super::MenuLine::Submenu { title, .. } if *title == tr!("spaces-profile-menu"))
        })
    }

    #[test]
    fn a_space_menu_lists_the_recipes_and_profiles_of_the_moment() {
        let state = |recipes, several_profiles| super::SpaceMenuState {
            space: "work",
            recipes,
            several_profiles,
            on_dot: true,
        };
        let one = [("r1".to_owned(), "Digest".to_owned())];
        let two = [
            ("r2".to_owned(), "Triage".to_owned()),
            ("r1".to_owned(), "Digest".to_owned()),
        ];
        let before = super::space_menu_lines(&state(&one, false));
        assert_eq!(
            recipe_titles(&before),
            [("Digest".into(), Some("r1".into()))]
        );
        assert!(!has_profile_submenu(&before));
        let after = super::space_menu_lines(&state(&two, true));
        assert_eq!(
            recipe_titles(&after),
            [
                ("Triage".into(), Some("r2".into())),
                ("Digest".into(), Some("r1".into()))
            ]
        );
        assert!(has_profile_submenu(&after));
        let header = super::space_menu_lines(&super::SpaceMenuState {
            on_dot: false,
            ..state(&[], true)
        });
        assert!(!has_profile_submenu(&header));
    }

    #[test]
    fn space_menu_items_act_on_the_space_by_its_id() {
        fn commands(lines: &[super::MenuLine], out: &mut Vec<serde_json::Value>) {
            for line in lines {
                match line {
                    super::MenuLine::Command { command, .. } => {
                        out.push(serde_json::to_value(command).unwrap());
                    }
                    super::MenuLine::Submenu { lines, .. } => commands(lines, out),
                    _ => {}
                }
            }
        }
        let lines = super::space_menu_lines(&super::SpaceMenuState {
            space: "work",
            recipes: &[("r1".to_owned(), "Digest".to_owned())],
            several_profiles: true,
            on_dot: true,
        });
        let mut all = Vec::new();
        commands(&lines, &mut all);
        let (recipes, spaces): (Vec<_>, Vec<_>) = all
            .iter()
            .partition(|c| c["type"] == "runRecipe" || c["type"] == "showRecipeSettings");
        assert_eq!(recipes.len(), 2);
        assert!(spaces.len() > 5);
        assert!(spaces.iter().all(|c| c["space"] == "work"), "{spaces:?}");
    }

    /// Two spaces in the all-spaces view: header, tab, New Tab, header, tab, New Tab.
    fn two_spaces(first_open: bool) -> Vec<(ListView, bool)> {
        vec![
            (Header, true),
            (Other, first_open),
            (Other, first_open),
            (Header, true),
            (Other, true),
            (Other, true),
        ]
    }

    const OPEN: [Option<f64>; 6] = [None, None, Some(SPACE_GAP), None, None, None];

    #[test]
    fn nothing_is_added_above_the_first_space() {
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
        assert_eq!(gaps_after(&two_spaces(true))[0], None);
    }

    #[test]
    fn collapsed_spaces_follow_each_other_closely() {
        let collapsed = gaps_after(&two_spaces(false));
        assert_eq!(collapsed[0], Some(COLLAPSED_SPACE_GAP));
        assert_eq!(collapsed[2], None);
        // Expanding again gives the rows their gaps back.
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
    }

    #[test]
    fn the_gap_follows_the_last_row_shown() {
        let mut moved = two_spaces(true);
        // The New Tab row hidden (as in the narrow sidebar) leaves the tab right above the header.
        moved[2].1 = false;
        let gaps = gaps_after(&moved);
        assert_eq!((gaps[1], gaps[2]), (Some(SPACE_GAP), None));
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
    }

    #[test]
    fn the_first_header_and_the_one_space_view() {
        // Only the second space listed: the first one's views are hidden.
        let one_space = vec![
            (Header, false),
            (Other, false),
            (Other, false),
            (Header, true),
            (Other, true),
            (Other, true),
        ];
        let gaps = gaps_after(&one_space);
        assert_eq!(gaps[2], Some(FIRST_HEADER_TOP_GAP));
        assert_eq!(gaps.iter().filter(|gap| gap.is_some()).count(), 1);
        // Back in the all-spaces view nothing from the one-space view is left.
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
        // A private window's list has no headers.
        assert_eq!(gaps_after(&[(Other, true), (Other, true)]), [None, None]);
    }

    #[test]
    fn the_initial_is_a_whole_character() {
        assert_eq!(first_character("Work"), "W");
        assert_eq!(first_character(" 仕事"), "仕");
        assert_eq!(first_character("e\u{301}cole"), "e\u{301}");
        assert_eq!(first_character("👩‍💻 Code"), "👩‍💻");
        assert_eq!(first_character("🇯🇵"), "🇯🇵");
        assert_eq!(first_character(""), "");
    }
}
