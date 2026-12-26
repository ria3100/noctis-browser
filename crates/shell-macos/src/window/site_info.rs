// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Site permissions shown in the security info sheet, changed in place.

use objc2_web_kit::WKWebView;

use super::WindowController;
use crate::sheet::{Confirmation, FormState};
use crate::site_permissions::{self, Permission};
use crate::space::{DataScope, ProfileId};

const PERMISSIONS: [Permission; 5] = [
    Permission::Camera,
    Permission::Microphone,
    Permission::Geolocation,
    Permission::Notifications,
    Permission::Popups,
];

/// Popup choices, in order; `None` is ask.
const CHOICES: [Option<bool>; 3] = [None, Some(true), Some(false)];

/// e.g. `https://example.com`, matching `site_permissions::origin_key`.
fn origin_of(web_view: &WKWebView) -> Option<String> {
    let url = url::Url::parse(&crate::page_url::committed(web_view)?).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

fn choice_title(choice: Option<bool>) -> String {
    match choice {
        None => tr!("privacy-choice-ask"),
        Some(true) => tr!("privacy-allow"),
        Some(false) => tr!("privacy-deny"),
    }
}

fn apply(profile: &ProfileId, permission: Permission, origin: &str, choice: Option<bool>) {
    match choice {
        Some(allowed) => site_permissions::set(profile, permission, origin, allowed),
        None => site_permissions::forget(profile, permission, origin),
    }
}

/// The permission and choice a change of item `edited` asks for, from the form's `values`.
fn edited_choice(values: &[String], edited: usize) -> Option<(Permission, Option<bool>)> {
    let choice = values.get(edited)?.parse::<usize>().ok()?;
    Some((*PERMISSIONS.get(edited)?, *CHOICES.get(choice)?))
}

/// Adds a choice per permission for `origin` to a security info sheet; each applies as made.
pub(crate) fn with_permission_choices(
    mut confirmation: Confirmation,
    profile: ProfileId,
    origin: String,
) -> Confirmation {
    for permission in PERMISSIONS {
        let current = site_permissions::get(&profile, permission, &origin);
        let selected = CHOICES.iter().position(|&c| c == current).unwrap_or(0);
        let titles = CHOICES.iter().map(|&c| choice_title(c)).collect();
        confirmation = confirmation.choice(permission.title(), titles, selected);
    }
    confirmation.columns().checked(move |values, edited| {
        if let Some((permission, choice)) = edited.and_then(|i| edited_choice(values, i)) {
            apply(&profile, permission, &origin, choice);
        }
        FormState {
            can_confirm: true,
            ..FormState::default()
        }
    })
}

impl WindowController {
    /// The profile and origin the page's permissions are kept under; `None` in private windows
    /// and for pages without an http(s) origin.
    pub(crate) fn site_permission_target(
        &self,
        web_view: &WKWebView,
    ) -> Option<(ProfileId, String)> {
        let Some(DataScope::Profile(profile)) = self.data_scope_of(web_view) else {
            return None;
        };
        Some((profile, origin_of(web_view)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_names_one_permission_and_choice() {
        let values: Vec<String> = ["0", "1", "2", "9", ""].map(str::to_owned).to_vec();
        assert_eq!(edited_choice(&values, 0), Some((Permission::Camera, None)));
        assert_eq!(
            edited_choice(&values, 1),
            Some((Permission::Microphone, Some(true)))
        );
        assert_eq!(
            edited_choice(&values, 2),
            Some((Permission::Geolocation, Some(false)))
        );
        for edited in [3, 4, 5] {
            assert_eq!(edited_choice(&values, edited), None);
        }
    }
}
