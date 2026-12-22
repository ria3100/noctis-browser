// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Per-site permissions (notifications, camera, microphone, location, agent actions, pop-ups), stored per profile.
//!
//! Stored in NSUserDefaults under `SitePermissions.{profile id}` as `{ "kind origin": allowed }` and
//! `{ "lastUsed origin": unix seconds }`. Kept in memory only for temporary profiles; unused in private windows.

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::sel;
use objc2_foundation::{NSString, NSUserDefaults};
use objc2_web_kit::WKSecurityOrigin;
use serde_json::{Value, json};

use crate::prompts::forwarding_target;
use crate::space::ProfileId;

/// Followed by the profile ID.
/// In the profile's folder.
const FILE: &str = "site-permissions.json";
const FORMAT_VERSION: u32 = 1;

/// NSUserDefaults key prefix, followed by `Permission::key`; true means deny without asking.
const DEFAULTS_DENY_PREFIX: &str = "PermissionDenyByDefault.";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Permission {
    Notifications,
    Camera,
    Microphone,
    Geolocation,
    /// An AI agent operating the site's pages; asked only the first time.
    AgentActions,
    /// Windows opened without a click or key press; never asked, set from the address bar.
    Popups,
    /// Opening the site over `http` in HTTPS-only mode; set from the warning page.
    InsecureHttp,
}

impl Permission {
    pub(crate) const ALL: [Self; 7] = [
        Self::Notifications,
        Self::Camera,
        Self::Microphone,
        Self::Geolocation,
        Self::AgentActions,
        Self::Popups,
        Self::InsecureHttp,
    ];

    pub(crate) fn title(self) -> String {
        match self {
            Self::Notifications => tr!("privacy-permission-notifications"),
            Self::Camera => tr!("privacy-permission-camera"),
            Self::Microphone => tr!("privacy-permission-microphone"),
            Self::Geolocation => tr!("privacy-permission-location"),
            Self::AgentActions => tr!("privacy-permission-agent-actions"),
            Self::Popups => tr!("privacy-permission-popups"),
            Self::InsecureHttp => tr!("privacy-permission-insecure-http"),
        }
    }

    /// Persisted name, also used as the list column identifier.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Notifications => "notifications",
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Geolocation => "geolocation",
            Self::AgentActions => "agent",
            Self::Popups => "popups",
            Self::InsecureHttp => "insecure-http",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }
}

#[derive(Default)]
struct Permissions {
    decisions: HashMap<(Permission, String), bool>,
    last_used: HashMap<String, i64>,
}

thread_local! {
    static CACHE: RefCell<HashMap<ProfileId, Permissions>> = RefCell::new(HashMap::new());
}

/// Permissions that have an app-wide default for sites without their own decision.
pub(crate) const WITH_DEFAULT: [Permission; 4] = [
    Permission::Notifications,
    Permission::Camera,
    Permission::Microphone,
    Permission::Geolocation,
];

/// Whether sites without their own decision are denied `permission` without being asked.
pub(crate) fn deny_by_default(permission: Permission) -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(&format!(
        "{DEFAULTS_DENY_PREFIX}{}",
        permission.key()
    )))
}

pub(crate) fn set_deny_by_default(permission: Permission, deny: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(
        deny,
        &NSString::from_str(&format!("{DEFAULTS_DENY_PREFIX}{}", permission.key())),
    );
}

/// e.g. `https://example.com`, with `:8080` appended for non-default ports.
pub(crate) fn origin_key(origin: &WKSecurityOrigin) -> String {
    let origin = forwarding_target(origin, sel!(host));
    // SAFETY: forwarding_target yields the real WKSecurityOrigin that responds to the getters.
    let (protocol, host, port) = unsafe {
        (
            origin.protocol().to_string(),
            origin.host().to_string(),
            origin.port(),
        )
    };
    if port == 0 {
        format!("{protocol}://{host}")
    } else {
        format!("{protocol}://{host}:{port}")
    }
}

pub(crate) fn get(profile: &ProfileId, permission: Permission, origin: &str) -> Option<bool> {
    with_profile(profile, |permissions| {
        permissions
            .decisions
            .get(&(permission, origin.to_owned()))
            .copied()
    })
}

pub(crate) fn set(profile: &ProfileId, permission: Permission, origin: &str, allowed: bool) {
    with_profile(profile, |permissions| {
        permissions
            .decisions
            .insert((permission, origin.to_owned()), allowed);
    });
    save(profile);
}

/// Marks that the site used a permission now (asked, passed by a saved decision, or posted a notification).
pub(crate) fn touch(profile: &ProfileId, origin: &str) {
    with_profile(profile, |permissions| {
        permissions
            .last_used
            .insert(origin.to_owned(), crate::library::now());
    });
    save(profile);
}

pub(crate) fn last_used(profile: &ProfileId, origin: &str) -> Option<i64> {
    with_profile(profile, |permissions| {
        permissions.last_used.get(origin).copied()
    })
}

pub(crate) fn list(profile: &ProfileId, permission: Permission) -> Vec<(String, bool)> {
    with_profile(profile, |permissions| {
        permissions
            .decisions
            .iter()
            .filter(|((p, _), _)| *p == permission)
            .map(|((_, origin), allowed)| (origin.clone(), *allowed))
            .collect()
    })
}

pub(crate) fn origins(profile: &ProfileId) -> Vec<String> {
    let mut origins: Vec<String> = with_profile(profile, |permissions| {
        permissions
            .decisions
            .keys()
            .map(|(_, origin)| origin.clone())
            .collect()
    });
    origins.sort();
    origins.dedup();
    origins
}

/// Forgets when sites last used a permission since `since` (all of it when `None`), in `profile`
/// or every profile; the decisions stay.
pub(crate) fn clear_last_used(profile: Option<&ProfileId>, since: Option<i64>) {
    for each in crate::space::profiles() {
        if profile.is_some_and(|p| *p != each) {
            continue;
        }
        with_profile(&each, |permissions| {
            permissions
                .last_used
                .retain(|_, used| since.is_some_and(|since| *used < since));
        });
        save(&each);
    }
}

pub(crate) fn forget(profile: &ProfileId, permission: Permission, origin: &str) {
    with_profile(profile, |permissions| {
        permissions
            .decisions
            .remove(&(permission, origin.to_owned()));
        if !permissions.decisions.keys().any(|(_, o)| o == origin) {
            permissions.last_used.remove(origin);
        }
    });
    save(profile);
}

pub(crate) fn forget_origin(profile: &ProfileId, origin: &str) {
    with_profile(profile, |permissions| {
        permissions.decisions.retain(|(_, o), _| o != origin);
        permissions.last_used.remove(origin);
    });
    save(profile);
}

/// Drops the cached permissions of a deleted profile.
pub(crate) fn forget_profile(profile: &ProfileId) {
    CACHE.with(|cache| cache.borrow_mut().remove(profile));
}

fn with_profile<R>(profile: &ProfileId, f: impl FnOnce(&mut Permissions) -> R) -> R {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let permissions = cache
            .entry(profile.clone())
            .or_insert_with(|| load(profile));
        f(permissions)
    })
}

fn load(profile: &ProfileId) -> Permissions {
    let mut permissions = Permissions::default();
    let Some(data) = crate::profile::profile_file(profile, FILE)
        .and_then(|path| crate::profile::read_json(&path, FORMAT_VERSION))
    else {
        return permissions;
    };
    if let Some(decisions) = data["decisions"].as_object() {
        for (key, allowed) in decisions {
            if let Some((kind, origin)) = key.split_once(' ')
                && let Some(permission) = Permission::from_key(kind)
                && let Some(allowed) = allowed.as_bool()
            {
                permissions
                    .decisions
                    .insert((permission, origin.to_owned()), allowed);
            }
        }
    }
    if let Some(last_used) = data["lastUsed"].as_object() {
        for (origin, time) in last_used {
            if let Some(time) = time.as_i64() {
                permissions.last_used.insert(origin.clone(), time);
            }
        }
    }
    permissions
}

fn save(profile: &ProfileId) {
    crate::site_permissions_window::permissions_changed(profile);
    let Some(path) = crate::profile::profile_file(profile, FILE) else {
        return;
    };
    let data = with_profile(profile, |permissions| {
        let decisions: serde_json::Map<String, Value> = permissions
            .decisions
            .iter()
            .map(|((permission, origin), allowed)| {
                (
                    format!("{} {origin}", permission.key()),
                    Value::Bool(*allowed),
                )
            })
            .collect();
        json!({ "decisions": decisions, "lastUsed": permissions.last_used })
    });
    crate::profile::write_json(&path, FORMAT_VERSION, &data);
}
