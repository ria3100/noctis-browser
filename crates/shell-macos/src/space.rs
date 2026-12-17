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
    /// SF Symbol name.
    pub(crate) symbol: String,
    pub(crate) color: SpaceColor,
}

impl Space {
    fn personal() -> Space {
        Space {
            id: PERSONAL_ID.to_owned(),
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

pub(crate) fn add(name: &str, symbol: &str, color: SpaceColor) -> Space {
    let space = Space {
        id: NSUUID::UUID().UUIDString().to_string(),
        name: name.to_owned(),
        symbol: symbol.to_owned(),
        color,
    };
    with_spaces(|spaces| {
        spaces.push(space.clone());
        save(spaces);
    });
    space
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
    let spaces: Vec<Space> =
        saved.map_or_default(|array| array.iter().filter_map(|item| decode(&item)).collect());
    if migrated && !spaces.is_empty() {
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
        NSString::from_str("symbol"),
        NSString::from_str("color"),
    ];
    let values = [
        NSString::from_str(&space.id),
        NSString::from_str(&space.name),
        NSString::from_str(&space.symbol),
        NSString::from_str(space.color.key()),
    ];
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    NSDictionary::from_retained_objects(&key_refs, &values)
}

fn decode(item: &AnyObject) -> Option<Space> {
    let dictionary = item.downcast_ref::<NSDictionary>()?;
    let text = |key: &str| {
        dictionary
            .objectForKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|value| value.to_string())
    };
    Some(Space {
        id: text("id")?,
        name: text("name").unwrap_or_default(),
        symbol: text("symbol").unwrap_or_else(|| "person".to_owned()),
        color: text("color")
            .and_then(|key| SpaceColor::from_key(&key))
            .unwrap_or(SpaceColor::Blue),
    })
}
