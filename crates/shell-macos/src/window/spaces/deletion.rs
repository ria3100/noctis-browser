// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Asking before deleting a space or a profile. Deleting loses data, so Cancel is the default,
//! and confirming deletes only while the sheet would still say the same about the same spaces.

use objc2::rc::Weak;
use objc2::{MainThreadOnly, Message};

use noctis_core::spaces::Registry;

use super::{delete_profile, delete_space};
use crate::sheet::{Confirmation, Kind};
use crate::space::{self, ProfileId, Space, SpaceId};
use crate::window::WindowController;

/// What a deletion sheet says, and the spaces it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Deletion {
    title: String,
    message: String,
    spaces: Vec<SpaceId>,
}

/// `None` if the space is gone or is the last one.
fn space_deletion(registry: &Registry, id: &SpaceId) -> Option<Deletion> {
    let target = registry.space(id)?;
    if registry.spaces().len() <= 1 {
        return None;
    }
    let profile = registry.profile(&target.profile)?;
    let message = if registry.spaces_of(&target.profile).count() == 1 {
        tr!("spaces-delete-description", profile = profile.name.as_str())
    } else {
        tr!("spaces-delete-description-keep-data")
    };
    Some(Deletion {
        title: tr!("spaces-delete-title", name = target.name.as_str()),
        message,
        spaces: vec![id.clone()],
    })
}

/// `None` if the profile is gone or is the last one.
fn profile_deletion(registry: &Registry, id: &ProfileId) -> Option<Deletion> {
    let profile = registry.profile(id)?;
    if registry.profiles().len() <= 1 {
        return None;
    }
    let names: Vec<String> = registry.spaces_of(id).map(|s| s.name.clone()).collect();
    Some(Deletion {
        title: tr!("spaces-profile-delete-title", name = profile.name.as_str()),
        message: tr!(
            "spaces-profile-delete-description",
            spaces = space::list_text(&names),
            count = names.len()
        ),
        spaces: registry.spaces_of(id).map(|s| s.id.clone()).collect(),
    })
}

fn confirmation(shown: &Deletion) -> Confirmation {
    Confirmation::new(
        Kind::Destructive,
        shown.title.clone(),
        tr!("spaces-delete"),
        tr!("spaces-cancel"),
    )
    .message(shown.message.clone())
}

impl WindowController {
    /// After confirmation, deletes the space, and its profile's site data, history and bookmarks
    /// if no other space uses the profile.
    pub(crate) fn confirm_delete_space(&self, target: &Space) {
        if space::all().len() <= 1 {
            self.notify(&tr!("spaces-delete-last"), "");
            return;
        }
        let id = target.id.clone();
        let mtm = self.mtm();
        self.confirm_deletion(
            &target.name,
            move || space::read_registry(|r| space_deletion(r, &id)),
            {
                let id = target.id.clone();
                move || {
                    if let Some(target) = space::get(&id) {
                        delete_space(mtm, &target);
                    }
                }
            },
        );
    }

    /// After confirmation, deletes the profile with all its spaces and data. The last profile
    /// cannot be deleted.
    pub(crate) fn confirm_delete_profile(&self, profile: &ProfileId) {
        let Some(profile) = space::profile(profile) else {
            return;
        };
        if !space::has_several_profiles() {
            self.notify(&tr!("spaces-profile-delete-last"), "");
            return;
        }
        let id = profile.id.clone();
        let mtm = self.mtm();
        self.confirm_deletion(
            &profile.name,
            move || space::read_registry(|r| profile_deletion(r, &id)),
            move || delete_profile(mtm, &profile.id),
        );
    }

    /// Asks with what `describe` says now; `delete` runs on confirming if it still says so.
    fn confirm_deletion(
        &self,
        name: &str,
        describe: impl Fn() -> Option<Deletion> + 'static,
        delete: impl FnOnce() + 'static,
    ) {
        let Some(shown) = describe() else {
            return;
        };
        let name = name.to_owned();
        let this = Weak::from_retained(&self.retain());
        self.confirm(&confirmation(&shown), move |reply| {
            if !reply.confirmed {
                return;
            }
            if describe().as_ref() == Some(&shown) {
                delete();
            } else if let Some(this) = this.load() {
                // Once this sheet has closed.
                crate::cocoa::after(0.0, move || {
                    this.notify(
                        &tr!("spaces-delete-changed-title", name = name.as_str()),
                        &tr!("spaces-delete-changed-message"),
                    );
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use noctis_core::spaces::{NewTabChoice, Profile, Registry, SidebarMode, Space, SpaceId};

    use super::{confirmation, profile_deletion, space_deletion};
    use crate::space::ProfileId;

    fn profile(id: &str, key: &str) -> Profile {
        Profile {
            id: ProfileId::new(id),
            name: key.to_uppercase(),
            key: key.into(),
            sidebar: SidebarMode::default(),
        }
    }

    fn space(id: &str, profile: &str, key: &str) -> Space {
        Space {
            id: SpaceId::new(id),
            profile: ProfileId::new(profile),
            name: key.to_uppercase(),
            key: key.into(),
            new_tab_agent: NewTabChoice::Default,
        }
    }

    const P1: &str = "00000000-0000-4000-8000-0000000000a1";
    const P2: &str = "00000000-0000-4000-8000-0000000000a2";
    const S1: &str = "00000000-0000-4000-8000-0000000000b1";
    const S2: &str = "00000000-0000-4000-8000-0000000000b2";
    const S3: &str = "00000000-0000-4000-8000-0000000000b3";

    /// A profile with one space, and another with one.
    fn registry() -> Registry {
        let mut r = Registry::new(profile(P1, "main"), space(S1, P1, "space"));
        r.add_space_with_profile(profile(P2, "side"), space(S2, P2, "notes"))
            .unwrap();
        r
    }

    #[test]
    fn return_and_escape_do_not_delete() {
        let shown = space_deletion(&registry(), &SpaceId::new(S1)).unwrap();
        let keys = confirmation(&shown).keys();
        assert_eq!(
            (keys.on_return, keys.on_escape, keys.focus),
            (Some(0), 0, 0)
        );
    }

    #[test]
    fn a_space_renamed_joined_or_gone_is_no_longer_what_was_shown() {
        let mut r = registry();
        let id = SpaceId::new(S1);
        let shown = space_deletion(&r, &id).unwrap();
        assert_eq!(space_deletion(&r, &id).as_ref(), Some(&shown));

        let mut renamed = r.clone();
        renamed
            .update_space(Space {
                name: "Other".into(),
                ..space(S1, P1, "space")
            })
            .unwrap();
        assert_ne!(space_deletion(&renamed, &id).as_ref(), Some(&shown));

        // Another space in the profile: its data would now be kept.
        r.add_space(space(S3, P1, "more")).unwrap();
        assert_ne!(space_deletion(&r, &id).as_ref(), Some(&shown));

        r.remove_space(&id);
        assert_eq!(space_deletion(&r, &id), None);
    }

    #[test]
    fn a_profile_whose_spaces_changed_is_no_longer_what_was_shown() {
        let mut r = registry();
        let id = ProfileId::new(P2);
        let shown = profile_deletion(&r, &id).unwrap();
        r.add_space(space(S3, P2, "more")).unwrap();
        assert_ne!(profile_deletion(&r, &id).as_ref(), Some(&shown));
        // The same names, but not the same spaces.
        let mut replaced = registry();
        replaced.add_space(space(S3, P2, "notes-2")).unwrap();
        replaced.remove_space(&SpaceId::new(S2));
        let mut same_names = space(S3, P2, "notes-2");
        same_names.name = "NOTES".into();
        replaced.update_space(same_names).unwrap();
        assert_ne!(profile_deletion(&replaced, &id).as_ref(), Some(&shown));
    }

    #[test]
    fn the_last_profile_and_space_have_nothing_to_confirm() {
        let r = Registry::new(profile(P1, "main"), space(S1, P1, "space"));
        assert_eq!(space_deletion(&r, &SpaceId::new(S1)), None);
        assert_eq!(profile_deletion(&r, &ProfileId::new(P1)), None);
    }
}
