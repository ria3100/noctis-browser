// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Profiles and spaces.
//!
//! A profile owns site data, history, bookmarks, site icons, site permissions, blocking
//! exceptions, extensions and notifications. A space owns tabs, pinned tabs, folders, shortcuts,
//! its working folder, terminals, conversations and recipes. Every space belongs to one profile,
//! and every profile has at least one space.

use std::fmt;

use serde::{Deserialize, Serialize};

pub const MAX_KEY_LENGTH: usize = 64;

/// Version of the saved registry format.
const FORMAT_VERSION: u32 = 1;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpaceColor {
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Gray,
}

impl SpaceColor {
    pub const ALL: [SpaceColor; 9] = [
        SpaceColor::Blue,
        SpaceColor::Purple,
        SpaceColor::Pink,
        SpaceColor::Red,
        SpaceColor::Orange,
        SpaceColor::Yellow,
        SpaceColor::Green,
        SpaceColor::Teal,
        SpaceColor::Gray,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub id: SpaceId,
    pub profile: ProfileId,
    pub name: String,
    /// Chosen by the user: the working folder name and the value of `NOCTIS_SPACE` for external
    /// agents. Unique among spaces.
    pub key: String,
    /// SF Symbol name.
    pub symbol: String,
    pub color: SpaceColor,
}

/// Why a space's key cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    Invalid,
    Taken,
}

/// What removing a space removed: the space, and its profile when it was the profile's last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removed {
    pub space: Space,
    pub profile: Option<Profile>,
}

/// The profiles and spaces, in display order. Never empty, and every space's profile exists.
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
    pub fn new(profile: ProfileId, space: Space) -> Registry {
        let space = Space {
            profile: profile.clone(),
            ..space
        };
        Registry {
            profiles: vec![Profile { id: profile }],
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
        let registry = Registry {
            profiles: saved.profiles,
            spaces: saved.spaces,
        };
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
            && unique(self.spaces.iter().map(|s| s.key.as_str()).collect())
            && self.spaces.iter().all(|s| is_valid_key(&s.key))
            && self
                .spaces
                .iter()
                .all(|s| self.profile(&s.profile).is_some())
            && self
                .profiles
                .iter()
                .all(|p| self.spaces.iter().any(|s| s.profile == p.id))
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

    pub fn by_key(&self, key: &str) -> Option<&Space> {
        self.spaces.iter().find(|s| s.key == key)
    }

    /// The profile `space` belongs to.
    pub fn profile_of(&self, space: &SpaceId) -> Option<&ProfileId> {
        self.space(space).map(|s| &s.profile)
    }

    pub fn first_space(&self) -> &Space {
        &self.spaces[0]
    }

    /// Whether a space other than `except` uses `key`.
    pub fn key_taken(&self, key: &str, except: Option<&SpaceId>) -> bool {
        self.spaces
            .iter()
            .any(|s| s.key == key && Some(&s.id) != except)
    }

    /// A valid, unused key derived from a space name; `None` if the name has letters outside
    /// ASCII (such as Japanese) or no letters or digits.
    pub fn suggested_key(&self, name: &str) -> Option<String> {
        let base = key_from_name(name)?;
        let mut key = base.clone();
        let mut number = 2;
        while self.key_taken(&key, None) {
            key = numbered_key(&base, number);
            number += 1;
        }
        Some(key)
    }

    fn check_key(&self, key: &str, except: Option<&SpaceId>) -> Result<(), KeyError> {
        if !is_valid_key(key) {
            Err(KeyError::Invalid)
        } else if self.key_taken(key, except) {
            Err(KeyError::Taken)
        } else {
            Ok(())
        }
    }

    /// Adds `space` at the end with a new profile `profile` of its own.
    pub fn add_space_with_profile(
        &mut self,
        profile: ProfileId,
        space: Space,
    ) -> Result<(), KeyError> {
        self.check_key(&space.key, None)?;
        self.profiles.push(Profile {
            id: profile.clone(),
        });
        self.spaces.push(Space { profile, ..space });
        Ok(())
    }

    /// Adds `space` at the end, sharing the existing profile `space.profile`. Returns whether that
    /// profile exists.
    pub fn add_space(&mut self, space: Space) -> Result<bool, KeyError> {
        self.check_key(&space.key, None)?;
        if self.profile(&space.profile).is_none() {
            return Ok(false);
        }
        self.spaces.push(space);
        Ok(true)
    }

    /// The spaces sharing `profile`, in display order.
    pub fn spaces_of<'a>(&'a self, profile: &'a ProfileId) -> impl Iterator<Item = &'a Space> {
        self.spaces.iter().filter(move |s| s.profile == *profile)
    }

    /// Whether removing `space` would also remove its profile.
    pub fn is_last_of_profile(&self, space: &SpaceId) -> bool {
        self.profile_of(space)
            .is_some_and(|profile| self.spaces_of(profile).count() == 1)
    }

    /// Replaces the space with `space`'s ID, keeping its profile. Returns whether it exists.
    pub fn update_space(&mut self, space: Space) -> Result<bool, KeyError> {
        self.check_key(&space.key, Some(&space.id))?;
        let Some(found) = self.spaces.iter_mut().find(|s| s.id == space.id) else {
            return Ok(false);
        };
        let profile = found.profile.clone();
        *found = Space { profile, ..space };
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

/// Lowercase ASCII letters, digits, `-` and `_`, not starting with `-`.
pub fn is_valid_key(key: &str) -> bool {
    (1..=MAX_KEY_LENGTH).contains(&key.len())
        && !key.starts_with('-')
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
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

    fn space(id: &str, key: &str) -> Space {
        Space {
            id: SpaceId::new(id),
            profile: ProfileId::new(""),
            name: key.to_owned(),
            key: key.to_owned(),
            symbol: "person".to_owned(),
            color: SpaceColor::Blue,
        }
    }

    fn registry() -> Registry {
        Registry::new(
            ProfileId::new("00000000-0000-4000-8000-0000000000a1"),
            space("00000000-0000-4000-8000-0000000000b1", "personal"),
        )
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
    fn suggested_keys_skip_taken_ones() {
        let mut r = registry();
        assert_eq!(r.suggested_key("Work").as_deref(), Some("work"));
        r.add_space_with_profile(
            ProfileId::new("00000000-0000-4000-8000-0000000000a2"),
            space("00000000-0000-4000-8000-0000000000b2", "work"),
        )
        .unwrap();
        assert_eq!(r.suggested_key("Work").as_deref(), Some("work-2"));
        assert_eq!(r.suggested_key("仕事"), None);
    }

    #[test]
    fn each_added_space_gets_its_own_profile() {
        let mut r = registry();
        r.add_space_with_profile(
            ProfileId::new("00000000-0000-4000-8000-0000000000a2"),
            space("00000000-0000-4000-8000-0000000000b2", "work"),
        )
        .unwrap();
        assert_eq!(r.profiles().len(), 2);
        assert_eq!(
            r.profile_of(&SpaceId::new("00000000-0000-4000-8000-0000000000b2")),
            Some(&ProfileId::new("00000000-0000-4000-8000-0000000000a2"))
        );
        assert_eq!(
            r.by_key("work").map(|s| &s.id),
            Some(&SpaceId::new("00000000-0000-4000-8000-0000000000b2"))
        );
        assert_eq!(
            r.add_space_with_profile(
                ProfileId::new("00000000-0000-4000-8000-0000000000a3"),
                space("00000000-0000-4000-8000-0000000000b3", "work")
            ),
            Err(KeyError::Taken)
        );
        assert_eq!(
            r.add_space_with_profile(
                ProfileId::new("00000000-0000-4000-8000-0000000000a3"),
                space("00000000-0000-4000-8000-0000000000b3", "Work")
            ),
            Err(KeyError::Invalid)
        );
        assert_eq!(r.profiles().len(), 2);
    }

    #[test]
    fn spaces_can_share_a_profile() {
        let mut r = registry();
        let shared = ProfileId::new("00000000-0000-4000-8000-0000000000a1");
        let work = SpaceId::new("00000000-0000-4000-8000-0000000000b2");
        assert_eq!(
            r.add_space(Space {
                profile: shared.clone(),
                ..space(work.as_str(), "work")
            }),
            Ok(true)
        );
        assert_eq!(r.profiles().len(), 1);
        assert_eq!(r.profile_of(&work), Some(&shared));
        assert_eq!(r.spaces_of(&shared).count(), 2);
        assert!(!r.is_last_of_profile(&work));
        assert_eq!(
            r.add_space(Space {
                profile: ProfileId::new("00000000-0000-4000-8000-0000000000a9"),
                ..space("00000000-0000-4000-8000-0000000000b3", "other")
            }),
            Ok(false)
        );
        assert_eq!(
            r.add_space(Space {
                profile: shared.clone(),
                ..space("00000000-0000-4000-8000-0000000000b3", "work")
            }),
            Err(KeyError::Taken)
        );
        assert_eq!(r.spaces().len(), 2);
        assert_eq!(Registry::from_json(&r.to_json()), Some(r.clone()));

        let removed = r.remove_space(&work).unwrap();
        assert_eq!(removed.profile, None);
        assert!(r.is_last_of_profile(&SpaceId::new("00000000-0000-4000-8000-0000000000b1")));
        assert_eq!(r.profiles().len(), 1);
    }

    #[test]
    fn updating_keeps_the_profile_and_checks_the_key() {
        let mut r = registry();
        r.add_space_with_profile(
            ProfileId::new("00000000-0000-4000-8000-0000000000a2"),
            space("00000000-0000-4000-8000-0000000000b2", "work"),
        )
        .unwrap();
        let renamed = Space {
            name: "Job".into(),
            ..space("00000000-0000-4000-8000-0000000000b2", "job")
        };
        assert_eq!(r.update_space(renamed), Ok(true));
        let updated = r
            .space(&SpaceId::new("00000000-0000-4000-8000-0000000000b2"))
            .unwrap();
        assert_eq!(
            (updated.key.as_str(), updated.profile.as_str()),
            ("job", "00000000-0000-4000-8000-0000000000a2")
        );
        assert_eq!(
            r.update_space(space("00000000-0000-4000-8000-0000000000b2", "personal")),
            Err(KeyError::Taken)
        );
        assert_eq!(
            r.update_space(space("00000000-0000-4000-8000-0000000000b2", "job")),
            Ok(true)
        );
        assert_eq!(r.update_space(space("missing", "other")), Ok(false));
    }

    #[test]
    fn removing_a_space_removes_its_profile_but_never_the_last() {
        let mut r = registry();
        assert_eq!(
            r.remove_space(&SpaceId::new("00000000-0000-4000-8000-0000000000b1")),
            None
        );
        r.add_space_with_profile(
            ProfileId::new("00000000-0000-4000-8000-0000000000a2"),
            space("00000000-0000-4000-8000-0000000000b2", "work"),
        )
        .unwrap();
        let removed = r
            .remove_space(&SpaceId::new("00000000-0000-4000-8000-0000000000b1"))
            .unwrap();
        assert_eq!(removed.space.key, "personal");
        assert_eq!(
            removed.profile.map(|p| p.id),
            Some(ProfileId::new("00000000-0000-4000-8000-0000000000a1"))
        );
        assert_eq!(r.profiles().len(), 1);
        assert_eq!(
            r.first_space().id,
            SpaceId::new("00000000-0000-4000-8000-0000000000b2")
        );
        assert_eq!(r.remove_space(&SpaceId::new("missing")), None);
    }

    #[test]
    fn saved_registries_round_trip() {
        let mut r = registry();
        r.add_space_with_profile(
            ProfileId::new("00000000-0000-4000-8000-0000000000a2"),
            space("00000000-0000-4000-8000-0000000000b2", "work"),
        )
        .unwrap();
        assert_eq!(Registry::from_json(&r.to_json()), Some(r));
    }

    #[test]
    fn inconsistent_saved_registries_are_rejected() {
        let r = registry();
        let json = r.to_json();
        assert_eq!(
            Registry::from_json(&json.replace("\"version\":1", "\"version\":2")),
            None
        );
        assert_eq!(
            Registry::from_json(&json.replace(
                "\"profile\":\"00000000-0000-4000-8000-0000000000a1\"",
                "\"profile\":\"00000000-0000-4000-8000-0000000000a9\""
            )),
            None
        );
        assert_eq!(
            Registry::from_json(&json.replace("\"key\":\"personal\"", "\"key\":\"Bad\"")),
            None
        );
        assert_eq!(Registry::from_json("{}"), None);
        let empty = r#"{"version":1,"profiles":[],"spaces":[]}"#;
        assert_eq!(Registry::from_json(empty), None);
        let orphan = json.replace(
            r#""profiles":[{"id":"00000000-0000-4000-8000-0000000000a1"}]"#,
            r#""profiles":[{"id":"00000000-0000-4000-8000-0000000000a1"},{"id":"00000000-0000-4000-8000-0000000000a9"}]"#,
        );
        assert_eq!(Registry::from_json(&orphan), None);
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
            let changed = json.replace("00000000-0000-4000-8000-0000000000a1", bad);
            assert_eq!(Registry::from_json(&changed), None, "profile id {bad:?}");
            let changed = json.replace("00000000-0000-4000-8000-0000000000b1", bad);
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
        let space = Scope::Space(SpaceId::new("00000000-0000-4000-8000-0000000000b1"));
        assert_eq!(
            space.space(),
            Some(&SpaceId::new("00000000-0000-4000-8000-0000000000b1"))
        );
        assert!(Scope::Private.is_private());
        assert_eq!(DataScope::Private.profile(), None);
    }
}
