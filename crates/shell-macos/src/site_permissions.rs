// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Per-site permissions (notifications, camera, microphone, location, pop-ups, insecure http),
//! stored per profile in `site-permissions.json`, and permission for agents to operate a site's
//! pages, stored per space in `agent-permissions.json`. Kept in memory only for temporary
//! profiles; unused in private windows.

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::sel;
use objc2_foundation::NSString;
use objc2_web_kit::WKSecurityOrigin;
use serde_json::{Value, json};

use crate::prompts::forwarding_target;
use crate::space::{ProfileId, SpaceId};

/// In the profile's folder.
const FILE: &str = "site-permissions.json";
/// In the space's folder.
const AGENT_FILE: &str = "agent-permissions.json";
const FORMAT_VERSION: u32 = 1;

/// NSUserDefaults key prefix, followed by `Permission::key`; true means deny without asking.
const DEFAULTS_DENY_PREFIX: &str = "PermissionDenyByDefault.";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Permission {
    Notifications,
    Camera,
    Microphone,
    Geolocation,
    /// An AI agent operating the site's pages; asked only the first time. Kept per space.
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

/// Who a record belongs to: site permissions to a profile, agent permissions to a space.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Holder {
    Profile(ProfileId),
    Space(SpaceId),
}

impl Holder {
    fn path(&self) -> Option<std::path::PathBuf> {
        match self {
            Holder::Profile(profile) => crate::profile::profile_file(profile, FILE),
            Holder::Space(space) => crate::profile::space_file(space, AGENT_FILE),
        }
    }
}

thread_local! {
    static CACHE: RefCell<HashMap<Holder, Permissions>> = RefCell::new(HashMap::new());
}

fn profile_holder(profile: &ProfileId, permission: Permission) -> Holder {
    debug_assert!(
        permission != Permission::AgentActions,
        "agent permissions are kept per space"
    );
    Holder::Profile(profile.clone())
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
    crate::defaults::store().boolForKey(&NSString::from_str(&deny_key(permission)))
}

pub(crate) fn set_deny_by_default(permission: Permission, deny: bool) {
    crate::defaults::store().setBool_forKey(deny, &NSString::from_str(&deny_key(permission)));
}

fn deny_key(permission: Permission) -> String {
    format!("{DEFAULTS_DENY_PREFIX}{}", permission.key())
}

/// How a permission request is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Allow,
    Deny,
    Ask,
}

/// The answer to a request for one or more permissions (camera and microphone together) from
/// the saved decisions, `None` where nothing may be saved (private windows, origins without a
/// host). A saved denial of any wins, all must be allowed to allow, and otherwise the "deny by
/// default" setting answers before the user is asked.
pub(crate) fn answer(saved: Option<&[Option<bool>]>, denied_by_default: bool) -> Answer {
    let saved = saved.unwrap_or_default();
    if saved.contains(&Some(false)) {
        Answer::Deny
    } else if !saved.is_empty() && saved.iter().all(|s| *s == Some(true)) {
        Answer::Allow
    } else if denied_by_default {
        Answer::Deny
    } else {
        Answer::Ask
    }
}

/// Whether decisions for an `origin_key` may be saved and reused: not for origins without a host
/// (opaque origins such as sandboxed pages, which all share one key, and local files).
pub(crate) fn is_rememberable(key: &str) -> bool {
    key.split_once("://")
        .is_some_and(|(_, rest)| !rest.is_empty() && !rest.starts_with(':'))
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
    key_of(&protocol, &host, port)
}

/// WebKit reports 0 for the scheme's default port.
fn key_of(protocol: &str, host: &str, port: isize) -> String {
    if port == 0 {
        format!("{protocol}://{host}")
    } else {
        format!("{protocol}://{host}:{port}")
    }
}

pub(crate) fn get(profile: &ProfileId, permission: Permission, origin: &str) -> Option<bool> {
    recorded(&profile_holder(profile, permission), permission, origin)
}

pub(crate) fn set(profile: &ProfileId, permission: Permission, origin: &str, allowed: bool) {
    record(
        &profile_holder(profile, permission),
        permission,
        origin,
        allowed,
    );
}

/// Marks that the site used a permission now (asked, passed by a saved decision, or posted a notification).
pub(crate) fn touch(profile: &ProfileId, origin: &str) {
    touch_in(&Holder::Profile(profile.clone()), origin);
}

pub(crate) fn last_used(profile: &ProfileId, origin: &str) -> Option<i64> {
    last_used_in(&Holder::Profile(profile.clone()), origin)
}

pub(crate) fn list(profile: &ProfileId, permission: Permission) -> Vec<(String, bool)> {
    with_holder(&profile_holder(profile, permission), |permissions| {
        permissions
            .decisions
            .iter()
            .filter(|((p, _), _)| *p == permission)
            .map(|((_, origin), allowed)| (origin.clone(), *allowed))
            .collect()
    })
}

/// Sites with a site permission record in `profile`.
pub(crate) fn origins(profile: &ProfileId) -> Vec<String> {
    origins_in(&Holder::Profile(profile.clone()))
}

pub(crate) fn forget(profile: &ProfileId, permission: Permission, origin: &str) {
    forget_in(&profile_holder(profile, permission), permission, origin);
}

pub(crate) fn forget_origin(profile: &ProfileId, origin: &str) {
    forget_origin_in(&Holder::Profile(profile.clone()), origin);
}

/// Whether agents in `space` may operate the site's pages; `None` if not decided.
pub(crate) fn agent_allowed(space: &SpaceId, origin: &str) -> Option<bool> {
    recorded(
        &Holder::Space(space.clone()),
        Permission::AgentActions,
        origin,
    )
}

pub(crate) fn set_agent_allowed(space: &SpaceId, origin: &str, allowed: bool) {
    record(
        &Holder::Space(space.clone()),
        Permission::AgentActions,
        origin,
        allowed,
    );
}

pub(crate) fn forget_agent(space: &SpaceId, origin: &str) {
    forget_in(
        &Holder::Space(space.clone()),
        Permission::AgentActions,
        origin,
    );
}

/// Marks that an agent in `space` operated the site now.
pub(crate) fn touch_agent(space: &SpaceId, origin: &str) {
    touch_in(&Holder::Space(space.clone()), origin);
}

pub(crate) fn agent_last_used(space: &SpaceId, origin: &str) -> Option<i64> {
    last_used_in(&Holder::Space(space.clone()), origin)
}

/// Sites with an agent permission record in `space`.
pub(crate) fn agent_origins(space: &SpaceId) -> Vec<String> {
    origins_in(&Holder::Space(space.clone()))
}

/// Forgets when sites last used a permission since `since` (all of it when `None`), in `profile`
/// and its spaces, or everywhere; the decisions stay.
pub(crate) fn clear_last_used(profile: Option<&ProfileId>, since: Option<i64>) {
    for each in crate::space::profiles() {
        if profile.is_some_and(|p| *p != each) {
            continue;
        }
        let spaces = crate::space::spaces_of(&each);
        let holders = std::iter::once(Holder::Profile(each))
            .chain(spaces.into_iter().map(|space| Holder::Space(space.id)));
        for holder in holders {
            with_holder(&holder, |permissions| clear_used_since(permissions, since));
            save(&holder);
        }
    }
}

fn clear_used_since(permissions: &mut Permissions, since: Option<i64>) {
    permissions
        .last_used
        .retain(|_, used| since.is_some_and(|since| *used < since));
}

/// Drops the cached permissions of a deleted profile.
pub(crate) fn forget_profile(profile: &ProfileId) {
    CACHE.with(|cache| cache.borrow_mut().remove(&Holder::Profile(profile.clone())));
}

/// Drops the cached agent permissions of a deleted space.
pub(crate) fn forget_space(space: &SpaceId) {
    CACHE.with(|cache| cache.borrow_mut().remove(&Holder::Space(space.clone())));
}

fn recorded(holder: &Holder, permission: Permission, origin: &str) -> Option<bool> {
    with_holder(holder, |permissions| {
        permissions
            .decisions
            .get(&(permission, origin.to_owned()))
            .copied()
    })
}

fn record(holder: &Holder, permission: Permission, origin: &str, allowed: bool) {
    with_holder(holder, |permissions| {
        permissions
            .decisions
            .insert((permission, origin.to_owned()), allowed);
    });
    save(holder);
}

fn touch_in(holder: &Holder, origin: &str) {
    with_holder(holder, |permissions| {
        permissions
            .last_used
            .insert(origin.to_owned(), crate::library::now());
    });
    save(holder);
}

fn last_used_in(holder: &Holder, origin: &str) -> Option<i64> {
    with_holder(holder, |permissions| {
        permissions.last_used.get(origin).copied()
    })
}

fn origins_in(holder: &Holder) -> Vec<String> {
    let mut origins: Vec<String> = with_holder(holder, |permissions| {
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

fn forget_in(holder: &Holder, permission: Permission, origin: &str) {
    with_holder(holder, |permissions| {
        permissions
            .decisions
            .remove(&(permission, origin.to_owned()));
        if !permissions.decisions.keys().any(|(_, o)| o == origin) {
            permissions.last_used.remove(origin);
        }
    });
    save(holder);
}

fn forget_origin_in(holder: &Holder, origin: &str) {
    with_holder(holder, |permissions| permissions.forget_origin(origin));
    save(holder);
}

impl Permissions {
    /// Every decision for exactly `origin` (scheme, host and port), and when it was last used.
    fn forget_origin(&mut self, origin: &str) {
        self.decisions.retain(|(_, o), _| o != origin);
        self.last_used.remove(origin);
    }
}

fn with_holder<R>(holder: &Holder, f: impl FnOnce(&mut Permissions) -> R) -> R {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let permissions = cache.entry(holder.clone()).or_insert_with(|| load(holder));
        f(permissions)
    })
}

fn load(holder: &Holder) -> Permissions {
    holder
        .path()
        .and_then(|path| crate::profile::read_json(&path, FORMAT_VERSION))
        .map_or_default(|data| parse(&data, matches!(holder, Holder::Space(_))))
}

/// A space's file holds only agent permissions, a profile's only the others.
fn parse(data: &Value, for_space: bool) -> Permissions {
    let mut permissions = Permissions::default();
    if let Some(decisions) = data["decisions"].as_object() {
        for (key, allowed) in decisions {
            if let Some((kind, origin)) = key.split_once(' ')
                && let Some(permission) = Permission::from_key(kind)
                && (permission == Permission::AgentActions) == for_space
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

fn to_json(permissions: &Permissions) -> Value {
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
}

fn save(holder: &Holder) {
    crate::site_permissions_window::permissions_changed();
    let Some(path) = holder.path() else {
        return;
    };
    let data = with_holder(holder, |permissions| to_json(permissions));
    crate::profile::write_json(&path, FORMAT_VERSION, &data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_hold_the_scheme_host_and_port() {
        assert_eq!(key_of("https", "example.com", 0), "https://example.com");
        assert_eq!(
            key_of("https", "example.com", 8443),
            "https://example.com:8443"
        );
        let keys = [
            key_of("https", "example.com", 0),
            key_of("http", "example.com", 0),
            key_of("https", "example.com", 8443),
            key_of("https", "sub.example.com", 0),
        ];
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn forgetting_an_origin_leaves_other_origins_alone() {
        let mut permissions = Permissions::default();
        let origins = [
            "https://example.com",
            "http://example.com",
            "https://example.com:8443",
            "https://sub.example.com",
        ];
        for origin in origins {
            permissions
                .decisions
                .insert((Permission::Camera, origin.to_owned()), true);
            permissions.last_used.insert(origin.to_owned(), 1);
        }
        permissions
            .decisions
            .insert((Permission::Notifications, origins[0].to_owned()), false);
        permissions.forget_origin(origins[0]);
        assert!(permissions.decisions.keys().all(|(_, o)| o != origins[0]));
        assert!(!permissions.last_used.contains_key(origins[0]));
        for origin in &origins[1..] {
            assert_eq!(
                permissions
                    .decisions
                    .get(&(Permission::Camera, (*origin).to_owned())),
                Some(&true)
            );
            assert!(permissions.last_used.contains_key(*origin));
        }
    }

    #[test]
    fn profile_files_hold_site_decisions_and_space_files_agent_decisions() {
        let data = json!({ "decisions": {
            format!("{} https://a.example", Permission::Camera.key()): true,
            format!("{} https://a.example", Permission::AgentActions.key()): false,
        } });
        let profile = parse(&data, false);
        assert_eq!(
            profile
                .decisions
                .keys()
                .map(|(p, _)| *p)
                .collect::<Vec<_>>(),
            [Permission::Camera]
        );
        let space = parse(&data, true);
        assert_eq!(
            space.decisions.keys().map(|(p, _)| *p).collect::<Vec<_>>(),
            [Permission::AgentActions]
        );
    }

    #[test]
    fn origins_without_a_host_are_not_remembered() {
        assert!(is_rememberable("https://example.com"));
        assert!(is_rememberable("http://localhost:8080"));
        assert!(!is_rememberable("://"), "opaque origin");
        assert!(!is_rememberable("file://"), "local file");
        assert!(!is_rememberable("https://:443"));
    }

    #[test]
    fn site_and_agent_permissions_stay_in_their_own_files() {
        let data = json!({
            "decisions": {
                "camera https://a.example": true,
                "agent https://a.example": true,
                "popups https://b.example": false,
            },
            "lastUsed": { "https://a.example": 5 },
        });
        let profile = parse(&data, false);
        assert_eq!(profile.decisions.len(), 2);
        assert!(
            !profile
                .decisions
                .contains_key(&(Permission::AgentActions, "https://a.example".into()))
        );
        let space = parse(&data, true);
        assert_eq!(
            space.decisions.keys().collect::<Vec<_>>(),
            vec![&(Permission::AgentActions, "https://a.example".to_owned())]
        );
        let again = parse(&to_json(&profile), false);
        assert_eq!(again.decisions, profile.decisions);
        assert_eq!(again.last_used, profile.last_used);
    }

    #[test]
    fn clearing_data_clears_when_sites_last_used_permissions() {
        let mut permissions = parse(
            &json!({
                "decisions": { "camera https://a.example": true },
                "lastUsed": { "https://a.example": 10, "https://b.example": 30 },
            }),
            false,
        );
        clear_used_since(&mut permissions, Some(20));
        assert_eq!(
            permissions.last_used.keys().collect::<Vec<_>>(),
            vec!["https://a.example"]
        );
        clear_used_since(&mut permissions, None);
        assert!(permissions.last_used.is_empty());
        assert_eq!(permissions.decisions.len(), 1, "decisions stay");
    }

    #[test]
    fn keys_are_scheme_host_and_port() {
        assert_eq!(key_of("https", "example.com", 0), "https://example.com");
        assert_eq!(
            key_of("https", "example.com", 8443),
            "https://example.com:8443"
        );
        let keys = [
            key_of("https", "example.com", 0),
            key_of("http", "example.com", 0),
            key_of("https", "example.com", 8443),
            key_of("https", "a.example.com", 0),
        ];
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b, "two origins share a key");
            }
        }
    }

    #[test]
    fn saved_denials_win_and_all_must_be_allowed() {
        let ask = |saved: &[Option<bool>]| answer(Some(saved), false);
        assert_eq!(ask(&[Some(true)]), Answer::Allow);
        assert_eq!(ask(&[Some(false)]), Answer::Deny);
        assert_eq!(ask(&[None]), Answer::Ask);
        assert_eq!(ask(&[Some(true), Some(false)]), Answer::Deny);
        assert_eq!(ask(&[Some(true), None]), Answer::Ask);
        assert_eq!(ask(&[None, Some(false)]), Answer::Deny);
        assert_eq!(ask(&[Some(true), Some(true)]), Answer::Allow);
    }

    #[test]
    fn deny_by_default_answers_without_asking() {
        assert_eq!(answer(Some(&[None]), true), Answer::Deny);
        assert_eq!(answer(Some(&[Some(true), None]), true), Answer::Deny);
        assert_eq!(answer(None, true), Answer::Deny);
        // A site's own decision still applies.
        assert_eq!(answer(Some(&[Some(true)]), true), Answer::Allow);
    }

    #[test]
    fn nothing_saved_means_asking_every_time() {
        assert_eq!(answer(None, false), Answer::Ask);
        assert_eq!(answer(Some(&[]), false), Answer::Ask);
    }

    #[test]
    fn deny_by_default_is_kept_per_permission() {
        let keys: Vec<String> = WITH_DEFAULT.into_iter().map(deny_key).collect();
        assert_eq!(keys[0], "PermissionDenyByDefault.notifications");
        for (i, a) in keys.iter().enumerate() {
            assert!(!keys[i + 1..].contains(a));
        }
    }
}
