// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The prompt for an external program's first connection that also chooses its space: the
//! profile's first space, or a space for agents.

use noctis_core::agent_space::{AGENTS_SPACE_NAME, Choice, Resolved, options, resolve};
use noctis_core::spaces::{Registry, SpaceId};
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

use crate::sheet::{Confirmation, Kind, RadioGroup, Radios, Reply};
use crate::space::{self, ProfileId};

/// What the prompt shows for a profile: its name and the two spaces offered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    profile: ProfileId,
    name: String,
    /// The profile's first space.
    first: (SpaceId, String),
    /// The profile's space for agents, or `None` when it would be created.
    agents: Option<(SpaceId, String)>,
}

impl Shown {
    fn of(registry: &Registry, profile: &ProfileId) -> Option<Self> {
        let name = registry
            .profiles()
            .iter()
            .find(|p| p.id == *profile)?
            .name
            .clone();
        let options = options(registry, profile)?;
        Some(Self {
            profile: profile.clone(),
            name,
            first: (options.first.id, options.first.name),
            agents: options.agents.map(|space| (space.id, space.name)),
        })
    }

    /// A profile whose first space is the one for agents offers it once.
    fn first_is_for_agents(&self) -> bool {
        self.agents.as_ref().is_some_and(|a| a.0 == self.first.0)
    }

    fn titles(&self) -> [String; 2] {
        [
            tr!("agent-client-use-space", space = self.first.1.as_str()),
            self.agents.as_ref().map_or_else(
                || tr!("agent-client-create-space", space = AGENTS_SPACE_NAME),
                |existing| tr!("agent-client-use-space", space = existing.1.as_str()),
            ),
        ]
    }
}

/// The option allowed for the program, with what was shown when it was.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Answer {
    shown: Shown,
    /// The space for agents, rather than the first space.
    agents: bool,
}

impl Answer {
    fn choice(&self) -> Choice {
        match (&self.shown.agents, self.agents) {
            (_, false) => Choice::Use(self.shown.first.0.clone()),
            (Some(existing), true) => Choice::Use(existing.0.clone()),
            (None, true) => Choice::Create,
        }
    }

    /// The space to connect to; `None` if the program is no longer the one that asked
    /// (`running`), or the profile or its spaces are no longer as shown.
    pub(super) fn still_stands(&self, registry: &Registry, running: bool) -> Option<Resolved> {
        if !running || Shown::of(registry, &self.shown.profile).as_ref() != Some(&self.shown) {
            return None;
        }
        resolve(registry, &self.shown.profile, &self.choice())
    }
}

/// Asking with the choice of profile (when there are several) and space; allowing takes a
/// deliberate click, Esc denies.
fn connect_confirmation(name: &str, path: &str, offers: &[Shown], initial: usize) -> Confirmation {
    let mut confirmation = Confirmation::new(
        Kind::Granting,
        tr!("agent-client-connect-title", name = name),
        tr!("agent-client-allow"),
        tr!("agent-client-deny"),
    )
    .message(tr!("agent-client-connect-choose-message", path = path));
    let several = offers.len() > 1;
    if several {
        confirmation = confirmation.choice(
            tr!("spaces-profile-label"),
            offers.iter().map(|o| o.name.clone()).collect(),
            initial,
        );
    }
    let groups = offers
        .iter()
        .map(|offer| {
            let [first, agents] = offer.titles();
            let same = offer.first_is_for_agents();
            RadioGroup {
                options: vec![(first, !same), (agents, true)],
                selected: usize::from(same),
            }
        })
        .collect();
    confirmation.radios(Radios {
        label: tr!("agent-client-connect-title", name = name),
        groups,
        follows: several.then_some(0),
        note: tr!("agent-client-create-space-note"),
    })
}

/// The answer to `connect_confirmation`; `None` when denied, or for a choice it did not offer.
fn connect_reply(offers: &[Shown], reply: &Reply) -> Option<Answer> {
    if !reply.confirmed {
        return None;
    }
    let (profile, radio) = match *reply.choices.as_slice() {
        [radio] if offers.len() == 1 => (0, radio),
        [profile, radio] if offers.len() > 1 => (profile, radio),
        _ => return None,
    };
    let shown = offers.get(profile)?.clone();
    let agents = match radio {
        0 if !shown.first_is_for_agents() => false,
        1 => true,
        _ => return None,
    };
    Some(Answer { shown, agents })
}

/// Asks whether the program may connect, and to which space; `None` when it is not allowed.
pub(super) fn ask(name: &str, path: &str, initial: &ProfileId) -> Option<Answer> {
    let mtm = MainThreadMarker::new()?;
    let offers: Vec<Shown> = space::read_registry(|r| {
        r.profiles()
            .iter()
            .filter_map(|p| Shown::of(r, &p.id))
            .collect()
    });
    let initial = offers
        .iter()
        .position(|o| o.profile == *initial)
        .unwrap_or(0);
    let confirmation = connect_confirmation(name, path, &offers, initial);
    NSApplication::sharedApplication(mtm).activate();
    connect_reply(&offers, &crate::sheet::ask_now(mtm, &confirmation))
}

/// Asks whether to make `profile`'s space for agents and let the program connect to it.
pub(super) fn ask_create(name: &str, path: &str, profile: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    NSApplication::sharedApplication(mtm).activate();
    crate::sheet::ask_now(mtm, &create_confirmation(name, path, profile)).confirmed
}

/// Making `profile`'s space for agents and connecting the program to it; allowing takes a
/// deliberate click, Esc denies.
fn create_confirmation(name: &str, path: &str, profile: &str) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Granting,
        tr!("agent-client-connect-title", name = name),
        tr!("agent-client-create-allow"),
        tr!("agent-client-deny"),
    )
    .message(tr!(
        "agent-client-create-connect-message",
        path = path,
        profile = profile,
        space = AGENTS_SPACE_NAME
    ))
}

/// Tells the user the program was not connected because its space could not be made or saved.
pub(super) fn show_failure(name: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let notice = crate::sheet::Confirmation::notice(
        tr!("agent-client-space-failed-title", name = name),
        tr!("window-ok"),
    )
    .message(tr!("agent-client-space-failed-message"));
    crate::sheet::ask_now(mtm, &notice);
}

/// Tells the user the program was not connected because what was shown no longer holds.
pub(super) fn show_changed(name: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let notice = Confirmation::notice(
        tr!("agent-client-space-failed-title", name = name),
        tr!("window-ok"),
    )
    .message(tr!("agent-client-changed-message"));
    crate::sheet::ask_now(mtm, &notice);
}

#[cfg(test)]
mod tests {
    use noctis_core::agent_space::{AGENTS_SPACE_KEY, Resolved};
    use noctis_core::spaces::{NewTabChoice, Profile, Registry, SidebarMode, Space, SpaceId};

    use super::{Answer, Shown, connect_confirmation, connect_reply};
    use crate::sheet::{Item, Kind, Reply};
    use crate::space::ProfileId;

    const PROFILE: &str = "00000000-0000-4000-8000-0000000000a1";
    const FIRST: &str = "00000000-0000-4000-8000-0000000000b1";
    const AGENTS: &str = "00000000-0000-4000-8000-0000000000b2";

    fn space(id: &str, key: &str, name: &str) -> Space {
        Space {
            id: SpaceId::new(id),
            profile: ProfileId::new(PROFILE),
            name: name.into(),
            key: key.into(),
            new_tab_agent: NewTabChoice::Default,
        }
    }

    fn registry() -> Registry {
        let profile = Profile {
            id: ProfileId::new(PROFILE),
            name: "Main".into(),
            key: "main".into(),
            sidebar: SidebarMode::default(),
        };
        Registry::new(profile, space(FIRST, "space", "Work"))
    }

    fn shown(registry: &Registry) -> Shown {
        Shown::of(registry, &ProfileId::new(PROFILE)).unwrap()
    }

    fn reply(choices: &[usize]) -> Reply {
        Reply {
            answered: true,
            confirmed: true,
            choices: choices.to_vec(),
            ..Reply::default()
        }
    }

    #[test]
    fn the_sheet_grants_nothing_by_key_and_offers_both_spaces() {
        let offers = [shown(&registry())];
        let c = connect_confirmation("Helper", "/usr/bin/helper", &offers, 0);
        assert_eq!(c.kind, Kind::Granting);
        assert!(c.message.contains("/usr/bin/helper"), "{}", c.message);
        let [Item::Radios(radios)] = c.items.as_slice() else {
            panic!("one group of radio buttons: {:?}", c.items);
        };
        assert_eq!(radios.follows, None);
        assert_eq!(radios.groups[0].options.len(), 2);
        assert!(radios.groups[0].options[0].0.contains("Work"));
    }

    #[test]
    fn only_an_offered_choice_is_an_answer() {
        let offers = [shown(&registry())];
        assert!(!connect_reply(&offers, &reply(&[0])).unwrap().agents);
        assert!(connect_reply(&offers, &reply(&[1])).unwrap().agents);
        assert_eq!(connect_reply(&offers, &reply(&[2])), None);
        assert_eq!(connect_reply(&offers, &reply(&[])), None);
        assert_eq!(connect_reply(&offers, &reply(&[0, 1])), None);
        assert_eq!(connect_reply(&offers, &Reply::default()), None);
        // The first space cannot be picked apart from the agents' when it is that space.
        let mut same = offers[0].clone();
        same.agents = Some(same.first.clone());
        assert_eq!(connect_reply(&[same], &reply(&[0])), None);
    }

    #[test]
    fn confirming_counts_only_while_the_program_and_the_spaces_are_as_shown() {
        let mut r = registry();
        let answer = Answer {
            shown: shown(&r),
            agents: false,
        };
        assert_eq!(
            answer.still_stands(&r, true),
            Some(Resolved::Use(SpaceId::new(FIRST)))
        );
        assert_eq!(answer.still_stands(&r, false), None);
        let create = Answer {
            shown: shown(&r),
            agents: true,
        };
        assert_eq!(
            create.still_stands(&r, true),
            Some(Resolved::Create(ProfileId::new(PROFILE)))
        );
        // A space for agents appeared: what was offered as "create" no longer is what was shown.
        r.add_space(space(AGENTS, AGENTS_SPACE_KEY, "Agents"))
            .unwrap();
        assert_eq!(create.still_stands(&r, true), None);
        r.rename_profile(&ProfileId::new(PROFILE), "Other").unwrap();
        assert_eq!(answer.still_stands(&r, true), None);
    }

    #[test]
    fn making_the_agents_space_names_the_program_and_the_profile() {
        let c = super::create_confirmation("Helper", "/usr/bin/helper", "Personal");
        assert_eq!(c.kind, crate::sheet::Kind::Granting);
        assert!(c.message.contains("/usr/bin/helper") && c.message.contains("Personal"));
    }
}
