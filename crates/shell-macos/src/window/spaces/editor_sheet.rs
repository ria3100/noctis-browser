// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The New Space, Edit Space and Edit Profile sheets drawn by Swift. The form is checked here as
//! it is filled in, and again when it is confirmed.

use std::cell::Cell;
use std::rc::Rc;

use objc2::Message;
use objc2::rc::Weak;

use super::{Edited, Filled, new_tab_choice_titles, profile_key_problem, space_key_problem};
use crate::sheet::{Confirmation, FormState, Kind};
use crate::space::{self, NewTabChoice, ProfileId};
use crate::window::WindowController;

/// Which item holds what; the name and key of each pair are items in a row.
#[derive(Clone, Copy, Default)]
struct Items {
    profile_choice: Option<usize>,
    profile: Option<(usize, usize)>,
    space: Option<(usize, usize)>,
    new_tab_agent: Option<usize>,
}

/// What the form is checked against.
struct Form {
    edited: Edited,
    items: Items,
    /// The profile choice's options before New Profile.
    profiles: Vec<ProfileId>,
    /// Whether the keys still follow their names, as they do while creating until edited.
    space_key_follows: Cell<bool>,
    profile_key_follows: Cell<bool>,
}

impl Form {
    fn value(values: &[String], item: usize) -> &str {
        values.get(item).map_or("", String::as_str)
    }

    fn chosen(values: &[String], item: usize) -> usize {
        Self::value(values, item).parse().unwrap_or_default()
    }

    /// What is being edited, with the profile chosen for a new space; `None` there stands for a
    /// new profile.
    fn edited(&self, values: &[String]) -> Edited {
        match (&self.edited, self.items.profile_choice) {
            (Edited::NewSpace { .. }, Some(item)) => Edited::NewSpace {
                profile: self.profiles.get(Self::chosen(values, item)).cloned(),
            },
            (edited, _) => edited.clone(),
        }
    }

    /// The name and key of `pair`, as they are saved.
    fn named(values: &[String], pair: (usize, usize)) -> (String, String) {
        (
            Self::value(values, pair.0).trim().to_owned(),
            Self::value(values, pair.1).to_owned(),
        )
    }

    fn filled(&self, values: &[String]) -> Filled {
        let edited = self.edited(values);
        let new_profile = matches!(edited, Edited::NewSpace { profile: None });
        let shows_profile = new_profile || matches!(edited, Edited::Profile(_));
        Filled {
            space: self.items.space.map(|pair| Self::named(values, pair)),
            profile: self
                .items
                .profile
                .filter(|_| shows_profile)
                .map(|pair| Self::named(values, pair)),
            new_tab_agent: self
                .items
                .new_tab_agent
                .and_then(|item| NewTabChoice::ALL.get(Self::chosen(values, item)).copied())
                .unwrap_or_default(),
            edited,
        }
    }

    /// The keys' problems, as (item, text), and whether the form can be confirmed.
    fn problems(filled: &Filled, items: Items) -> (Vec<(usize, String)>, bool) {
        let profile = match &filled.edited {
            Edited::NewSpace { profile } => profile.as_ref(),
            Edited::Space(space) => Some(&space.profile),
            Edited::Profile(_) => None,
        };
        let mut errors = Vec::new();
        let mut accepted = true;
        let fields = [
            (filled.space.as_ref(), items.space, true),
            (filled.profile.as_ref(), items.profile, false),
        ];
        for (field, pair, is_space) in fields {
            let (Some((name, key)), Some((_, key_item))) = (field, pair) else {
                continue;
            };
            let problem = if is_space {
                space_key_problem(&filled.edited, profile, key)
            } else {
                profile_key_problem(&filled.edited, key)
            };
            accepted &= !name.is_empty() && problem.is_none();
            // Nothing is said about a key not typed yet.
            if let Some(problem) = problem.filter(|_| !key.is_empty()) {
                errors.push((key_item, problem));
            }
        }
        (errors, accepted)
    }

    /// The form after the user changed item `edited`.
    fn check(&self, values: &[String], edited: Option<usize>) -> FormState {
        let mut values = values.to_vec();
        let mut set = Vec::new();
        let target = self.edited(&values);
        let new_profile = matches!(target, Edited::NewSpace { profile: None });
        let chose_profile = edited.is_some() && edited == self.items.profile_choice;
        if let Some((name, key)) = self.items.profile {
            if edited == Some(key) {
                self.profile_key_follows.set(false);
            } else if edited == Some(name) && self.profile_key_follows.get() {
                let suggested = space::suggested_profile_key(Self::value(&values, name).trim());
                set.push((key, suggested.unwrap_or_default()));
            }
        }
        if let Some((name, key)) = self.items.space {
            if edited == Some(key) {
                self.space_key_follows.set(false);
            } else if (edited == Some(name) || chose_profile) && self.space_key_follows.get() {
                let profile = match &target {
                    Edited::NewSpace { profile } => profile.as_ref(),
                    _ => None,
                };
                let suggested = space::suggested_key(profile, Self::value(&values, name).trim());
                set.push((key, suggested.unwrap_or_default()));
            }
        }
        for (item, value) in &set {
            if let Some(slot) = values.get_mut(*item) {
                slot.clone_from(value);
            }
        }
        let (errors, can_confirm) = Self::problems(&self.filled(&values), self.items);
        let hidden = match (self.items.profile, &target) {
            (Some((name, key)), Edited::NewSpace { profile: Some(_) }) => vec![name, key],
            _ => Vec::new(),
        };
        FormState {
            set,
            errors,
            hidden,
            can_confirm,
            focus: self
                .items
                .profile
                .filter(|_| chose_profile && new_profile)
                .map(|(name, _)| name),
        }
    }
}

/// Adds the name and key fields of a space or, with `profile`, of a profile.
fn named_key(
    confirmation: Confirmation,
    (name, key): (&str, &str),
    placeholder: &str,
    labels: [String; 2],
    profile: bool,
) -> Confirmation {
    let (help, note) = if profile {
        (
            tr!("spaces-profile-key-help"),
            tr!("spaces-profile-key-note"),
        )
    } else {
        (tr!("spaces-space-key-help"), tr!("spaces-editor-key-note"))
    };
    let [name_label, key_label] = labels;
    confirmation
        .titled_field(name_label, name.to_owned())
        .placeholder(placeholder.to_owned())
        .titled_field(key_label, key.to_owned())
        .help(help, note)
}

/// The rows above the space's: the profile choice and a new profile's fields, the name of the
/// space's profile, or the edited profile's fields. Returns the choice's profiles.
fn profile_rows(
    mut sheet: Confirmation,
    edited: &Edited,
    several: bool,
    items: &mut Items,
) -> (Confirmation, Vec<ProfileId>) {
    let mut profiles = Vec::new();
    match edited {
        Edited::NewSpace { profile } => {
            let all = space::all_profiles();
            let mut options: Vec<String> = all.iter().map(|p| p.name.clone()).collect();
            options.push(tr!("spaces-new-profile"));
            profiles = all.into_iter().map(|p| p.id).collect();
            let selected = profile
                .as_ref()
                .and_then(|id| profiles.iter().position(|p| p == id))
                .unwrap_or(profiles.len());
            items.profile_choice = Some(sheet.items.len());
            sheet = sheet.choice(tr!("spaces-profile-label"), options, selected);
            items.profile = Some((sheet.items.len(), sheet.items.len() + 1));
            sheet = named_key(
                sheet,
                ("", ""),
                &tr!("spaces-profile-name-placeholder"),
                [
                    tr!("spaces-profile-name-label"),
                    tr!("spaces-profile-key-label"),
                ],
                true,
            );
        }
        Edited::Space(space) if several => {
            sheet = sheet.text_line(
                tr!("spaces-profile-label"),
                space::profile_name(&space.profile),
            );
        }
        Edited::Space(_) => {}
        Edited::Profile(profile) => {
            items.profile = Some((sheet.items.len(), sheet.items.len() + 1));
            sheet = named_key(
                sheet,
                (&profile.name, &profile.key),
                "",
                [tr!("spaces-editor-name"), tr!("spaces-editor-key")],
                true,
            );
        }
    }
    (sheet, profiles)
}

/// The sheet for `edited` and what checks it.
fn form(edited: &Edited) -> (Confirmation, Form) {
    let several = space::has_several_profiles();
    let (title, confirm, description) = match edited {
        Edited::NewSpace { .. } => (
            tr!("spaces-new-title"),
            tr!("spaces-create"),
            Some(tr!("spaces-editor-description")),
        ),
        Edited::Space(_) => (
            tr!("spaces-edit-title"),
            tr!("spaces-save"),
            several.then(|| tr!("spaces-editor-description")),
        ),
        Edited::Profile(profile) => {
            let names: Vec<String> = space::spaces_of(&profile.id)
                .into_iter()
                .map(|s| s.name)
                .collect();
            (
                tr!("spaces-profile-edit-title"),
                tr!("spaces-save"),
                Some(tr!(
                    "spaces-profile-editor-description",
                    spaces = space::list_text(&names)
                )),
            )
        }
    };
    let mut sheet = Confirmation::new(Kind::Plain, title, confirm, tr!("spaces-cancel")).columns();
    if let Some(description) = description {
        sheet = sheet.message(description);
    }
    let mut items = Items::default();
    let (mut sheet, profiles) = profile_rows(sheet, edited, several, &mut items);
    let space = match edited {
        Edited::Space(space) => Some(space),
        _ => None,
    };
    if !matches!(edited, Edited::Profile(_)) {
        let (name, key) = space.map_or(("", ""), |s| (s.name.as_str(), s.key.as_str()));
        items.space = Some((sheet.items.len(), sheet.items.len() + 1));
        sheet = named_key(
            sheet,
            (name, key),
            &tr!("spaces-editor-name-placeholder"),
            [tr!("spaces-editor-name"), tr!("spaces-editor-key")],
            false,
        );
        let app_wide = crate::window::settings::new_tab_opens_agent();
        let choice = space.map_or_default(|s| s.new_tab_agent);
        items.new_tab_agent = Some(sheet.items.len());
        sheet = sheet.choice(
            tr!("spaces-editor-new-tab-agent"),
            new_tab_choice_titles(app_wide),
            NewTabChoice::ALL
                .iter()
                .position(|c| *c == choice)
                .unwrap_or_default(),
        );
    }
    // Focus starts in the space's name, after the new profile's two fields when they show.
    if matches!(edited, Edited::NewSpace { profile: None }) {
        sheet = sheet.focus_field(2);
    }
    let form = Form {
        edited: edited.clone(),
        items,
        profiles,
        space_key_follows: Cell::new(matches!(edited, Edited::NewSpace { .. })),
        profile_key_follows: Cell::new(matches!(edited, Edited::NewSpace { .. })),
    };
    (sheet, form)
}

impl WindowController {
    pub(super) fn present_editor_sheet(&self, edited: &Edited) {
        let (sheet, form) = form(edited);
        let form = Rc::new(form);
        let sheet = {
            let form = form.clone();
            sheet.checked(move |values, edited| form.check(values, edited))
        };
        let this = Weak::from_retained(&self.retain());
        self.confirm(&sheet, move |reply| {
            let Some(this) = this.load() else {
                return;
            };
            if !reply.confirmed {
                return;
            }
            let filled = form.filled(&reply.values);
            // Checked again, as spaces may have changed while the sheet was up.
            let (errors, accepted) = Form::problems(&filled, form.items);
            if accepted {
                this.apply_editor(&filled);
            } else if let Some((_, problem)) = errors.first() {
                let problem = problem.clone();
                // Once this sheet has closed.
                crate::cocoa::after(0.0, move || this.notify(&problem, ""));
            }
        });
    }
}
