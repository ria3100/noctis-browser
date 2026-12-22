// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which spaces the sidebar lists, and which space switching moves to, by the current profile's
//! [`SidebarMode`].
//!
//! `recent` lists spaces most recently current first; it decides which space of another profile
//! to show.

use crate::spaces::{ProfileId, Registry, SidebarMode, SpaceId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

fn mode_of(registry: &Registry, space: &SpaceId) -> Option<SidebarMode> {
    let profile = registry.profile_of(space)?;
    Some(registry.profile(profile)?.sidebar)
}

/// The spaces the sidebar lists while `current` is current.
pub fn shown_spaces(registry: &Registry, current: &SpaceId) -> Vec<SpaceId> {
    match (mode_of(registry, current), registry.profile_of(current)) {
        (Some(SidebarMode::AllSpaces), Some(profile)) => {
            registry.spaces_of(profile).map(|s| s.id.clone()).collect()
        }
        (Some(SidebarMode::OneSpace), _) => vec![current.clone()],
        _ => Vec::new(),
    }
}

/// Whether the sidebar lists `current`'s profile as all its spaces, with headers that collapse:
/// the profile is set to the all-spaces view and has more than one space. Otherwise it is shown
/// like the one-space view, with every tab listed whatever collapse state was saved.
pub fn shows_all_spaces(registry: &Registry, current: &SpaceId) -> bool {
    mode_of(registry, current) == Some(SidebarMode::AllSpaces) && can_show_all(registry, current)
}

/// Whether the sidebar can list more than one space for `space`'s profile.
pub fn can_show_all(registry: &Registry, space: &SpaceId) -> bool {
    registry
        .profile_of(space)
        .is_some_and(|profile| registry.spaces_of(profile).nth(1).is_some())
}

/// The space of `profile` that was current most recently, else its first space.
pub fn space_in_profile(
    registry: &Registry,
    profile: &ProfileId,
    recent: &[SpaceId],
) -> Option<SpaceId> {
    recent
        .iter()
        .find(|space| registry.profile_of(space) == Some(profile))
        .cloned()
        .or_else(|| registry.spaces_of(profile).next().map(|s| s.id.clone()))
}

/// An entry in the row of space dots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StripEntry {
    Space(SpaceId),
    /// A profile that lists all its spaces and has several, shown as one dot.
    Profile(ProfileId),
    /// Between profiles.
    Separator,
}

/// The row of space dots: each profile's spaces in order, or one entry for a profile in the
/// all-spaces view with more than one space, with separators between profiles.
pub fn strip_entries(registry: &Registry) -> Vec<StripEntry> {
    let mut entries = Vec::new();
    for profile in registry.profiles() {
        let spaces: Vec<&SpaceId> = registry.spaces_of(&profile.id).map(|s| &s.id).collect();
        if spaces.is_empty() {
            continue;
        }
        if !entries.is_empty() {
            entries.push(StripEntry::Separator);
        }
        if profile.sidebar == SidebarMode::AllSpaces && spaces.len() > 1 {
            entries.push(StripEntry::Profile(profile.id.clone()));
        } else {
            entries.extend(spaces.into_iter().cloned().map(StripEntry::Space));
        }
    }
    entries
}

fn adjacent<T: PartialEq + Clone>(items: &[T], item: &T, direction: Direction) -> Option<T> {
    let index = items.iter().position(|i| i == item)?;
    let target = match direction {
        Direction::Previous => index.checked_sub(1)?,
        Direction::Next => index + 1,
    };
    items.get(target).cloned()
}

/// Where Previous or Next Space moves from `current`: the adjacent space while one space is
/// shown, the adjacent profile while all its spaces are. A profile entered that lists all its
/// spaces shows its most recent space, as its dot does. `None` at either end.
pub fn step(
    registry: &Registry,
    current: &SpaceId,
    direction: Direction,
    recent: &[SpaceId],
) -> Option<SpaceId> {
    match mode_of(registry, current)? {
        SidebarMode::OneSpace => {
            let spaces: Vec<SpaceId> = registry.spaces().iter().map(|s| s.id.clone()).collect();
            let target = adjacent(&spaces, current, direction)?;
            let profile = registry.profile_of(&target)?;
            let entered_all_spaces = Some(profile) != registry.profile_of(current)
                && mode_of(registry, &target) == Some(SidebarMode::AllSpaces);
            if entered_all_spaces {
                space_in_profile(registry, profile, recent)
            } else {
                Some(target)
            }
        }
        SidebarMode::AllSpaces => {
            let profiles: Vec<ProfileId> =
                registry.profiles().iter().map(|p| p.id.clone()).collect();
            let profile = adjacent(&profiles, registry.profile_of(current)?, direction)?;
            space_in_profile(registry, &profile, recent)
        }
    }
}

/// The space to show instead of `current` when the spaces `removed` (`current` among them) are
/// deleted, given the registry before the deletion: the next remaining space of the same profile,
/// else the previous one, else a space of the next profile, else of the previous one.
pub fn after_removal(
    registry: &Registry,
    current: &SpaceId,
    removed: &[SpaceId],
    recent: &[SpaceId],
) -> Option<SpaceId> {
    let profile = registry.profile_of(current)?;
    let siblings: Vec<&SpaceId> = registry.spaces_of(profile).map(|s| &s.id).collect();
    let index = siblings.iter().position(|s| *s == current)?;
    let kept = |space: &&&SpaceId| !removed.contains(space);
    let sibling = siblings[index + 1..]
        .iter()
        .find(kept)
        .or_else(|| siblings[..index].iter().rev().find(kept));
    if let Some(sibling) = sibling {
        return Some((*sibling).clone());
    }
    let profiles: Vec<&ProfileId> = registry.profiles().iter().map(|p| &p.id).collect();
    let index = profiles.iter().position(|p| *p == profile)?;
    let recent: Vec<SpaceId> = recent
        .iter()
        .filter(|s| !removed.contains(s))
        .cloned()
        .collect();
    profiles[index + 1..]
        .iter()
        .chain(profiles[..index].iter().rev())
        .find_map(|p| {
            space_in_profile(registry, p, &recent).filter(|space| !removed.contains(space))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces::{NewTabChoice, Profile, Space};

    fn id(n: u32) -> String {
        format!("00000000-0000-4000-8000-{n:012}")
    }

    fn space_id(n: u32) -> SpaceId {
        SpaceId::new(id(n))
    }

    fn profile_id(n: u32) -> ProfileId {
        ProfileId::new(id(100 + n))
    }

    fn space(n: u32, profile: u32) -> Space {
        Space {
            id: space_id(n),
            profile: profile_id(profile),
            name: format!("s{n}"),
            key: format!("s{n}"),
            new_tab_agent: NewTabChoice::Default,
        }
    }

    fn profile(n: u32) -> Profile {
        Profile {
            id: profile_id(n),
            name: format!("p{n}"),
            key: format!("p{n}"),
            sidebar: SidebarMode::OneSpace,
        }
    }

    /// Profile 1 has spaces 1, 2 and 3, profile 2 has space 4, profile 3 has spaces 5 and 6.
    fn registry() -> Registry {
        let mut r = Registry::new(profile(1), space(1, 1));
        r.add_space(space(2, 1)).unwrap();
        r.add_space(space(3, 1)).unwrap();
        r.add_space_with_profile(profile(2), space(4, 2)).unwrap();
        r.add_space_with_profile(profile(3), space(5, 3)).unwrap();
        r.add_space(space(6, 3)).unwrap();
        r
    }

    fn all_spaces(r: &mut Registry, profile: u32) {
        r.set_sidebar_mode(&profile_id(profile), SidebarMode::AllSpaces)
            .unwrap();
    }

    #[test]
    fn the_strip_groups_profiles_that_list_all_their_spaces() {
        use StripEntry::{Profile, Separator, Space};
        let mut r = registry();
        let spaces = |ns: &[u32]| ns.iter().map(|n| Space(space_id(*n))).collect::<Vec<_>>();
        let mut expected = spaces(&[1, 2, 3]);
        expected.push(Separator);
        expected.extend(spaces(&[4]));
        expected.push(Separator);
        expected.extend(spaces(&[5, 6]));
        assert_eq!(strip_entries(&r), expected);

        // Mixed: profile 1 grouped, profile 3 not.
        all_spaces(&mut r, 1);
        let mut expected = vec![Profile(profile_id(1)), Separator];
        expected.extend(spaces(&[4]));
        expected.push(Separator);
        expected.extend(spaces(&[5, 6]));
        assert_eq!(strip_entries(&r), expected);

        // A profile with one space keeps its dot even in the all-spaces view.
        all_spaces(&mut r, 2);
        all_spaces(&mut r, 3);
        assert_eq!(
            strip_entries(&r),
            [
                Profile(profile_id(1)),
                Separator,
                Space(space_id(4)),
                Separator,
                Profile(profile_id(3)),
            ]
        );
    }

    #[test]
    fn the_strip_with_one_profile_has_no_separator() {
        let mut r = Registry::new(profile(1), space(1, 1));
        assert_eq!(strip_entries(&r), [StripEntry::Space(space_id(1))]);
        all_spaces(&mut r, 1);
        assert_eq!(strip_entries(&r), [StripEntry::Space(space_id(1))]);
        for n in 2..=6 {
            r.add_space(space(n, 1)).unwrap();
        }
        assert_eq!(strip_entries(&r), [StripEntry::Profile(profile_id(1))]);
    }

    #[test]
    fn one_space_shows_only_the_current_space() {
        let mut r = registry();
        assert_eq!(shown_spaces(&r, &space_id(2)), [space_id(2)]);
        all_spaces(&mut r, 1);
        assert_eq!(
            shown_spaces(&r, &space_id(2)),
            [space_id(1), space_id(2), space_id(3)]
        );
        assert_eq!(shown_spaces(&r, &space_id(4)), [space_id(4)]);
        assert_eq!(shown_spaces(&r, &space_id(9)), Vec::<SpaceId>::new());
        assert!(can_show_all(&r, &space_id(1)));
        assert!(!can_show_all(&r, &space_id(4)));
    }

    #[test]
    fn a_profile_with_one_space_is_shown_like_the_one_space_view() {
        let mut r = registry();
        assert!(!shows_all_spaces(&r, &space_id(1)));
        all_spaces(&mut r, 1);
        assert!(shows_all_spaces(&r, &space_id(1)));
        all_spaces(&mut r, 2);
        assert!(!shows_all_spaces(&r, &space_id(4)));
        r.add_space(space(7, 2)).unwrap();
        assert!(shows_all_spaces(&r, &space_id(4)));
        assert!(!shows_all_spaces(&r, &space_id(9)));
    }

    #[test]
    fn one_space_steps_through_every_profile_and_stops_at_the_ends() {
        let r = registry();
        let next = |n| step(&r, &space_id(n), Direction::Next, &[]);
        let previous = |n| step(&r, &space_id(n), Direction::Previous, &[]);
        assert_eq!(next(3), Some(space_id(4)));
        assert_eq!(next(4), Some(space_id(5)));
        assert_eq!(next(6), None);
        assert_eq!(previous(4), Some(space_id(3)));
        assert_eq!(previous(1), None);
    }

    #[test]
    fn all_spaces_steps_by_profile_to_its_most_recent_space() {
        let mut r = registry();
        all_spaces(&mut r, 1);
        all_spaces(&mut r, 3);
        assert_eq!(
            step(&r, &space_id(2), Direction::Next, &[]),
            Some(space_id(4))
        );
        assert_eq!(step(&r, &space_id(2), Direction::Previous, &[]), None);
        // Profile 2 shows one space, so its steps go space by space.
        assert_eq!(
            step(&r, &space_id(4), Direction::Next, &[]),
            Some(space_id(5))
        );
        let recent = [space_id(4), space_id(3), space_id(6)];
        assert_eq!(
            step(&r, &space_id(5), Direction::Previous, &recent),
            Some(space_id(4))
        );
        assert_eq!(
            step(&r, &space_id(4), Direction::Previous, &recent),
            Some(space_id(3))
        );
        assert_eq!(
            space_in_profile(&r, &profile_id(3), &recent),
            Some(space_id(6))
        );
        assert_eq!(step(&r, &space_id(6), Direction::Next, &recent), None);
    }

    #[test]
    fn one_space_enters_an_all_spaces_profile_at_its_most_recent_space() {
        let mut r = registry();
        all_spaces(&mut r, 1);
        all_spaces(&mut r, 3);
        let step_from =
            |n, direction, recent: &[SpaceId]| step(&r, &space_id(n), direction, recent);
        // Without recent spaces, the profile's first space, in both directions.
        assert_eq!(step_from(4, Direction::Previous, &[]), Some(space_id(1)));
        assert_eq!(step_from(4, Direction::Next, &[]), Some(space_id(5)));
        // With them, the most recent one.
        let recent = [space_id(4), space_id(2), space_id(6)];
        assert_eq!(
            step_from(4, Direction::Previous, &recent),
            Some(space_id(2))
        );
        assert_eq!(step_from(4, Direction::Next, &recent), Some(space_id(6)));
        // Leaving the all-spaces profile goes to the profile with one space and back.
        assert_eq!(step_from(2, Direction::Next, &recent), Some(space_id(4)));
        assert_eq!(
            step_from(6, Direction::Previous, &recent),
            Some(space_id(4))
        );
    }

    #[test]
    fn one_space_enters_a_one_space_profile_at_the_adjacent_space() {
        let mut r = registry();
        all_spaces(&mut r, 3);
        let recent = [space_id(2), space_id(6)];
        // Profile 1 shows one space: its last space, whatever was recent.
        assert_eq!(
            step(&r, &space_id(4), Direction::Previous, &recent),
            Some(space_id(3))
        );
        // Within a profile the steps stay space by space.
        assert_eq!(
            step(&r, &space_id(2), Direction::Next, &recent),
            Some(space_id(3))
        );
        // From the all-spaces profile 3 into profile 2's single space.
        assert_eq!(
            step(&r, &space_id(6), Direction::Previous, &recent),
            Some(space_id(4))
        );
    }

    #[test]
    fn all_spaces_enters_a_one_space_profile_at_its_most_recent_space() {
        let mut r = registry();
        all_spaces(&mut r, 3);
        let recent = [space_id(5), space_id(2)];
        // Profile 1 shows one space but has several: its most recent one, as before.
        assert_eq!(
            step(&r, &space_id(5), Direction::Previous, &recent),
            Some(space_id(4))
        );
        all_spaces(&mut r, 2);
        assert_eq!(
            step(&r, &space_id(4), Direction::Previous, &recent),
            Some(space_id(2))
        );
    }

    #[test]
    fn steps_stop_at_both_ends() {
        let mut r = registry();
        all_spaces(&mut r, 1);
        all_spaces(&mut r, 3);
        assert_eq!(step(&r, &space_id(1), Direction::Previous, &[]), None);
        assert_eq!(step(&r, &space_id(6), Direction::Next, &[]), None);
        let single = Registry::new(profile(1), space(1, 1));
        assert_eq!(step(&single, &space_id(1), Direction::Next, &[]), None);
        assert_eq!(step(&single, &space_id(1), Direction::Previous, &[]), None);
    }

    #[test]
    fn removal_moves_to_a_neighbor_in_the_profile_then_to_a_neighboring_profile() {
        let r = registry();
        let after = |current, removed: &[u32], recent: &[SpaceId]| {
            let removed: Vec<SpaceId> = removed.iter().map(|n| space_id(*n)).collect();
            after_removal(&r, &space_id(current), &removed, recent)
        };
        assert_eq!(after(2, &[2], &[]), Some(space_id(3)));
        assert_eq!(after(3, &[3], &[]), Some(space_id(2)));
        assert_eq!(after(4, &[4], &[]), Some(space_id(5)));
        assert_eq!(after(5, &[5, 6], &[]), Some(space_id(4)));
        assert_eq!(after(2, &[1, 2, 3], &[]), Some(space_id(4)));
        assert_eq!(after(4, &[4], &[space_id(6)]), Some(space_id(6)));
        assert_eq!(
            after(5, &[5, 6], &[space_id(5), space_id(3)]),
            Some(space_id(4))
        );
        let single = Registry::new(profile(1), space(1, 1));
        assert_eq!(
            after_removal(&single, &space_id(1), &[space_id(1)], &[]),
            None
        );
    }
}
