// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Site permissions shown in the security info sheet, changed in place.

use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSLayoutAttribute, NSMenuItem, NSPopUpButton, NSStackView, NSStackViewDistribution,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSString};
use objc2_web_kit::WKWebView;

use super::WindowController;
use crate::sheet::{Confirmation, FormState};
use crate::site_permissions::{self, Permission};
use crate::space::{DataScope, ProfileId};
use crate::ui::form;
use crate::ui::tokens::spacing;

const PERMISSIONS: [Permission; 5] = [
    Permission::Camera,
    Permission::Microphone,
    Permission::Geolocation,
    Permission::Notifications,
    Permission::Popups,
];

const POPUP_WIDTH: f64 = 140.0;
const ROW_SPACING: f64 = spacing::STANDARD;
/// Width of the sheet's accessory view.
const WIDTH: f64 = 300.0;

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

/// Item tag carrying the permission and choice indices.
fn tag(permission: usize, choice: usize) -> isize {
    isize::try_from(permission * CHOICES.len() + choice).unwrap_or(0)
}

/// The representedObject of each popup item: the profile and origin the sheet changes, joined
/// by a newline.
fn target(profile: &ProfileId, origin: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{profile}\n{origin}"))
}

/// Applies the choice of `item`, a popup item of a site-info sheet, to that sheet's site.
pub(crate) fn choose(item: &NSMenuItem) {
    let Ok(tag) = usize::try_from(item.tag()) else {
        return;
    };
    let (Some(&permission), Some(&choice)) = (
        PERMISSIONS.get(tag / CHOICES.len()),
        CHOICES.get(tag % CHOICES.len()),
    ) else {
        return;
    };
    let Some(target) = item
        .representedObject()
        .and_then(|o| o.downcast::<NSString>().ok())
        .map(|t| t.to_string())
    else {
        return;
    };
    let Some((profile, origin)) = target.split_once('\n') else {
        return;
    };
    apply(&ProfileId::new(profile), permission, origin, choice);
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

    /// Rows with a choice per permission for the page's site; `None` in private windows and for
    /// pages without an http(s) origin.
    pub(crate) fn site_permission_controls(
        &self,
        web_view: &WKWebView,
    ) -> Option<Retained<NSView>> {
        let (profile, origin) = self.site_permission_target(web_view)?;
        let mtm = self.mtm();
        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setAlignment(NSLayoutAttribute::Leading);
        list.setSpacing(ROW_SPACING);
        let target = target(&profile, &origin);
        for (index, permission) in PERMISSIONS.into_iter().enumerate() {
            let current = site_permissions::get(&profile, permission, &origin);
            let titles: Vec<String> = CHOICES.iter().map(|&c| choice_title(c)).collect();
            let items: Vec<(&str, isize)> = titles
                .iter()
                .enumerate()
                .map(|(choice, title)| (title.as_str(), tag(index, choice)))
                .collect();
            let selected = CHOICES.iter().position(|&c| c == current).unwrap_or(0);
            let popup: Retained<NSPopUpButton> = form::popup(
                mtm,
                &items,
                selected,
                self,
                sel!(sitePermissionChosen:),
                POPUP_WIDTH,
            );
            for item in popup.itemArray() {
                crate::cocoa::set_represented_object(&item, &target);
            }
            let label = NSTextField::labelWithString(&NSString::from_str(&permission.title()), mtm);
            let row = NSStackView::new(mtm);
            row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
            row.setDistribution(NSStackViewDistribution::EqualSpacing);
            row.addArrangedSubview(&label);
            row.addArrangedSubview(&popup);
            list.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToConstant(WIDTH)
                .setActive(true);
        }
        let size = list.fittingSize();
        list.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
        Some(Retained::into_super(list))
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
