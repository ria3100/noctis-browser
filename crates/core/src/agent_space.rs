// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The space an external agent's first connection goes to: whether to offer one for agents, and
//! what each choice resolves to.

use crate::spaces::{ProfileId, Registry, Space, SpaceId};

/// Name and key of the space made for agents, the same in every language.
pub const AGENTS_SPACE_NAME: &str = "Agents";
pub const AGENTS_SPACE_KEY: &str = "agents";

/// What decides whether a connection may be offered a space for agents.
#[derive(Clone, Copy, Debug, Default)]
pub struct Request {
    /// The connection names its space (`NOCTIS_CONNECT_SPACE`) or conversation (`NOCTIS_AGENT_SESSION`).
    pub names_target: bool,
    /// The space chosen for external agents in Settings still exists.
    pub space_chosen: bool,
    /// Some program has been allowed to connect.
    pub any_allowed: bool,
}

/// Offered only to a first connection that names nothing, while no space is chosen and some
/// profile has no space for agents yet.
#[must_use]
pub fn offers_agents_space(registry: &Registry, request: Request) -> bool {
    !request.names_target
        && !request.space_chosen
        && !request.any_allowed
        && registry
            .profiles()
            .iter()
            .any(|p| agents_space(registry, &p.id).is_none())
}

/// The profile's space for agents, if it has one.
#[must_use]
pub fn agents_space<'a>(registry: &'a Registry, profile: &'a ProfileId) -> Option<&'a Space> {
    registry
        .spaces_of(profile)
        .find(|s| s.key == AGENTS_SPACE_KEY)
}

/// The two options shown for a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The profile's first space.
    pub first: Space,
    /// The profile's space for agents, or `None` when it would be created.
    pub agents: Option<Space>,
}

#[must_use]
pub fn options(registry: &Registry, profile: &ProfileId) -> Option<Options> {
    let first = registry.spaces_of(profile).next()?.clone();
    let agents = agents_space(registry, profile).cloned();
    Some(Options { first, agents })
}

/// The option allowed, as it was shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Use this space.
    Use(SpaceId),
    /// Make the profile's space for agents.
    Create,
}

impl Options {
    /// The option shown first, or the one for agents when `agents` is picked.
    #[must_use]
    pub fn choice(&self, agents: bool) -> Choice {
        match (&self.agents, agents) {
            (_, false) => Choice::Use(self.first.id.clone()),
            (Some(existing), true) => Choice::Use(existing.id.clone()),
            (None, true) => Choice::Create,
        }
    }
}

/// What a choice comes to, decided again when the answer is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    Use(SpaceId),
    /// Make the space for agents in this profile.
    Create(ProfileId),
}

/// `None` when the space shown is gone or no longer in `profile`, or the profile is gone. A space
/// for agents made while asking to make one is used instead.
#[must_use]
pub fn resolve(registry: &Registry, profile: &ProfileId, choice: &Choice) -> Option<Resolved> {
    match choice {
        Choice::Use(id) => registry
            .space(id)
            .filter(|s| s.profile == *profile)
            .map(|s| Resolved::Use(s.id.clone())),
        Choice::Create => {
            let options = options(registry, profile)?;
            Some(options.agents.map_or_else(
                || Resolved::Create(profile.clone()),
                |agents| Resolved::Use(agents.id),
            ))
        }
    }
}

/// Environment variable naming the space as `<profile key>/<space key>`.
pub const CONNECT_SPACE_VARIABLE: &str = "NOCTIS_CONNECT_SPACE";

/// The profile a `NOCTIS_CONNECT_SPACE` value names with the space key `agents` while that profile
/// has no such space yet, so connecting may create it.
#[must_use]
pub fn creatable_agents_space(registry: &Registry, value: &str) -> Option<ProfileId> {
    let (profile, space) = value.trim().split_once('/')?;
    if space != AGENTS_SPACE_KEY {
        return None;
    }
    let profile = registry.profiles().iter().find(|p| p.key == profile)?;
    agents_space(registry, &profile.id)
        .is_none()
        .then(|| profile.id.clone())
}

/// A choice for the variable shown in Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectTarget {
    Space(SpaceId),
    /// The profile's space for agents, made on the first connection.
    CreateAgents(ProfileId),
}

/// Every space, then the space for agents of each profile without one.
#[must_use]
pub fn connect_targets(registry: &Registry) -> Vec<ConnectTarget> {
    let spaces = registry
        .spaces()
        .iter()
        .map(|s| ConnectTarget::Space(s.id.clone()));
    let creatable = registry
        .profiles()
        .iter()
        .filter(|p| agents_space(registry, &p.id).is_none())
        .map(|p| ConnectTarget::CreateAgents(p.id.clone()));
    spaces.chain(creatable).collect()
}

/// `NOCTIS_CONNECT_SPACE=<profile key>/<space key>` for `target`.
#[must_use]
pub fn connect_line(registry: &Registry, target: &ConnectTarget) -> Option<String> {
    let name = match target {
        ConnectTarget::Space(space) => registry.connect_name(space)?,
        ConnectTarget::CreateAgents(profile) => {
            format!("{}/{AGENTS_SPACE_KEY}", registry.profile(profile)?.key)
        }
    };
    Some(format!("{CONNECT_SPACE_VARIABLE}={name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces::{NewTabChoice, Profile, SidebarMode};

    const P1: &str = "00000000-0000-4000-8000-0000000000a1";
    const P2: &str = "00000000-0000-4000-8000-0000000000a2";
    const S1: &str = "00000000-0000-4000-8000-0000000000b1";
    const S2: &str = "00000000-0000-4000-8000-0000000000b2";
    const S3: &str = "00000000-0000-4000-8000-0000000000b3";
    const P3: &str = "00000000-0000-4000-8000-0000000000a3";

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

    fn registry() -> Registry {
        Registry::new(profile(P1, "main"), space(S1, P1, "space"))
    }

    const FIRST: Request = Request {
        names_target: false,
        space_chosen: false,
        any_allowed: false,
    };

    #[test]
    fn offered_only_to_a_first_connection_naming_nothing() {
        let r = registry();
        assert!(offers_agents_space(&r, FIRST));
        for request in [
            Request {
                names_target: true,
                ..FIRST
            },
            Request {
                space_chosen: true,
                ..FIRST
            },
            Request {
                any_allowed: true,
                ..FIRST
            },
        ] {
            assert!(!offers_agents_space(&r, request), "{request:?}");
        }
    }

    #[test]
    fn not_offered_once_every_profile_has_a_space_for_agents() {
        let mut r = registry();
        r.add_space(space(S2, P1, AGENTS_SPACE_KEY)).unwrap();
        assert!(!offers_agents_space(&r, FIRST));
        r.add_space_with_profile(profile(P2, "work"), space(S3, P2, "code"))
            .unwrap();
        assert!(offers_agents_space(&r, FIRST));
    }

    #[test]
    fn options_name_the_first_space_and_any_space_for_agents() {
        let mut r = registry();
        let p1 = ProfileId::new(P1);
        let shown = options(&r, &p1).unwrap();
        assert_eq!(shown.first.id, SpaceId::new(S1));
        assert_eq!(shown.agents, None);
        assert_eq!(shown.choice(false), Choice::Use(SpaceId::new(S1)));
        assert_eq!(shown.choice(true), Choice::Create);
        assert_eq!(
            resolve(&r, &p1, &Choice::Create),
            Some(Resolved::Create(p1.clone()))
        );
        assert_eq!(
            resolve(&r, &p1, &shown.choice(false)),
            Some(Resolved::Use(SpaceId::new(S1)))
        );

        r.add_space(space(S2, P1, AGENTS_SPACE_KEY)).unwrap();
        let shown = options(&r, &p1).unwrap();
        assert_eq!(shown.choice(true), Choice::Use(SpaceId::new(S2)));
        // Answered after the space was made elsewhere: it is used, not made twice.
        assert_eq!(
            resolve(&r, &p1, &Choice::Create),
            Some(Resolved::Use(SpaceId::new(S2)))
        );
    }

    #[test]
    fn a_profile_gone_before_the_answer_resolves_to_nothing() {
        let r = registry();
        let gone = ProfileId::new(P2);
        assert_eq!(options(&r, &gone), None);
        assert_eq!(resolve(&r, &gone, &Choice::Use(SpaceId::new(S1))), None);
        assert_eq!(resolve(&r, &gone, &Choice::Create), None);
    }

    #[test]
    fn a_space_shown_but_gone_resolves_to_nothing() {
        let mut r = registry();
        let p1 = ProfileId::new(P1);
        r.add_space(space(S2, P1, AGENTS_SPACE_KEY)).unwrap();
        r.add_space(space(S3, P1, "later")).unwrap();
        let shown = options(&r, &p1).unwrap();
        let first = shown.choice(false);
        let agents = shown.choice(true);
        // Removed while asking: nothing, rather than the space now first.
        r.remove_space(&SpaceId::new(S1));
        assert_eq!(options(&r, &p1).unwrap().first.id, SpaceId::new(S2));
        assert_eq!(resolve(&r, &p1, &first), None);
        assert_eq!(
            resolve(&r, &p1, &agents),
            Some(Resolved::Use(SpaceId::new(S2)))
        );
        r.remove_space(&SpaceId::new(S2));
        assert_eq!(resolve(&r, &p1, &agents), None);
        // A space of another profile is not used for this one.
        r.add_space_with_profile(profile(P2, "work"), space(S1, P2, "s1"))
            .unwrap();
        assert_eq!(resolve(&r, &p1, &first), None);
    }

    #[test]
    fn only_a_profile_key_with_agents_may_create() {
        let mut r = registry();
        r.add_space_with_profile(profile(P2, "work"), space(S2, P2, "code"))
            .unwrap();
        assert_eq!(
            creatable_agents_space(&r, "work/agents"),
            Some(ProfileId::new(P2))
        );
        assert_eq!(
            creatable_agents_space(&r, " main/agents "),
            Some(ProfileId::new(P1))
        );
        for value in [
            "nobody/agents",
            "work/agnets",
            "work/Agents",
            "Work/agents",
            "",
            "work",
            "/agents",
            "work/agents/",
            "work//agents",
            "work/agents/x",
        ] {
            assert_eq!(creatable_agents_space(&r, value), None, "{value:?}");
        }
        r.add_space(space(S3, P2, AGENTS_SPACE_KEY)).unwrap();
        assert_eq!(creatable_agents_space(&r, "work/agents"), None, "exists");
    }

    #[test]
    fn targets_list_spaces_then_spaces_to_create() {
        let mut r = registry();
        r.add_space_with_profile(profile(P2, "work"), space(S2, P2, AGENTS_SPACE_KEY))
            .unwrap();
        let targets = connect_targets(&r);
        assert_eq!(
            targets,
            [
                ConnectTarget::Space(SpaceId::new(S1)),
                ConnectTarget::Space(SpaceId::new(S2)),
                ConnectTarget::CreateAgents(ProfileId::new(P1)),
            ]
        );
        let lines: Vec<_> = targets
            .iter()
            .map(|t| connect_line(&r, t).unwrap())
            .collect();
        assert_eq!(
            lines,
            [
                "NOCTIS_CONNECT_SPACE=main/space",
                "NOCTIS_CONNECT_SPACE=work/agents",
                "NOCTIS_CONNECT_SPACE=main/agents",
            ]
        );
        assert_eq!(
            connect_line(&r, &ConnectTarget::CreateAgents(ProfileId::new(P3))),
            None
        );
    }
}
