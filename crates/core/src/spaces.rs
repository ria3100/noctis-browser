// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Profiles and spaces.
//!
//! A profile owns site data, history, bookmarks, site icons, site permissions, blocking
//! exceptions, extensions and notifications. A space owns tabs, pinned tabs, folders, shortcuts,
//! its working folder, terminals, conversations, recipes and agent permissions. Every space belongs
//! to one profile, and every profile has at least one space. Profile keys are unique; space keys
//! are unique within their profile.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const MAX_KEY_LENGTH: usize = 64;

/// Version of the saved registry format.
const FORMAT_VERSION: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(String);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpaceId(String);

macro_rules! id_methods {
    ($name:ident) => {
        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_methods!(ProfileId);
id_methods!(SpaceId);

/// What a window's tabs belong to: a space, or nothing in a private window.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Space(SpaceId),
    Private,
}

impl Scope {
    pub fn space(&self) -> Option<&SpaceId> {
        match self {
            Scope::Space(space) => Some(space),
            Scope::Private => None,
        }
    }

    pub fn is_private(&self) -> bool {
        *self == Scope::Private
    }
}

/// Whose site data a page uses: a profile's, or a private window's own, kept only in memory.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DataScope {
    Profile(ProfileId),
    Private,
}

impl DataScope {
    pub fn profile(&self) -> Option<&ProfileId> {
        match self {
            DataScope::Profile(profile) => Some(profile),
            DataScope::Private => None,
        }
    }
}

/// How the sidebar lists a profile's spaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SidebarMode {
    /// Only the current space's tabs.
    #[default]
    OneSpace,
    /// Every space of the profile, under collapsible headers.
    AllSpaces,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    /// Chosen by the user: the folder of its spaces' working folders and the first part of
    /// `NOCTIS_CONNECT_SPACE`. Unique among profiles.
    pub key: String,
    #[serde(default)]
    pub sidebar: SidebarMode,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub id: SpaceId,
    pub profile: ProfileId,
    pub name: String,
    /// Chosen by the user: the working folder name and the second part of `NOCTIS_CONNECT_SPACE`.
    /// Unique among the profile's spaces.
    pub key: String,
    /// Whether a new tab in the space opens the agent column.
    #[serde(default, skip_serializing_if = "NewTabChoice::is_default")]
    pub new_tab_agent: NewTabChoice,
}

/// A space's choice for something new tabs open, over the app-wide setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NewTabChoice {
    /// Follows the app-wide setting.
    #[default]
    Default,
    Open,
    DontOpen,
}

impl NewTabChoice {
    pub const ALL: [Self; 3] = [Self::Default, Self::Open, Self::DontOpen];

    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::Default
    }

    /// Whether a new tab opens it, given the app-wide setting.
    #[must_use]
    pub fn opens(self, app_wide: bool) -> bool {
        match self {
            Self::Default => app_wide,
            Self::Open => true,
            Self::DontOpen => false,
        }
    }
}

/// Why a change to the registry was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryError {
    InvalidKey(KeyProblem),
    KeyTaken,
    UnknownProfile,
    UnknownSpace,
    /// A position past the last of the profile's spaces.
    PositionOutOfRange,
}

/// Why a string can't be a key, in the order they are reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyProblem {
    Empty,
    /// Characters other than lowercase ASCII letters, digits, `-` and `_`.
    Characters,
    LeadingDash,
    /// Longer than [`MAX_KEY_LENGTH`].
    TooLong,
}

/// What removing a profile removed: the profile and its spaces, in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovedProfile {
    pub profile: Profile,
    pub spaces: Vec<Space>,
}

/// What removing a space removed: the space, and its profile when it was the profile's last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub space: Space,
    pub profile: Option<Profile>,
}

/// The profiles and spaces, in display order. Never empty, and every space's profile exists.
/// Spaces are kept grouped by profile, in profile order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registry {
    profiles: Vec<Profile>,
    spaces: Vec<Space>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    profiles: Vec<Profile>,
    spaces: Vec<Space>,
}

impl Registry {
    /// A registry with one space and its profile.
    pub fn new(profile: Profile, space: Space) -> Registry {
        let space = Space {
            profile: profile.id.clone(),
            ..space
        };
        Registry {
            profiles: vec![profile],
            spaces: vec![space],
        }
    }

    /// Reads a saved registry; `None` if it is unreadable, from another format version, or
    /// inconsistent (no spaces, a space without its profile, a profile without spaces, a
    /// duplicate ID or key, or an invalid key).
    pub fn from_json(text: &str) -> Option<Registry> {
        let saved: Saved = serde_json::from_str(text).ok()?;
        if saved.version != FORMAT_VERSION {
            return None;
        }
        let mut registry = Registry {
            profiles: saved.profiles,
            spaces: saved.spaces,
        };
        registry.group_spaces();
        registry.is_consistent().then_some(registry)
    }

    pub fn to_json(&self) -> String {
        let saved = Saved {
            version: FORMAT_VERSION,
            profiles: self.profiles.clone(),
            spaces: self.spaces.clone(),
        };
        serde_json::to_string(&serde_json::json!(saved)).unwrap_or_default()
    }

    /// Orders the spaces by their profile's position, keeping their order within each profile.
    fn group_spaces(&mut self) {
        let rank = |space: &Space| {
            self.profiles
                .iter()
                .position(|p| p.id == space.profile)
                .unwrap_or(usize::MAX)
        };
        let mut spaces = std::mem::take(&mut self.spaces);
        spaces.sort_by_key(rank);
        self.spaces = spaces;
    }

    fn is_consistent(&self) -> bool {
        let unique = |items: Vec<&str>| {
            let mut sorted = items.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len() == items.len()
        };
        !self.spaces.is_empty()
            && self.profiles.iter().all(|p| is_valid_id(p.id.as_str()))
            && self.spaces.iter().all(|s| is_valid_id(s.id.as_str()))
            && unique(self.profiles.iter().map(|p| p.id.as_str()).collect())
            && unique(self.spaces.iter().map(|s| s.id.as_str()).collect())
            && unique(self.profiles.iter().map(|p| p.key.as_str()).collect())
            && self.profiles.iter().all(|p| is_valid_key(&p.key))
            && self.spaces.iter().all(|s| is_valid_key(&s.key))
            && self.profiles.iter().all(|p| {
                unique(self.spaces_of(&p.id).map(|s| s.key.as_str()).collect())
                    && self.spaces_of(&p.id).next().is_some()
            })
            && self
                .spaces
                .iter()
                .all(|s| self.profile(&s.profile).is_some())
    }

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn spaces(&self) -> &[Space] {
        &self.spaces
    }

    pub fn profile(&self, id: &ProfileId) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == *id)
    }

    pub fn space(&self, id: &SpaceId) -> Option<&Space> {
        self.spaces.iter().find(|s| s.id == *id)
    }

    pub fn profile_by_key(&self, key: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.key == key)
    }

    /// The space with key `space` in the profile with key `profile`.
    pub fn find(&self, profile: &str, space: &str) -> Option<&Space> {
        let profile = self.profile_by_key(profile)?;
        self.spaces_of(&profile.id).find(|s| s.key == space)
    }

    /// The profile `space` belongs to.
    pub fn profile_of(&self, space: &SpaceId) -> Option<&ProfileId> {
        self.space(space).map(|s| &s.profile)
    }

    /// `profile/space` keys of a space, as in `NOCTIS_CONNECT_SPACE`.
    pub fn connect_name(&self, space: &SpaceId) -> Option<String> {
        let space = self.space(space)?;
        let profile = self.profile(&space.profile)?;
        Some(format!("{}/{}", profile.key, space.key))
    }

    /// The space a `profile/space` value names.
    pub fn by_connect_name(&self, value: &str) -> Result<&Space, ConnectNameError> {
        let (profile, space) = value
            .trim()
            .split_once('/')
            .filter(|(p, s)| is_valid_key(p) && is_valid_key(s))
            .ok_or(ConnectNameError::Malformed)?;
        self.find(profile, space).ok_or(ConnectNameError::Unknown)
    }

    pub fn first_space(&self) -> &Space {
        &self.spaces[0]
    }

    /// The spaces sharing `profile`, in display order.
    pub fn spaces_of<'a>(&'a self, profile: &'a ProfileId) -> impl Iterator<Item = &'a Space> {
        self.spaces.iter().filter(move |s| s.profile == *profile)
    }

    /// `space`'s position among its profile's spaces, and how many the profile has.
    pub fn position_in_profile(&self, space: &SpaceId) -> Option<(usize, usize)> {
        let profile = self.profile_of(space)?;
        let position = self.spaces_of(profile).position(|s| s.id == *space)?;
        Some((position, self.spaces_of(profile).count()))
    }

    /// Whether removing `space` would also remove its profile.
    pub fn is_last_of_profile(&self, space: &SpaceId) -> bool {
        self.profile_of(space)
            .is_some_and(|profile| self.spaces_of(profile).count() == 1)
    }

    /// Whether a space of `profile` other than `except` uses `key`.
    pub fn space_key_taken(
        &self,
        profile: &ProfileId,
        key: &str,
        except: Option<&SpaceId>,
    ) -> bool {
        self.spaces_of(profile)
            .any(|s| s.key == key && Some(&s.id) != except)
    }

    /// Whether a profile other than `except` uses `key`.
    pub fn profile_key_taken(&self, key: &str, except: Option<&ProfileId>) -> bool {
        self.profiles
            .iter()
            .any(|p| p.key == key && Some(&p.id) != except)
    }

    /// A valid key derived from a space name, unused in `profile` (any key fits a new profile);
    /// `None` if the name has letters outside ASCII (such as Japanese) or no letters or digits.
    pub fn suggested_space_key(&self, profile: Option<&ProfileId>, name: &str) -> Option<String> {
        let base = key_from_name(name)?;
        Some(unused_key(&base, |key| {
            profile.is_some_and(|profile| self.space_key_taken(profile, key, None))
        }))
    }

    /// A valid key derived from a profile name, unused by other profiles; `None` as for spaces.
    pub fn suggested_profile_key(&self, name: &str) -> Option<String> {
        let base = key_from_name(name)?;
        Some(unused_key(&base, |key| self.profile_key_taken(key, None)))
    }

    /// Checks that `key` can be the key of a space of `profile`, other than `except`.
    pub fn check_space_key(
        &self,
        profile: &ProfileId,
        key: &str,
        except: Option<&SpaceId>,
    ) -> Result<(), RegistryError> {
        if let Some(problem) = key_problem(key) {
            Err(RegistryError::InvalidKey(problem))
        } else if self.space_key_taken(profile, key, except) {
            Err(RegistryError::KeyTaken)
        } else {
            Ok(())
        }
    }

    /// Checks that `key` can be the key of a profile other than `except`.
    pub fn check_profile_key(
        &self,
        key: &str,
        except: Option<&ProfileId>,
    ) -> Result<(), RegistryError> {
        if let Some(problem) = key_problem(key) {
            Err(RegistryError::InvalidKey(problem))
        } else if self.profile_key_taken(key, except) {
            Err(RegistryError::KeyTaken)
        } else {
            Ok(())
        }
    }

    /// Adds `space` after the other spaces of its existing profile `space.profile`.
    pub fn add_space(&mut self, space: Space) -> Result<(), RegistryError> {
        if self.profile(&space.profile).is_none() {
            return Err(RegistryError::UnknownProfile);
        }
        self.check_space_key(&space.profile, &space.key, None)?;
        self.spaces.push(space);
        self.group_spaces();
        Ok(())
    }

    /// Adds `space` at the end with the new profile `profile`, which gets its name and key.
    pub fn add_space_with_profile(
        &mut self,
        profile: Profile,
        space: Space,
    ) -> Result<(), RegistryError> {
        self.check_profile_key(&profile.key, None)?;
        if let Some(problem) = key_problem(&space.key) {
            return Err(RegistryError::InvalidKey(problem));
        }
        self.spaces.push(Space {
            profile: profile.id.clone(),
            ..space
        });
        self.profiles.push(profile);
        Ok(())
    }

    pub fn rename_profile(&mut self, id: &ProfileId, name: &str) -> Result<(), RegistryError> {
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == *id)
            .ok_or(RegistryError::UnknownProfile)?;
        name.clone_into(&mut profile.name);
        Ok(())
    }

    pub fn set_sidebar_mode(
        &mut self,
        id: &ProfileId,
        mode: SidebarMode,
    ) -> Result<(), RegistryError> {
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == *id)
            .ok_or(RegistryError::UnknownProfile)?;
        profile.sidebar = mode;
        Ok(())
    }

    /// Changes a space's name and choices; its key and profile stay.
    pub fn update_space(&mut self, space: Space) -> Result<(), RegistryError> {
        let found = self
            .spaces
            .iter_mut()
            .find(|s| s.id == space.id)
            .ok_or(RegistryError::UnknownSpace)?;
        *found = Space {
            profile: found.profile.clone(),
            key: found.key.clone(),
            ..space
        };
        Ok(())
    }

    pub fn set_space_key(&mut self, id: &SpaceId, key: &str) -> Result<(), RegistryError> {
        let profile = self
            .profile_of(id)
            .ok_or(RegistryError::UnknownSpace)?
            .clone();
        self.check_space_key(&profile, key, Some(id))?;
        if let Some(space) = self.spaces.iter_mut().find(|s| s.id == *id) {
            key.clone_into(&mut space.key);
        }
        Ok(())
    }

    pub fn set_profile_key(&mut self, id: &ProfileId, key: &str) -> Result<(), RegistryError> {
        self.check_profile_key(key, Some(id))?;
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == *id)
            .ok_or(RegistryError::UnknownProfile)?;
        key.clone_into(&mut profile.key);
        Ok(())
    }

    /// Moves `id` to `position` among its profile's spaces (0 is the first); spaces of other
    /// profiles keep their places. Returns whether the order changed.
    pub fn move_space(&mut self, id: &SpaceId, position: usize) -> Result<bool, RegistryError> {
        let (from, count) = self
            .position_in_profile(id)
            .ok_or(RegistryError::UnknownSpace)?;
        if position >= count {
            return Err(RegistryError::PositionOutOfRange);
        }
        if position == from {
            return Ok(false);
        }
        let profile = self
            .profile_of(id)
            .ok_or(RegistryError::UnknownSpace)?
            .clone();
        let slots: Vec<usize> = (0..self.spaces.len())
            .filter(|&i| self.spaces[i].profile == profile)
            .collect();
        let mut order: Vec<Space> = slots.iter().map(|&i| self.spaces[i].clone()).collect();
        let moved = order.remove(from);
        order.insert(position, moved);
        for (slot, space) in slots.into_iter().zip(order) {
            self.spaces[slot] = space;
        }
        Ok(true)
    }

    /// Removes a space, and its profile if it has no other space. Refuses the last space.
    pub fn remove_space(&mut self, id: &SpaceId) -> Option<Removed> {
        if self.spaces.len() <= 1 {
            return None;
        }
        let index = self.spaces.iter().position(|s| s.id == *id)?;
        let space = self.spaces.remove(index);
        let profile = if self.spaces.iter().any(|s| s.profile == space.profile) {
            None
        } else {
            let index = self.profiles.iter().position(|p| p.id == space.profile)?;
            Some(self.profiles.remove(index))
        };
        Some(Removed { space, profile })
    }

    /// Removes a profile and all its spaces. Refuses the last profile.
    pub fn remove_profile(&mut self, id: &ProfileId) -> Option<RemovedProfile> {
        if self.profiles.len() <= 1 {
            return None;
        }
        let index = self.profiles.iter().position(|p| p.id == *id)?;
        let profile = self.profiles.remove(index);
        let (spaces, kept) = std::mem::take(&mut self.spaces)
            .into_iter()
            .partition(|s| s.profile == *id);
        self.spaces = kept;
        Some(RemovedProfile { profile, spaces })
    }

    /// The working folder of `space` under the home folder `home`.
    pub fn working_folder(&self, home: &Path, space: &SpaceId) -> Option<PathBuf> {
        let space = self.space(space)?;
        let profile = self.profile(&space.profile)?;
        Some(crate::working_folder::path(home, &profile.key, &space.key))
    }
}

/// Why a `NOCTIS_CONNECT_SPACE` value names no space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectNameError {
    /// Not `profile/space` with two valid keys.
    Malformed,
    Unknown,
}

/// `base`, or `base-2`, `base-3`, … if `taken`.
fn unused_key(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut key = base.to_owned();
    let mut number = 2;
    while taken(&key) {
        key = numbered_key(base, number);
        number += 1;
    }
    key
}

/// Whether `id` is a UUID (`8-4-4-4-12` hexadecimal digits). Profile and space IDs name folders,
/// so saved IDs in any other form are rejected.
pub fn is_valid_id(id: &str) -> bool {
    const GROUPS: [usize; 5] = [8, 4, 4, 4, 12];
    let parts: Vec<&str> = id.split('-').collect();
    parts.len() == GROUPS.len()
        && parts
            .iter()
            .zip(GROUPS)
            .all(|(part, len)| part.len() == len && part.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Lowercase ASCII letters, digits, `-` and `_`, not starting with `-`, at most
/// [`MAX_KEY_LENGTH`] long.
pub fn is_valid_key(key: &str) -> bool {
    key_problem(key).is_none()
}

/// Why `key` can't be a key: the first of [`KeyProblem`]'s problems it has.
pub fn key_problem(key: &str) -> Option<KeyProblem> {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
    if key.is_empty() {
        Some(KeyProblem::Empty)
    } else if !key.bytes().all(allowed) {
        Some(KeyProblem::Characters)
    } else if key.starts_with('-') {
        Some(KeyProblem::LeadingDash)
    } else if key.len() > MAX_KEY_LENGTH {
        Some(KeyProblem::TooLong)
    } else {
        None
    }
}

/// `base-number`, with `base` shortened so the result stays within [`MAX_KEY_LENGTH`].
fn numbered_key(base: &str, number: u32) -> String {
    let suffix = format!("-{number}");
    let room = MAX_KEY_LENGTH.saturating_sub(suffix.len());
    let base = base[..base.len().min(room)].trim_end_matches('-');
    format!("{base}{suffix}")
}

/// `name` in lowercase with words joined by `-` (`spaceA` and `Space A` become `space-a`).
fn key_from_name(name: &str) -> Option<String> {
    if name.chars().any(|c| c.is_alphanumeric() && !c.is_ascii()) {
        return None;
    }
    let mut key = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && previous_lower {
                key.push('-');
            }
            key.push(c.to_ascii_lowercase());
            previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        } else {
            if !key.is_empty() && !key.ends_with('-') {
                key.push('-');
            }
            previous_lower = false;
        }
    }
    let key: String = key
        .trim_end_matches('-')
        .chars()
        .take(MAX_KEY_LENGTH)
        .collect();
    let key = key.trim_end_matches('-');
    (!key.is_empty()).then(|| key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const P1: &str = "00000000-0000-4000-8000-0000000000a1";
    const P2: &str = "00000000-0000-4000-8000-0000000000a2";
    const P3: &str = "00000000-0000-4000-8000-0000000000a3";
    const S1: &str = "00000000-0000-4000-8000-0000000000b1";
    const S2: &str = "00000000-0000-4000-8000-0000000000b2";
    const S3: &str = "00000000-0000-4000-8000-0000000000b3";
    const S4: &str = "00000000-0000-4000-8000-0000000000b4";
    const S5: &str = "00000000-0000-4000-8000-0000000000b5";

    fn space(id: &str, key: &str) -> Space {
        Space {
            id: SpaceId::new(id),
            profile: ProfileId::new(P1),
            name: key.to_owned(),
            key: key.to_owned(),
            new_tab_agent: NewTabChoice::Default,
        }
    }

    fn profile(id: &str, key: &str) -> Profile {
        Profile {
            id: ProfileId::new(id),
            name: key.to_uppercase(),
            key: key.into(),
            sidebar: SidebarMode::default(),
        }
    }

    fn registry() -> Registry {
        Registry::new(
            Profile {
                id: ProfileId::new(P1),
                name: "Personal".into(),
                key: "personal".into(),
                sidebar: SidebarMode::default(),
            },
            space(S1, "main"),
        )
    }

    #[test]
    fn key_problems_are_reported_in_order() {
        let long = "a".repeat(MAX_KEY_LENGTH + 1);
        let long_dash = format!("-{long}");
        let long_bad = format!("-{long}A");
        for (key, problem) in [
            ("work", None),
            ("a-b_2", None),
            (&"a".repeat(MAX_KEY_LENGTH)[..], None),
            ("", Some(KeyProblem::Empty)),
            ("Work", Some(KeyProblem::Characters)),
            ("仕事", Some(KeyProblem::Characters)),
            ("a b", Some(KeyProblem::Characters)),
            ("-A", Some(KeyProblem::Characters)),
            (&long_bad[..], Some(KeyProblem::Characters)),
            ("-work", Some(KeyProblem::LeadingDash)),
            (&long_dash[..], Some(KeyProblem::LeadingDash)),
            (&long[..], Some(KeyProblem::TooLong)),
            ("_work", None),
        ] {
            assert_eq!(key_problem(key), problem, "{key}");
            assert_eq!(is_valid_key(key), problem.is_none(), "{key}");
        }
    }

    #[test]
    fn keys_from_names_are_valid() {
        for (name, key) in [
            ("Work", "work"),
            ("spaceA", "space-a"),
            ("MyWork", "my-work"),
            ("Side Project 2026", "side-project-2026"),
            (" -A_b- ", "a-b"),
        ] {
            assert_eq!(key_from_name(name).as_deref(), Some(key));
            assert!(is_valid_key(key));
        }
        assert_eq!(key_from_name("仕事"), None);
        assert_eq!(key_from_name("仕事 Tokyo"), None);
        assert_eq!(key_from_name("///"), None);
    }

    #[test]
    fn numbered_keys_fit() {
        assert_eq!(numbered_key("work", 2), "work-2");
        let long = "a".repeat(MAX_KEY_LENGTH);
        let key = numbered_key(&long, 12);
        assert_eq!(key.len(), MAX_KEY_LENGTH);
        assert!(key.ends_with("-12"));
        assert!(is_valid_key(&key));
        let dashed = format!("{}-b", "a".repeat(MAX_KEY_LENGTH - 3));
        assert!(is_valid_key(&numbered_key(&dashed, 2)));
    }

    #[test]
    fn key_rules() {
        assert!(is_valid_key("side_project-2"));
        assert!(!is_valid_key(""));
        assert!(!is_valid_key("-work"));
        assert!(!is_valid_key("Work"));
        assert!(!is_valid_key("仕事"));
        assert!(!is_valid_key("a/b"));
        assert!(!is_valid_key(".work"));
        assert!(!is_valid_key(&"a".repeat(65)));
    }

    #[test]
    fn suggested_keys_skip_keys_taken_in_the_profile() {
        let r = registry();
        assert_eq!(
            r.suggested_space_key(Some(&ProfileId::new(P1)), "Work")
                .as_deref(),
            Some("work")
        );
        assert_eq!(
            r.suggested_space_key(Some(&ProfileId::new(P1)), "Main")
                .as_deref(),
            Some("main-2")
        );
        assert_eq!(r.suggested_space_key(None, "Main").as_deref(), Some("main"));
        assert_eq!(r.suggested_space_key(None, "仕事"), None);
    }

    #[test]
    fn new_profiles_take_the_chosen_name_and_key() {
        let mut r = registry();
        assert_eq!(
            r.add_space_with_profile(profile(P2, "personal"), space(S2, "main")),
            Err(RegistryError::KeyTaken)
        );
        assert_eq!(
            r.add_space_with_profile(profile(P2, "Bad"), space(S2, "main")),
            Err(RegistryError::InvalidKey(KeyProblem::Characters))
        );
        assert_eq!(
            r.add_space_with_profile(profile(P2, "work"), space(S2, "Bad")),
            Err(RegistryError::InvalidKey(KeyProblem::Characters))
        );
        assert_eq!(r.profiles().len(), 1);
        r.add_space_with_profile(profile(P2, "work"), space(S2, "main"))
            .unwrap();
        assert_eq!(r.profile_of(&SpaceId::new(S2)), Some(&ProfileId::new(P2)));
        assert_eq!(r.profile(&ProfileId::new(P2)).unwrap().name, "WORK");
        assert_eq!(r.suggested_profile_key("Work").as_deref(), Some("work-2"));
        assert_eq!(r.suggested_profile_key("Home").as_deref(), Some("home"));
        assert_eq!(r.suggested_profile_key("仕事"), None);
        r.rename_profile(&ProfileId::new(P2), "Job").unwrap();
        assert_eq!(r.profile(&ProfileId::new(P2)).unwrap().name, "Job");
        assert_eq!(
            r.rename_profile(&ProfileId::new(P3), "x"),
            Err(RegistryError::UnknownProfile)
        );
    }

    #[test]
    fn removing_a_profile_removes_its_spaces_but_never_the_last_profile() {
        let mut r = registry();
        assert_eq!(r.remove_profile(&ProfileId::new(P1)), None);
        r.add_space_with_profile(profile(P2, "work"), space(S2, "a"))
            .unwrap();
        r.add_space(space(S3, "b")).unwrap();
        r.add_space(Space {
            profile: ProfileId::new(P2),
            ..space("00000000-0000-4000-8000-0000000000b4", "c")
        })
        .unwrap();
        let removed = r.remove_profile(&ProfileId::new(P2)).unwrap();
        assert_eq!(removed.profile.key, "work");
        assert_eq!(
            removed
                .spaces
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>(),
            ["a", "c"]
        );
        assert_eq!(
            r.spaces()
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>(),
            ["main", "b"]
        );
        assert_eq!(r.remove_profile(&ProfileId::new(P1)), None);
        assert_eq!(r.remove_profile(&ProfileId::new(P3)), None);
        assert!(Registry::from_json(&r.to_json()).is_some());
    }

    #[test]
    fn spaces_stay_grouped_by_profile() {
        let mut r = registry();
        r.add_space_with_profile(profile(P2, "work"), space(S2, "a"))
            .unwrap();
        r.add_space(space(S3, "b")).unwrap();
        let keys = |r: &Registry| r.spaces().iter().map(|s| s.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&r), ["main", "b", "a"]);
        let mut saved: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        saved["spaces"].as_array_mut().unwrap().swap(1, 2);
        let read = Registry::from_json(&saved.to_string()).unwrap();
        assert_eq!(keys(&read), ["main", "b", "a"]);
    }

    #[test]
    fn a_space_choice_overrides_the_app_wide_setting_for_new_tabs() {
        for app_wide in [false, true] {
            assert_eq!(NewTabChoice::Default.opens(app_wide), app_wide);
            assert!(NewTabChoice::Open.opens(app_wide));
            assert!(!NewTabChoice::DontOpen.opens(app_wide));
        }
    }

    #[test]
    fn a_new_tab_choice_is_saved_only_when_not_the_default() {
        let mut r = registry();
        let json = r.to_json();
        assert!(!json.contains("new_tab_agent"));
        let id = SpaceId::new(S1);
        for choice in [
            NewTabChoice::Open,
            NewTabChoice::DontOpen,
            NewTabChoice::Default,
        ] {
            let space = Space {
                new_tab_agent: choice,
                ..r.space(&id).unwrap().clone()
            };
            r.update_space(space).unwrap();
            let read = Registry::from_json(&r.to_json()).unwrap();
            assert_eq!(read.space(&id).unwrap().new_tab_agent, choice);
        }
        assert_eq!(r.to_json(), json);
    }

    #[test]
    fn a_registry_with_space_icons_and_colors_still_loads() {
        let saved = format!(
            r#"{{"version":2,
            "profiles":[
                {{"id":"{P1}","name":"Personal","key":"personal","sidebar":"all-spaces"}},
                {{"id":"{P2}","name":"Work","key":"work"}}],
            "spaces":[
                {{"id":"{S1}","profile":"{P1}","name":"Main","key":"main","symbol":"person","color":"blue"}},
                {{"id":"{S2}","profile":"{P1}","name":"Read","key":"read","symbol":"book","color":"green"}},
                {{"id":"{S3}","profile":"{P2}","name":"Code","key":"code","symbol":"hammer","color":"orange"}}]}}"#
        );
        let r = Registry::from_json(&saved).unwrap();
        let names = |r: &Registry| {
            r.spaces()
                .iter()
                .map(|s| {
                    (
                        s.id.as_str().to_owned(),
                        s.profile.as_str().to_owned(),
                        s.name.clone(),
                        s.key.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let expected = [
            (S1, P1, "Main", "main"),
            (S2, P1, "Read", "read"),
            (S3, P2, "Code", "code"),
        ]
        .map(|(id, profile, name, key)| {
            (
                id.to_owned(),
                profile.to_owned(),
                name.to_owned(),
                key.to_owned(),
            )
        });
        assert_eq!(names(&r), expected);
        let profiles: Vec<_> = r
            .profiles()
            .iter()
            .map(|p| (p.name.as_str(), p.key.as_str(), p.sidebar))
            .collect();
        assert_eq!(
            profiles,
            [
                ("Personal", "personal", SidebarMode::AllSpaces),
                ("Work", "work", SidebarMode::OneSpace)
            ]
        );
        let json = r.to_json();
        assert!(!json.contains("symbol") && !json.contains("color"));
        assert!(json.contains(r#""version":2"#));
        assert_eq!(names(&Registry::from_json(&json).unwrap()), expected);
    }

    #[test]
    fn sidebar_mode_is_saved_per_profile_and_defaults_to_one_space() {
        let mut r = registry();
        let id = ProfileId::new(P1);
        assert_eq!(r.profile(&id).unwrap().sidebar, SidebarMode::OneSpace);
        r.set_sidebar_mode(&id, SidebarMode::AllSpaces).unwrap();
        let json = r.to_json();
        assert!(json.contains(r#""sidebar":"all-spaces""#));
        let read = Registry::from_json(&json).unwrap();
        assert_eq!(read.profile(&id).unwrap().sidebar, SidebarMode::AllSpaces);
        let without = json.replace(r#","sidebar":"all-spaces""#, "");
        assert_ne!(without, json);
        let read = Registry::from_json(&without).unwrap();
        assert_eq!(read.profile(&id).unwrap().sidebar, SidebarMode::OneSpace);
        assert_eq!(
            r.set_sidebar_mode(&ProfileId::new(P2), SidebarMode::OneSpace),
            Err(RegistryError::UnknownProfile)
        );
    }

    #[test]
    fn space_keys_are_unique_within_a_profile() {
        let mut r = registry();
        assert_eq!(r.add_space(space(S2, "main")), Err(RegistryError::KeyTaken));
        assert_eq!(r.add_space(space(S2, "work")), Ok(()));
        r.add_space_with_profile(profile(P2, "main"), space(S3, "main"))
            .unwrap();
        assert_eq!(r.find("personal", "main").map(|s| s.id.as_str()), Some(S1));
        assert_eq!(r.find("main", "main").map(|s| s.id.as_str()), Some(S3));
        assert_eq!(r.find("personal", "missing"), None);
        assert_eq!(
            r.add_space(Space {
                profile: ProfileId::new("00000000-0000-4000-8000-0000000000a9"),
                ..space("00000000-0000-4000-8000-0000000000b9", "x")
            }),
            Err(RegistryError::UnknownProfile)
        );
        assert_eq!(Registry::from_json(&r.to_json()), Some(r));
    }

    #[test]
    fn connect_names() {
        let mut r = registry();
        r.add_space(space(S2, "work")).unwrap();
        assert_eq!(
            r.connect_name(&SpaceId::new(S2)).as_deref(),
            Some("personal/work")
        );
        assert_eq!(
            r.by_connect_name(" personal/work ").map(|s| s.id.as_str()),
            Ok(S2)
        );
        for bad in [
            "work",
            "personal/",
            "/work",
            "personal/work/x",
            "Personal/work",
            "",
        ] {
            assert_eq!(
                r.by_connect_name(bad),
                Err(ConnectNameError::Malformed),
                "{bad:?}"
            );
        }
        assert_eq!(
            r.by_connect_name("personal/other"),
            Err(ConnectNameError::Unknown)
        );
        assert_eq!(
            r.by_connect_name("other/work"),
            Err(ConnectNameError::Unknown)
        );
    }

    fn ids(r: &Registry) -> Vec<&str> {
        r.spaces().iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn spaces_move_within_their_profile() {
        let mut r = registry();
        r.add_space(space(S2, "work")).unwrap();
        r.add_space_with_profile(profile(P2, "solo"), space(S3, "solo"))
            .unwrap();
        r.add_space(Space {
            profile: ProfileId::new(P2),
            ..space(S4, "side")
        })
        .unwrap();
        r.add_space(space(S5, "play")).unwrap();
        assert_eq!(ids(&r), [S1, S2, S5, S3, S4]);
        let s5 = SpaceId::new(S5);
        assert_eq!(r.position_in_profile(&s5), Some((2, 3)));
        assert_eq!(r.move_space(&s5, 0), Ok(true));
        assert_eq!(ids(&r), [S5, S1, S2, S3, S4]);
        assert_eq!(r.first_space().id, s5);
        assert_eq!(r.move_space(&SpaceId::new(S1), 2), Ok(true));
        assert_eq!(ids(&r), [S5, S2, S1, S3, S4]);
        assert_eq!(r.move_space(&SpaceId::new(S4), 0), Ok(true));
        assert_eq!(
            ids(&r),
            [S5, S2, S1, S4, S3],
            "other profiles keep their places"
        );
        let before = r.clone();
        assert_eq!(r.move_space(&SpaceId::new(S2), 1), Ok(false));
        assert_eq!(
            r.move_space(&SpaceId::new(S2), 3),
            Err(RegistryError::PositionOutOfRange)
        );
        assert_eq!(
            r.move_space(&SpaceId::new("missing"), 0),
            Err(RegistryError::UnknownSpace)
        );
        assert_eq!(r, before);
        assert_eq!(r.position_in_profile(&SpaceId::new("missing")), None);
        let saved = Registry::from_json(&r.to_json()).unwrap();
        assert_eq!(saved, r, "the order is saved");
    }

    #[test]
    fn keys_change_only_to_valid_unused_ones() {
        let mut r = registry();
        r.add_space(space(S2, "work")).unwrap();
        r.add_space_with_profile(profile(P2, "solo"), space(S3, "solo"))
            .unwrap();
        let s2 = SpaceId::new(S2);
        assert_eq!(r.set_space_key(&s2, "main"), Err(RegistryError::KeyTaken));
        assert_eq!(
            r.set_space_key(&s2, "Job"),
            Err(RegistryError::InvalidKey(KeyProblem::Characters))
        );
        assert_eq!(
            r.set_space_key(&s2, "solo"),
            Ok(()),
            "used only in another profile"
        );
        assert_eq!(
            r.set_space_key(&SpaceId::new("missing"), "x"),
            Err(RegistryError::UnknownSpace)
        );
        let p1 = ProfileId::new(P1);
        assert_eq!(r.set_profile_key(&p1, "solo"), Err(RegistryError::KeyTaken));
        assert_eq!(
            r.set_profile_key(&p1, "../x"),
            Err(RegistryError::InvalidKey(KeyProblem::Characters))
        );
        assert_eq!(r.set_profile_key(&p1, "home"), Ok(()));
        assert_eq!(r.connect_name(&s2).as_deref(), Some("home/solo"));
        assert_eq!(
            r.working_folder(Path::new("/h"), &s2),
            Some(PathBuf::from("/h/.noctis/home/solo"))
        );
    }

    #[test]
    fn updating_keeps_the_key_and_profile() {
        let mut r = registry();
        let renamed = Space {
            name: "Desk".into(),
            profile: ProfileId::new(P2),
            ..space(S1, "other")
        };
        assert_eq!(r.update_space(renamed), Ok(()));
        let updated = r.space(&SpaceId::new(S1)).unwrap();
        assert_eq!(
            (
                updated.name.as_str(),
                updated.key.as_str(),
                updated.profile.as_str()
            ),
            ("Desk", "main", P1)
        );
        assert_eq!(
            r.update_space(space("missing", "x")),
            Err(RegistryError::UnknownSpace)
        );
    }

    #[test]
    fn removing_a_space_removes_its_profile_only_when_last() {
        let mut r = registry();
        assert_eq!(
            r.remove_space(&SpaceId::new(S1)),
            None,
            "never the last space"
        );
        r.add_space(space(S2, "work")).unwrap();
        r.add_space_with_profile(profile(P2, "solo"), space(S3, "solo"))
            .unwrap();
        assert!(!r.is_last_of_profile(&SpaceId::new(S1)));
        assert!(r.is_last_of_profile(&SpaceId::new(S3)));
        assert_eq!(r.remove_space(&SpaceId::new(S2)).unwrap().profile, None);
        let removed = r.remove_space(&SpaceId::new(S3)).unwrap();
        assert_eq!(removed.profile.map(|p| p.id), Some(ProfileId::new(P2)));
        assert_eq!(r.profiles().len(), 1);
        assert_eq!(r.spaces_of(&ProfileId::new(P1)).count(), 1);
        assert_eq!(r.remove_space(&SpaceId::new("missing")), None);
    }

    #[test]
    fn saved_registries_round_trip() {
        let mut r = registry();
        r.add_space_with_profile(profile(P2, "work"), space(S2, "work"))
            .unwrap();
        assert_eq!(Registry::from_json(&r.to_json()), Some(r));
    }

    #[test]
    fn inconsistent_saved_registries_are_rejected() {
        let mut r = registry();
        r.add_space(space(S2, "work")).unwrap();
        let json = r.to_json();
        assert!(Registry::from_json(&json).is_some());
        assert_eq!(
            Registry::from_json(&json.replace("\"version\":2", "\"version\":1")),
            None
        );
        assert_eq!(
            Registry::from_json(&json.replace("\"key\":\"work\"", "\"key\":\"main\"")),
            None,
            "duplicate space key in a profile"
        );
        assert_eq!(
            Registry::from_json(&json.replace("\"key\":\"personal\"", "\"key\":\"Bad\"")),
            None
        );
        assert_eq!(
            Registry::from_json(&json.replace("\"key\":\"work\"", "\"key\":\"Bad\"")),
            None
        );
        assert_eq!(Registry::from_json("{}"), None);
        assert_eq!(
            Registry::from_json(r#"{"version":2,"profiles":[],"spaces":[]}"#),
            None
        );
        let orphan = json.replace(
            &format!(r#""profiles":[{{"id":"{P1}","#),
            &format!(r#""profiles":[{{"id":"00000000-0000-4000-8000-0000000000a9","name":"x","key":"x"}},{{"id":"{P1}","#),
        );
        assert_ne!(orphan, json);
        assert_eq!(
            Registry::from_json(&orphan),
            None,
            "a profile without spaces"
        );
        let mut two = registry();
        two.add_space_with_profile(profile(P2, "work"), space(S2, "work"))
            .unwrap();
        let duplicate = two.to_json().replace(
            "\"key\":\"work\",\"sidebar\"",
            "\"key\":\"personal\",\"sidebar\"",
        );
        assert_ne!(duplicate, two.to_json());
        assert_eq!(
            Registry::from_json(&duplicate),
            None,
            "duplicate profile key"
        );
    }

    #[test]
    fn saved_ids_must_be_uuids() {
        let json = registry().to_json();
        for bad in [
            "",
            "..",
            "../x",
            "a/b",
            "00000000-0000-4000-8000-0000000000a1/..",
        ] {
            let changed = json.replace(P1, bad);
            assert_eq!(Registry::from_json(&changed), None, "profile id {bad:?}");
            let changed = json.replace(S1, bad);
            assert_eq!(Registry::from_json(&changed), None, "space id {bad:?}");
        }
    }

    #[test]
    fn id_format() {
        assert!(is_valid_id("6E6F6374-6973-4578-9065-6E73696F6E73"));
        assert!(is_valid_id("6e6f6374-6973-4578-9065-6e73696f6e73"));
        assert!(!is_valid_id(""));
        assert!(!is_valid_id(".."));
        assert!(!is_valid_id("6E6F6374-6973-4578-9065-6E73696F6E7"));
        assert!(!is_valid_id("6E6F6374-6973-4578-9065-6E73696F6E7G"));
        assert!(!is_valid_id("6E6F63746-973-4578-9065-6E73696F6E73"));
    }

    #[test]
    fn scopes() {
        let space = Scope::Space(SpaceId::new(S1));
        assert_eq!(space.space(), Some(&SpaceId::new(S1)));
        assert!(Scope::Private.is_private());
        assert_eq!(DataScope::Private.profile(), None);
    }
}
