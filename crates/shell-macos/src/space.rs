// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Profiles and spaces (see `noctis_core::spaces`), registered in `registry.json`. Deleting a
//! profile's last space deletes the profile.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSColor;
use objc2_foundation::{NSArray, NSListFormatter, NSString, NSUUID};

pub(crate) use noctis_core::space_nav::Direction;
use noctis_core::spaces::Registry;
pub(crate) use noctis_core::spaces::{
    ConnectNameError, DataScope, Profile, ProfileId, RegistryError, Removed, RemovedProfile, Scope,
    SidebarMode, Space, SpaceColor, SpaceId, is_valid_key,
};
use noctis_storage::data_dir::{self, DataDir};

/// Keys of the profile and space created when there is none.
const INITIAL_PROFILE_KEY: &str = "personal";
const INITIAL_SPACE_KEY: &str = "main";

/// Under the temp folder, so the temporary profile never writes to the user's home.
const TEMPORARY_WORK_HOME: &str = "noctis-spaces";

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

/// Every space's `profile/space` keys, in display order.
pub(crate) fn connect_names() -> Vec<String> {
    with_registry(|r| {
        r.spaces()
            .iter()
            .filter_map(|s| r.connect_name(&s.id))
            .collect()
    })
}

/// The space a `NOCTIS_CONNECT_SPACE` value (`profile/space` keys) names.
pub(crate) fn by_connect_name(value: &str) -> Result<Space, ConnectNameError> {
    with_registry(|r| r.by_connect_name(value).cloned())
}

/// The folder whose `.noctis` holds the working folders: the home folder, or a temporary folder
/// for a temporary profile.
fn working_home() -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        Some(std::env::temp_dir().join(TEMPORARY_WORK_HOME))
    } else {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

/// The space's working folder (`~/.noctis/<profile key>/<space key>`), which may not exist yet.
pub(crate) fn working_folder(space: &SpaceId) -> Option<PathBuf> {
    let home = working_home()?;
    with_registry(|r| r.working_folder(&home, space))
}

/// The working folder `space` would have with `key`.
pub(crate) fn working_folder_with_key(space: &SpaceId, key: &str) -> Option<PathBuf> {
    let home = working_home()?;
    with_registry(|r| {
        let profile = r.profile(r.profile_of(space)?)?;
        Some(noctis_core::working_folder::path(&home, &profile.key, key))
    })
}

/// The folder holding the working folders of `profile`'s spaces, with `key` (its own by default).
pub(crate) fn profile_folder(profile: &ProfileId, key: Option<&str>) -> Option<PathBuf> {
    let home = working_home()?;
    with_registry(|r| {
        let key = key.map_or_else(
            || r.profile(profile).map(|p| p.key.clone()),
            |k| Some(k.to_owned()),
        )?;
        Some(noctis_core::working_folder::profile_path(&home, &key))
    })
}

/// The folder a profile with `key` would hold its spaces' working folders in.
pub(crate) fn profile_folder_with_key(key: &str) -> Option<PathBuf> {
    Some(noctis_core::working_folder::profile_path(
        &working_home()?,
        key,
    ))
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

pub(crate) fn all_profiles() -> Vec<Profile> {
    with_registry(|r| r.profiles().to_vec())
}

pub(crate) fn profile(id: &ProfileId) -> Option<Profile> {
    with_registry(|r| r.profile(id).cloned())
}

/// Whether profiles are shown at all: only the Space menu and the New Space sheet mention them
/// while there is one.
pub(crate) fn has_several_profiles() -> bool {
    with_registry(|r| r.profiles().len() > 1)
}

/// A profile's name, or an empty string if it is gone.
pub(crate) fn profile_name(id: &ProfileId) -> String {
    profile(id).map_or_default(|p| p.name)
}

/// How a space is named where spaces of every profile are listed: with its profile's name while
/// there are several, as names can repeat across profiles.
pub(crate) fn space_label(space: &Space) -> String {
    if has_several_profiles() {
        tr!(
            "spaces-space-in-profile",
            space = space.name.as_str(),
            profile = profile_name(&space.profile)
        )
    } else {
        space.name.clone()
    }
}

/// [`space_label`] of the space `id`; `None` if it is gone.
pub(crate) fn label_of(id: &SpaceId) -> Option<String> {
    get(id).map(|space| space_label(&space))
}

/// The profile whose site data, history and so on the space uses.
pub(crate) fn profile_of(space: &SpaceId) -> Option<ProfileId> {
    with_registry(|r| r.profile_of(space).cloned())
}

/// Fallback when a tab's space is unknown.
pub(crate) fn first_id() -> SpaceId {
    with_registry(|r| r.first_space().id.clone())
}

/// The profile a new space goes into.
pub(crate) enum NewSpaceProfile {
    Existing(ProfileId),
    New { name: String, key: String },
}

/// Adds a space to an existing profile or with a new one.
pub(crate) fn add(
    profile: NewSpaceProfile,
    name: &str,
    key: &str,
    symbol: &str,
    color: SpaceColor,
) -> Result<Space, RegistryError> {
    let mut space = Space {
        id: SpaceId::new(new_id()),
        profile: ProfileId::new(new_id()),
        name: name.to_owned(),
        key: key.to_owned(),
        symbol: symbol.to_owned(),
        color,
    };
    with_registry(|r| {
        match profile {
            NewSpaceProfile::Existing(profile) => {
                space.profile = profile;
                r.add_space(space.clone())?;
            }
            NewSpaceProfile::New { name, key } => {
                let profile = Profile {
                    id: space.profile.clone(),
                    name,
                    key,
                    sidebar: SidebarMode::default(),
                };
                r.add_space_with_profile(profile, space.clone())?;
            }
        }
        log_save_error(save(r));
        Ok(space)
    })
}

/// Whether deleting `space` also deletes its profile and the profile's site data.
pub(crate) fn is_last_of_profile(space: &SpaceId) -> bool {
    with_registry(|r| r.is_last_of_profile(space))
}

/// Names as a list in the display language ("Work, Home and Personal").
pub(crate) fn list_text(names: &[String]) -> String {
    let names: Vec<Retained<NSString>> = names.iter().map(|n| NSString::from_str(n)).collect();
    let formatter = NSListFormatter::new();
    formatter.setLocale(Some(&crate::library::ui_locale()));
    let items = NSArray::from_retained_slice(&names);
    // SAFETY: Viewing an array of strings as an array of objects only widens the element type; the
    // formatter formats strings as themselves.
    unsafe { formatter.stringFromItems(items.cast_unchecked::<AnyObject>()) }
        .map_or_default(|s| s.to_string())
}

/// Each profile's name with a space that uses its data: `preferred` if it is in that profile,
/// else the profile's first space. For choosing where history and bookmarks go.
pub(crate) fn profile_targets(preferred: Option<&SpaceId>) -> Vec<(String, SpaceId)> {
    with_registry(|r| {
        r.profiles()
            .iter()
            .filter_map(|profile| {
                let space = preferred
                    .filter(|id| r.profile_of(id) == Some(&profile.id))
                    .or_else(|| r.spaces_of(&profile.id).next().map(|s| &s.id))?;
                Some((profile.name.clone(), space.clone()))
            })
            .collect()
    })
}

/// The spaces sharing `profile`, in display order.
pub(crate) fn spaces_of(profile: &ProfileId) -> Vec<Space> {
    with_registry(|r| r.spaces_of(profile).cloned().collect())
}

/// Whether a space of `profile` other than `except` uses `key`; never for a new profile (`None`).
pub(crate) fn key_taken(profile: Option<&ProfileId>, key: &str, except: Option<&SpaceId>) -> bool {
    profile.is_some_and(|profile| with_registry(|r| r.space_key_taken(profile, key, except)))
}

/// A valid key derived from a space name, unused in `profile`; `None` if the name has letters
/// outside ASCII (such as Japanese) or no letters or digits.
pub(crate) fn suggested_key(profile: Option<&ProfileId>, name: &str) -> Option<String> {
    with_registry(|r| r.suggested_space_key(profile, name))
}

/// Whether a profile other than `except` uses `key`.
pub(crate) fn profile_key_taken(key: &str, except: Option<&ProfileId>) -> bool {
    with_registry(|r| r.profile_key_taken(key, except))
}

/// As [`suggested_key`], for a profile name.
pub(crate) fn suggested_profile_key(name: &str) -> Option<String> {
    with_registry(|r| r.suggested_profile_key(name))
}

/// Renames a profile (its key changes through `user_profile`).
pub(crate) fn rename_profile(profile: &ProfileId, name: &str) -> Result<(), RegistryError> {
    with_registry(|r| {
        r.rename_profile(profile, name)?;
        log_save_error(save(r));
        Ok(())
    })
}

/// Removes a profile and its spaces. Refuses to remove the last profile.
pub(crate) fn remove_profile(profile: &ProfileId) -> Option<RemovedProfile> {
    with_registry(|r| {
        let removed = r.remove_profile(profile)?;
        log_save_error(save(r));
        Some(removed)
    })
}

/// Saves changes to a space's name, icon and color (keys change through `user_profile`).
pub(crate) fn update(space: &Space) -> Result<(), RegistryError> {
    with_registry(|r| {
        r.update_space(space.clone())?;
        log_save_error(save(r));
        Ok(())
    })
}

/// Why a key change was not saved.
#[derive(Debug)]
pub(crate) enum KeyChangeError {
    Registry(RegistryError),
    Save(String),
}

/// Sets a space's key and saves; on a failed save the key is set back.
pub(crate) fn set_space_key(space: &SpaceId, key: &str) -> Result<(), KeyChangeError> {
    with_registry(|r| {
        let before = r.clone();
        r.set_space_key(space, key)
            .map_err(KeyChangeError::Registry)?;
        save(r).map_err(|error| {
            *r = before;
            KeyChangeError::Save(error)
        })
    })
}

/// Sets a profile's key and saves; on a failed save the key is set back.
pub(crate) fn set_profile_key(profile: &ProfileId, key: &str) -> Result<(), KeyChangeError> {
    with_registry(|r| {
        let before = r.clone();
        r.set_profile_key(profile, key)
            .map_err(KeyChangeError::Registry)?;
        save(r).map_err(|error| {
            *r = before;
            KeyChangeError::Save(error)
        })
    })
}

/// Checks a key a space could take, without changing anything.
pub(crate) fn check_space_key(space: &SpaceId, key: &str) -> Result<(), RegistryError> {
    with_registry(|r| {
        let profile = r
            .profile_of(space)
            .ok_or(RegistryError::UnknownSpace)?
            .clone();
        r.check_space_key(&profile, key, Some(space))
    })
}

/// Checks a key a profile could take, without changing anything.
pub(crate) fn check_profile_key(profile: &ProfileId, key: &str) -> Result<(), RegistryError> {
    with_registry(|r| {
        r.profile(profile).ok_or(RegistryError::UnknownProfile)?;
        r.check_profile_key(key, Some(profile))
    })
}

/// How the sidebar lists the spaces of `space`'s profile.
pub(crate) fn sidebar_mode(space: &SpaceId) -> SidebarMode {
    with_registry(|r| {
        r.profile_of(space)
            .and_then(|p| r.profile(p))
            .map_or_default(|p| p.sidebar)
    })
}

pub(crate) fn set_sidebar_mode(profile: &ProfileId, mode: SidebarMode) {
    with_registry(|r| {
        if r.set_sidebar_mode(profile, mode).is_ok() {
            log_save_error(save(r));
        }
    });
}

/// See [`noctis_core::space_nav::shown_spaces`].
pub(crate) fn shown_spaces(current: &SpaceId) -> Vec<SpaceId> {
    with_registry(|r| noctis_core::space_nav::shown_spaces(r, current))
}

/// Whether `space`'s profile has more than one space.
pub(crate) fn can_show_all(space: &SpaceId) -> bool {
    with_registry(|r| noctis_core::space_nav::can_show_all(r, space))
}

/// See [`noctis_core::space_nav::strip_entries`].
pub(crate) fn strip_entries() -> Vec<noctis_core::space_nav::StripEntry> {
    with_registry(|r| noctis_core::space_nav::strip_entries(r))
}

/// See [`noctis_core::space_nav::space_in_profile`].
pub(crate) fn space_in_profile(profile: &ProfileId, recent: &[SpaceId]) -> Option<SpaceId> {
    with_registry(|r| noctis_core::space_nav::space_in_profile(r, profile, recent))
}

/// See [`noctis_core::space_nav::step`].
pub(crate) fn step(current: &SpaceId, direction: Direction, recent: &[SpaceId]) -> Option<SpaceId> {
    with_registry(|r| noctis_core::space_nav::step(r, current, direction, recent))
}

/// See [`noctis_core::space_nav::after_removal`]; call before removing.
pub(crate) fn after_removal(
    current: &SpaceId,
    removed: &[SpaceId],
    recent: &[SpaceId],
) -> Option<SpaceId> {
    with_registry(|r| noctis_core::space_nav::after_removal(r, current, removed, recent))
}

/// Removes a space, and its profile with it. Refuses to remove the last space.
pub(crate) fn remove(id: &SpaceId) -> Option<Removed> {
    with_registry(|r| {
        let removed = r.remove_space(id)?;
        log_save_error(save(r));
        Some(removed)
    })
}

fn initial() -> Registry {
    let profile = Profile {
        id: ProfileId::new(new_id()),
        name: tr!("spaces-personal"),
        key: INITIAL_PROFILE_KEY.to_owned(),
        sidebar: SidebarMode::default(),
    };
    Registry::new(
        profile.clone(),
        Space {
            id: SpaceId::new(new_id()),
            profile: profile.id,
            name: tr!("spaces-main"),
            key: INITIAL_SPACE_KEY.to_owned(),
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
    log_save_error(save(&registry));
    registry
}

/// Keeps the saved file that could not be read by not saving for the rest of the run.
fn unsaved_initial() -> Registry {
    SAVING_BLOCKED.with(|blocked| blocked.set(true));
    initial()
}

/// Writes `registry.json`; nothing to write for a temporary profile.
fn save(registry: &Registry) -> Result<(), String> {
    if SAVING_BLOCKED.with(Cell::get) {
        return Err("the saved spaces could not be read, so they are not overwritten".to_owned());
    }
    let Some(data) = crate::profile::data_dir() else {
        return Ok(());
    };
    data_dir::write_atomic(&data.registry(), registry.to_json().as_bytes())
        .map_err(|error| error.to_string())
}

fn log_save_error(result: Result<(), String>) {
    if let Err(error) = result {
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
