// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Spaces: tabs, site data (cookies etc.), history and bookmarks are separated per space.
//!
//! The list is stored in NSUserDefaults. The built-in "Personal" space uses the default data
//! store and history.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSColor;
use objc2_foundation::{NSArray, NSDictionary, NSString, NSUUID, NSUserDefaults};

const DEFAULTS_SPACES: &str = "Spaces";

const MAX_KEY_LENGTH: usize = 64;

/// Legacy key, read only for migration: moved to `DEFAULTS_SPACES` and then removed.
const LEGACY_DEFAULTS_SPACES: &str = "Workspaces";

/// The built-in space, which uses the default data store and history.
pub(crate) const PERSONAL_ID: &str = "personal";

/// Selectable icons (SF Symbol names).
pub(crate) const SYMBOLS: &[&str] = &[
    "person",
    "briefcase",
    "house",
    "book",
    "graduationcap",
    "hammer",
    "paintbrush",
    "flask",
    "cart",
    "airplane",
    "gamecontroller",
    "music.note",
    "heart",
    "star",
];

/// Menu title and VoiceOver description of one of [`SYMBOLS`].
pub(crate) fn symbol_description(symbol: &str) -> String {
    match symbol {
        "briefcase" => tr!("spaces-icon-briefcase"),
        "house" => tr!("spaces-icon-house"),
        "book" => tr!("spaces-icon-book"),
        "graduationcap" => tr!("spaces-icon-graduationcap"),
        "hammer" => tr!("spaces-icon-hammer"),
        "paintbrush" => tr!("spaces-icon-paintbrush"),
        "flask" => tr!("spaces-icon-flask"),
        "cart" => tr!("spaces-icon-cart"),
        "airplane" => tr!("spaces-icon-airplane"),
        "gamecontroller" => tr!("spaces-icon-gamecontroller"),
        "music.note" => tr!("spaces-icon-music-note"),
        "heart" => tr!("spaces-icon-heart"),
        "star" => tr!("spaces-icon-star"),
        _ => tr!("spaces-icon-person"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpaceColor {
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
    pub(crate) const ALL: [SpaceColor; 9] = [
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

    fn key(self) -> &'static str {
        match self {
            SpaceColor::Blue => "blue",
            SpaceColor::Purple => "purple",
            SpaceColor::Pink => "pink",
            SpaceColor::Red => "red",
            SpaceColor::Orange => "orange",
            SpaceColor::Yellow => "yellow",
            SpaceColor::Green => "green",
            SpaceColor::Teal => "teal",
            SpaceColor::Gray => "gray",
        }
    }

    fn from_key(key: &str) -> Option<SpaceColor> {
        Self::ALL.into_iter().find(|color| color.key() == key)
    }

    pub(crate) fn title(self) -> String {
        match self {
            SpaceColor::Blue => tr!("spaces-color-blue"),
            SpaceColor::Purple => tr!("spaces-color-purple"),
            SpaceColor::Pink => tr!("spaces-color-pink"),
            SpaceColor::Red => tr!("spaces-color-red"),
            SpaceColor::Orange => tr!("spaces-color-orange"),
            SpaceColor::Yellow => tr!("spaces-color-yellow"),
            SpaceColor::Green => tr!("spaces-color-green"),
            SpaceColor::Teal => tr!("spaces-color-teal"),
            SpaceColor::Gray => tr!("spaces-color-gray"),
        }
    }

    /// System colors, which adapt to dark mode and contrast settings.
    pub(crate) fn color(self) -> Retained<NSColor> {
        match self {
            SpaceColor::Blue => NSColor::systemBlueColor(),
            SpaceColor::Purple => NSColor::systemPurpleColor(),
            SpaceColor::Pink => NSColor::systemPinkColor(),
            SpaceColor::Red => NSColor::systemRedColor(),
            SpaceColor::Orange => NSColor::systemOrangeColor(),
            SpaceColor::Yellow => NSColor::systemYellowColor(),
            SpaceColor::Green => NSColor::systemGreenColor(),
            SpaceColor::Teal => NSColor::systemTealColor(),
            SpaceColor::Gray => NSColor::systemGrayColor(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Space {
    /// UUID except for Personal; also used to locate the space's site data store.
    pub(crate) id: String,
    pub(crate) name: String,
    /// Chosen by the user: the working folder name (`~/noctis/<key>`) and the value of
    /// `NOCTIS_SPACE` for external agents. Unique among spaces.
    pub(crate) key: String,
    /// SF Symbol name.
    pub(crate) symbol: String,
    pub(crate) color: SpaceColor,
}

impl Space {
    fn personal() -> Space {
        Space {
            id: PERSONAL_ID.to_owned(),
            key: PERSONAL_ID.to_owned(),
            name: tr!("spaces-personal"),
            symbol: "person".to_owned(),
            color: SpaceColor::Blue,
        }
    }
}

thread_local! {
    /// Loaded lazily from NSUserDefaults.
    static SPACES: RefCell<Option<Vec<Space>>> = const { RefCell::new(None) };
}

fn with_spaces<R>(f: impl FnOnce(&mut Vec<Space>) -> R) -> R {
    SPACES.with(|cell| {
        let mut cell = cell.borrow_mut();
        f(cell.get_or_insert_with(load))
    })
}

/// In display order; never empty.
pub(crate) fn all() -> Vec<Space> {
    with_spaces(|spaces| spaces.clone())
}

pub(crate) fn get(id: &str) -> Option<Space> {
    with_spaces(|spaces| spaces.iter().find(|w| w.id == id).cloned())
}

/// Fallback when a tab's space is unknown.
pub(crate) fn first_id() -> String {
    with_spaces(|spaces| {
        spaces
            .first()
            .map_or_else(|| PERSONAL_ID.to_owned(), |w| w.id.clone())
    })
}

pub(crate) fn add(name: &str, key: &str, symbol: &str, color: SpaceColor) -> Space {
    let space = Space {
        id: NSUUID::UUID().UUIDString().to_string(),
        name: name.to_owned(),
        key: key.to_owned(),
        symbol: symbol.to_owned(),
        color,
    };
    with_spaces(|spaces| {
        spaces.push(space.clone());
        save(spaces);
    });
    space
}

pub(crate) fn by_key(key: &str) -> Option<Space> {
    with_spaces(|spaces| spaces.iter().find(|s| s.key == key).cloned())
}

/// Lowercase ASCII letters, digits, `-` and `_`, not starting with `-`.
pub(crate) fn is_valid_key(key: &str) -> bool {
    (1..=MAX_KEY_LENGTH).contains(&key.len())
        && !key.starts_with('-')
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Whether a space other than `except` uses `key`.
pub(crate) fn key_taken(key: &str, except: Option<&str>) -> bool {
    with_spaces(|spaces| {
        spaces
            .iter()
            .any(|s| s.key == key && Some(s.id.as_str()) != except)
    })
}

/// A valid, unused key derived from a space name; `None` if the name has letters outside ASCII
/// (such as Japanese) or no letters or digits.
pub(crate) fn suggested_key(name: &str) -> Option<String> {
    let base = key_from_name(name)?;
    let mut key = base.clone();
    let mut number = 2;
    while key_taken(&key, None) {
        key = numbered_key(&base, number);
        number += 1;
    }
    Some(key)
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

/// Key of a space saved before keys existed: its working folder name until then (the name in
/// lower snake case; non-alphanumerics become a single `_`; the ID if nothing is left).
fn legacy_key(id: &str, name: &str) -> String {
    let mut folder = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            // Also split at word boundaries (the W in MyWork).
            if c.is_uppercase() && previous_lower && !folder.ends_with('_') {
                folder.push('_');
            }
            folder.extend(c.to_lowercase());
            previous_lower = c.is_lowercase() || c.is_numeric();
        } else {
            if !folder.is_empty() && !folder.ends_with('_') {
                folder.push('_');
            }
            previous_lower = false;
        }
    }
    let folder = folder.trim_end_matches('_');
    if folder.is_empty() {
        id.to_lowercase()
    } else {
        folder.to_owned()
    }
}

pub(crate) fn update(space: &Space) {
    with_spaces(|spaces| {
        if let Some(found) = spaces.iter_mut().find(|w| w.id == space.id) {
            *found = space.clone();
            save(spaces);
        }
    });
}

/// Refuses to remove the last space. Returns whether a space was removed.
pub(crate) fn remove(id: &str) -> bool {
    with_spaces(|spaces| {
        if spaces.len() <= 1 {
            return false;
        }
        let before = spaces.len();
        spaces.retain(|w| w.id != id);
        let removed = spaces.len() != before;
        if removed {
            save(spaces);
        }
        removed
    })
}

/// Temporary profiles do not persist the list.
fn is_temporary() -> bool {
    crate::profile::is_temporary()
}

fn load() -> Vec<Space> {
    if is_temporary() {
        return vec![Space::personal()];
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    let legacy = NSString::from_str(LEGACY_DEFAULTS_SPACES);
    let (saved, migrated) = match defaults.arrayForKey(&NSString::from_str(DEFAULTS_SPACES)) {
        Some(array) => (Some(array), false),
        None => (defaults.arrayForKey(&legacy), true),
    };
    let decoded: Vec<(Space, bool)> =
        saved.map_or_default(|array| array.iter().filter_map(|item| decode(&item)).collect());
    let without_key = decoded.iter().any(|(_, has_key)| !has_key);
    let spaces: Vec<Space> = decoded.into_iter().map(|(space, _)| space).collect();
    if (migrated || without_key) && !spaces.is_empty() {
        save(&spaces);
        defaults.removeObjectForKey(&legacy);
    }
    if spaces.is_empty() {
        vec![Space::personal()]
    } else {
        spaces
    }
}

fn save(spaces: &[Space]) {
    if is_temporary() {
        return;
    }
    let items: Vec<Retained<NSDictionary<NSString, NSString>>> =
        spaces.iter().map(encode).collect();
    let array = NSArray::from_retained_slice(&items);
    // SAFETY: An array of NSString-only dictionaries is a valid property list value.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_SPACES));
    }
}

fn encode(space: &Space) -> Retained<NSDictionary<NSString, NSString>> {
    let keys = [
        NSString::from_str("id"),
        NSString::from_str("name"),
        NSString::from_str("key"),
        NSString::from_str("symbol"),
        NSString::from_str("color"),
    ];
    let values = [
        NSString::from_str(&space.id),
        NSString::from_str(&space.name),
        NSString::from_str(&space.key),
        NSString::from_str(&space.symbol),
        NSString::from_str(space.color.key()),
    ];
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    NSDictionary::from_retained_objects(&key_refs, &values)
}

/// The flag tells whether the space had a saved key.
fn decode(item: &AnyObject) -> Option<(Space, bool)> {
    let dictionary = item.downcast_ref::<NSDictionary>()?;
    let text = |key: &str| {
        dictionary
            .objectForKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|value| value.to_string())
    };
    let id = text("id")?;
    let name = text("name").unwrap_or_default();
    let saved_key = text("key");
    let has_key = saved_key.is_some();
    let key = saved_key.unwrap_or_else(|| legacy_key(&id, &name));
    let space = Space {
        id,
        name,
        key,
        symbol: text("symbol").unwrap_or_else(|| "person".to_owned()),
        color: text("color")
            .and_then(|key| SpaceColor::from_key(&key))
            .unwrap_or(SpaceColor::Blue),
    };
    Some((space, has_key))
}

#[cfg(test)]
mod tests {
    use super::{MAX_KEY_LENGTH, is_valid_key, key_from_name, legacy_key, numbered_key};

    #[test]
    fn legacy_keys_are_lower_snake_case() {
        assert_eq!(legacy_key("id", "Personal"), "personal");
        assert_eq!(legacy_key("id", "My Work"), "my_work");
        assert_eq!(legacy_key("id", "MyWork"), "my_work");
        assert_eq!(
            legacy_key("id", "  Side-Project / 2026 "),
            "side_project_2026"
        );
        assert_eq!(legacy_key("id", ".hidden"), "hidden");
        assert_eq!(legacy_key("id", "仕事"), "仕事");
        assert_eq!(legacy_key("ABC-1", "///"), "abc-1");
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
}
