// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Profiles and spaces (see `noctis_core::spaces`), registered in `registry.json`. Deleting a
//! profile's last space deletes the profile.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use objc2_foundation::{NSArray, NSListFormatter, NSString, NSUUID};

use noctis_core::spaces::Registry;
pub(crate) use noctis_core::spaces::{
    DataScope, KeyError, ProfileId, Removed, Scope, Space, SpaceColor, SpaceId, is_valid_key,
};
use noctis_storage::data_dir::{self, DataDir};

/// Key of the space created when there is none.
const INITIAL_KEY: &str = "personal";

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

/// How a [`SpaceColor`] is shown.
pub(crate) trait ColorStyle {
    fn title(self) -> String;
    /// System colors, which adapt to dark mode and contrast settings.
    fn color(self) -> Retained<NSColor>;
}

impl ColorStyle for SpaceColor {
    fn title(self) -> String {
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

    fn color(self) -> Retained<NSColor> {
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

thread_local! {
    /// Loaded lazily from `registry.json`.
    static REGISTRY: RefCell<Option<Registry>> = const { RefCell::new(None) };
    /// Set when the saved registry could be neither read nor set aside: the fresh one used instead
    /// is not saved over it while Noctis runs.
    static SAVING_BLOCKED: Cell<bool> = const { Cell::new(false) };
}

/// Main thread only: another thread would load its own copy.
fn with_registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    debug_assert!(
        objc2::MainThreadMarker::new().is_some(),
        "the registry is used off the main thread"
    );
    REGISTRY.with(|cell| {
        let mut cell = cell.borrow_mut();
        f(cell.get_or_insert_with(load))
    })
}

fn new_id() -> String {
    NSUUID::UUID().UUIDString().to_string()
}

/// In display order; never empty.
pub(crate) fn all() -> Vec<Space> {
    with_registry(|r| r.spaces().to_vec())
}

pub(crate) fn get(id: &SpaceId) -> Option<Space> {
    with_registry(|r| r.space(id).cloned())
}

pub(crate) fn by_key(key: &str) -> Option<Space> {
    with_registry(|r| r.by_key(key).cloned())
}

pub(crate) fn has_profile(id: &ProfileId) -> bool {
    with_registry(|r| r.profile(id).is_some())
}

pub(crate) fn has_space(id: &SpaceId) -> bool {
    with_registry(|r| r.space(id).is_some())
}

/// Every profile, in display order.
pub(crate) fn profiles() -> Vec<ProfileId> {
    with_registry(|r| r.profiles().iter().map(|p| p.id.clone()).collect())
}

/// The profile whose site data, history and so on the space uses.
pub(crate) fn profile_of(space: &SpaceId) -> Option<ProfileId> {
    with_registry(|r| r.profile_of(space).cloned())
}

/// Fallback when a tab's space is unknown.
pub(crate) fn first_id() -> SpaceId {
    with_registry(|r| r.first_space().id.clone())
}

/// Adds a space to `profile`, or with a new profile of its own when `None` (or when `profile` no
/// longer exists).
pub(crate) fn add(
    profile: Option<&ProfileId>,
    name: &str,
    key: &str,
    symbol: &str,
    color: SpaceColor,
) -> Result<Space, KeyError> {
    let mut space = Space {
        id: SpaceId::new(new_id()),
        profile: ProfileId::new(new_id()),
        name: name.to_owned(),
        key: key.to_owned(),
        symbol: symbol.to_owned(),
        color,
    };
    with_registry(|r| {
        let shared = match profile {
            Some(profile) => {
                space.profile = profile.clone();
                r.add_space(space.clone())?
            }
            None => false,
        };
        if !shared {
            space.profile = ProfileId::new(new_id());
            r.add_space_with_profile(space.profile.clone(), space.clone())?;
        }
        save(r);
        Ok(space)
    })
}

/// Whether deleting `space` also deletes its profile and the profile's site data.
pub(crate) fn is_last_of_profile(space: &SpaceId) -> bool {
    with_registry(|r| r.is_last_of_profile(space))
}

/// How a profile is named until profiles have names: its spaces' names as a localized list
/// ("Work and Personal").
pub(crate) fn profile_title(profile: &ProfileId) -> String {
    let names: Vec<Retained<NSString>> = spaces_of(profile)
        .iter()
        .map(|s| NSString::from_str(&s.name))
        .collect();
    NSListFormatter::localizedStringByJoiningStrings(&NSArray::from_retained_slice(&names))
        .to_string()
}

/// The spaces sharing `profile`, in display order.
pub(crate) fn spaces_of(profile: &ProfileId) -> Vec<Space> {
    with_registry(|r| r.spaces_of(profile).cloned().collect())
}

/// Whether a space other than `except` uses `key`.
pub(crate) fn key_taken(key: &str, except: Option<&SpaceId>) -> bool {
    with_registry(|r| r.key_taken(key, except))
}

/// A valid, unused key derived from a space name; `None` if the name has letters outside ASCII
/// (such as Japanese) or no letters or digits.
pub(crate) fn suggested_key(name: &str) -> Option<String> {
    with_registry(|r| r.suggested_key(name))
}

/// Saves changes to a space's name, key, icon and color.
pub(crate) fn update(space: &Space) -> Result<(), KeyError> {
    with_registry(|r| {
        if r.update_space(space.clone())? {
            save(r);
        }
        Ok(())
    })
}

/// The first space other than `id`; `None` if `id` is the only one.
pub(crate) fn other_than(id: &SpaceId) -> Option<SpaceId> {
    with_registry(|r| {
        r.spaces()
            .iter()
            .find(|s| s.id != *id)
            .map(|s| s.id.clone())
    })
}

/// Removes a space, and its profile with it. Refuses to remove the last space.
pub(crate) fn remove(id: &SpaceId) -> Option<Removed> {
    with_registry(|r| {
        let removed = r.remove_space(id)?;
        save(r);
        Some(removed)
    })
}

fn initial() -> Registry {
    Registry::new(
        ProfileId::new(new_id()),
        Space {
            id: SpaceId::new(new_id()),
            profile: ProfileId::new(""),
            name: tr!("spaces-personal"),
            key: INITIAL_KEY.to_owned(),
            symbol: "person".to_owned(),
            color: SpaceColor::Blue,
        },
    )
}

/// An unreadable `registry.json` (e.g. from a newer build) is renamed aside first, so starting
/// over does not lose it.
fn load() -> Registry {
    let Some(path) = crate::profile::data_dir().map(DataDir::registry) else {
        return initial();
    };
    match data_dir::read(&path) {
        Ok(Some(text)) => {
            if let Some(registry) = Registry::from_json(&text) {
                return registry;
            }
            match data_dir::set_aside(&path, crate::library::now()) {
                Ok(aside) => eprintln!(
                    "noctis: could not read the spaces; kept them as {}",
                    aside.display()
                ),
                Err(error) => {
                    eprintln!("noctis: could not read or set aside the spaces: {error}");
                    return unsaved_initial();
                }
            }
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("noctis: could not read the spaces: {error}");
            return unsaved_initial();
        }
    }
    let registry = initial();
    save(&registry);
    registry
}

/// Keeps the saved file that could not be read by not saving for the rest of the run.
fn unsaved_initial() -> Registry {
    SAVING_BLOCKED.with(|blocked| blocked.set(true));
    initial()
}

fn save(registry: &Registry) {
    if SAVING_BLOCKED.with(Cell::get) {
        return;
    }
    let Some(data) = crate::profile::data_dir() else {
        return;
    };
    if let Err(error) = data_dir::write_atomic(&data.registry(), registry.to_json().as_bytes()) {
        eprintln!("noctis: could not save the spaces: {error}");
    }
}

/// The data a tab in `scope` uses; `None` once its space is deleted, so nothing is written to
/// another profile.
pub(crate) fn data_scope(scope: &Scope) -> Option<DataScope> {
    match scope {
        Scope::Space(space) => profile_of(space).map(DataScope::Profile),
        Scope::Private => Some(DataScope::Private),
    }
}

/// Where a tab opened for `scope`'s data goes: `preferred` if it uses that profile, else the
/// profile's first space.
pub(crate) fn scope_for_data(scope: &DataScope, preferred: Option<&SpaceId>) -> Option<Scope> {
    match scope {
        DataScope::Private => Some(Scope::Private),
        DataScope::Profile(profile) => with_registry(|r| {
            let space = preferred
                .filter(|id| r.profile_of(id) == Some(profile))
                .cloned()
                .or_else(|| {
                    r.spaces()
                        .iter()
                        .find(|s| s.profile == *profile)
                        .map(|s| s.id.clone())
                })?;
            Some(Scope::Space(space))
        }),
    }
}
