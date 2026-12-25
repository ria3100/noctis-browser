// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The site permissions pane's values and changes for the Swift screen. Every change names the
//! space and origin of the row it was drawn for.

use std::cell::RefCell;

use super::WindowController;
use crate::site_permissions::{self, Permission};
use crate::space::{self, ProfileId, SpaceId};
use crate::swift_ui::contract::{
    PermissionChoice, PermissionDefaultRow, PermissionKind, SitePermissionRow,
    SitePermissionsSnapshot, SpaceChoice,
};

thread_local! {
    /// The space chosen on the pane; the window's space until one is chosen.
    static CHOSEN: RefCell<Option<SpaceId>> = const { RefCell::new(None) };
}

pub(crate) fn snapshot(controller: &WindowController) -> SitePermissionsSnapshot {
    let spaces = space::all();
    let chosen = CHOSEN
        .with_borrow(Clone::clone)
        .filter(|id| spaces.iter().any(|s| s.id == *id))
        .unwrap_or_else(|| controller.library_space());
    let profile = space::profile_of(&chosen);
    let mut origins = profile.as_ref().map_or_default(site_permissions::origins);
    origins.extend(site_permissions::agent_origins(&chosen));
    origins.sort();
    origins.dedup();
    SitePermissionsSnapshot {
        defaults: site_permissions::WITH_DEFAULT
            .iter()
            .map(|&permission| PermissionDefaultRow {
                permission: kind(permission),
                deny: site_permissions::deny_by_default(permission),
            })
            .collect(),
        spaces: spaces
            .iter()
            .map(|s| SpaceChoice {
                id: s.id.as_str().to_owned(),
                label: space::space_label(s),
            })
            .collect(),
        space: chosen.as_str().to_owned(),
        space_name: space::get(&chosen).map_or_default(|s| s.name),
        kinds: Permission::ALL.iter().map(|&p| kind(p)).collect(),
        sites: origins
            .into_iter()
            .map(|origin| site_row(&chosen, profile.as_ref(), origin))
            .collect(),
    }
}

fn site_row(space: &SpaceId, profile: Option<&ProfileId>, origin: String) -> SitePermissionRow {
    let last_used = profile
        .and_then(|p| site_permissions::last_used(p, &origin))
        .max(site_permissions::agent_last_used(space, &origin));
    SitePermissionRow {
        choices: Permission::ALL
            .iter()
            .map(|&permission| {
                let saved = if permission == Permission::AgentActions {
                    site_permissions::agent_allowed(space, &origin)
                } else {
                    profile.and_then(|p| site_permissions::get(p, permission, &origin))
                };
                match saved {
                    None => PermissionChoice::Ask,
                    Some(true) => PermissionChoice::Allow,
                    Some(false) => PermissionChoice::Deny,
                }
            })
            .collect(),
        last_used_text: last_used.map(super::settings_panes::filter_list_date),
        last_used,
        origin,
    }
}

pub(crate) fn set_default(permission: &PermissionKind, deny: bool) {
    let permission = from_kind(permission);
    if site_permissions::WITH_DEFAULT.contains(&permission) {
        site_permissions::set_deny_by_default(permission, deny);
    }
}

pub(crate) fn show_space(space: &str) {
    if let Some(found) = space::all().into_iter().find(|s| s.id.as_str() == space) {
        CHOSEN.set(Some(found.id));
    }
}

pub(crate) fn set_permission(
    space: &str,
    origin: &str,
    permission: &PermissionKind,
    choice: PermissionChoice,
) {
    let Some(space) = known_space(space) else {
        return;
    };
    let Some(profile) = space::profile_of(&space) else {
        return;
    };
    match change(from_kind(permission), choice) {
        Change::ForgetAgent => site_permissions::forget_agent(&space, origin),
        Change::SetAgent(allowed) => site_permissions::set_agent_allowed(&space, origin, allowed),
        Change::Forget(permission) => site_permissions::forget(&profile, permission, origin),
        Change::SetNotifications(allowed) => {
            crate::notifications::set_permission(&profile, origin, allowed);
        }
        Change::Set(permission, allowed) => {
            site_permissions::set(&profile, permission, origin, allowed);
        }
    }
}

/// Removes `origin`'s site permissions in `space`'s profile and its agent permission in `space`.
pub(crate) fn forget_site(space: &str, origin: &str) {
    let Some(space) = known_space(space) else {
        return;
    };
    if let Some(profile) = space::profile_of(&space) {
        site_permissions::forget_origin(&profile, origin);
    }
    site_permissions::forget_agent(&space, origin);
}

fn known_space(id: &str) -> Option<SpaceId> {
    space::all()
        .into_iter()
        .find(|s| s.id.as_str() == id)
        .map(|s| s.id)
}

/// What choosing `choice` for `permission` changes: agent actions are kept per space, the rest per
/// profile; allowing or denying notifications also tells the notification center.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    ForgetAgent,
    SetAgent(bool),
    Forget(Permission),
    SetNotifications(bool),
    Set(Permission, bool),
}

fn change(permission: Permission, choice: PermissionChoice) -> Change {
    let allowed = choice == PermissionChoice::Allow;
    match (choice, permission) {
        (PermissionChoice::Ask, Permission::AgentActions) => Change::ForgetAgent,
        (_, Permission::AgentActions) => Change::SetAgent(allowed),
        (PermissionChoice::Ask, _) => Change::Forget(permission),
        (_, Permission::Notifications) => Change::SetNotifications(allowed),
        _ => Change::Set(permission, allowed),
    }
}

fn kind(permission: Permission) -> PermissionKind {
    match permission {
        Permission::Notifications => PermissionKind::Notifications,
        Permission::Camera => PermissionKind::Camera,
        Permission::Microphone => PermissionKind::Microphone,
        Permission::Geolocation => PermissionKind::Geolocation,
        Permission::AgentActions => PermissionKind::AgentActions,
        Permission::Popups => PermissionKind::Popups,
        Permission::InsecureHttp => PermissionKind::InsecureHttp,
    }
}

fn from_kind(kind: &PermissionKind) -> Permission {
    match kind {
        PermissionKind::Notifications => Permission::Notifications,
        PermissionKind::Camera => Permission::Camera,
        PermissionKind::Microphone => Permission::Microphone,
        PermissionKind::Geolocation => Permission::Geolocation,
        PermissionKind::AgentActions => Permission::AgentActions,
        PermissionKind::Popups => Permission::Popups,
        PermissionKind::InsecureHttp => Permission::InsecureHttp,
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, change, from_kind, kind};
    use crate::site_permissions::Permission;
    use crate::swift_ui::contract::PermissionChoice;

    #[test]
    fn agent_choices_change_only_the_space_record() {
        assert_eq!(
            change(Permission::AgentActions, PermissionChoice::Ask),
            Change::ForgetAgent
        );
        assert_eq!(
            change(Permission::AgentActions, PermissionChoice::Allow),
            Change::SetAgent(true)
        );
        assert_eq!(
            change(Permission::AgentActions, PermissionChoice::Deny),
            Change::SetAgent(false)
        );
    }

    #[test]
    fn site_choices_change_only_that_permission_in_the_profile() {
        assert_eq!(
            change(Permission::Camera, PermissionChoice::Ask),
            Change::Forget(Permission::Camera)
        );
        assert_eq!(
            change(Permission::Camera, PermissionChoice::Deny),
            Change::Set(Permission::Camera, false)
        );
        assert_eq!(
            change(Permission::Popups, PermissionChoice::Allow),
            Change::Set(Permission::Popups, true)
        );
        assert_eq!(
            change(Permission::Notifications, PermissionChoice::Allow),
            Change::SetNotifications(true)
        );
        assert_eq!(
            change(Permission::Notifications, PermissionChoice::Ask),
            Change::Forget(Permission::Notifications)
        );
    }

    #[test]
    fn every_permission_round_trips_through_the_contract() {
        for permission in Permission::ALL {
            assert_eq!(from_kind(&kind(permission)), permission);
        }
    }
}
