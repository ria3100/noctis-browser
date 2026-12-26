// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The agent settings pane's values for the Swift screen, read from the same places as the
//! AppKit pane. Wording stays in Swift; only names, paths and IDs are passed.

use noctis_core::agent_space::{AGENTS_SPACE_NAME, ConnectTarget, connect_line, connect_targets};

use super::command::client_key;
use crate::agent::client_config::{self, Client};
use crate::agent::clients;
use crate::agent_prompts::{self, PromptDelivery, PromptTarget};
use crate::agent_recipes::{self, Schedule};
use crate::swift_ui::contract::{
    AgentClientRow, AgentClientState, AgentSettingsSnapshot, ApprovedClientRow, ConnectTargetKind,
    ConnectTargetRow, QuickPromptDelivery, QuickPromptRow, QuickPromptTarget, RecipeRow,
    RecipeSchedule, SpaceChoice,
};

pub(crate) fn snapshot(clients: Vec<AgentClientRow>) -> AgentSettingsSnapshot {
    let spaces = crate::space::all();
    let default_space = clients::default_space();
    let (targets, lines) = crate::space::read_registry(|r| {
        let targets = connect_targets(r);
        let lines: Vec<String> = targets
            .iter()
            .map(|t| connect_line(r, t).unwrap_or_default())
            .collect();
        (targets, lines)
    });
    let several = crate::space::has_several_profiles();
    let connect_target = targets
        .iter()
        .position(|t| *t == ConnectTarget::Space(default_space.clone()))
        .unwrap_or(0);
    AgentSettingsSnapshot {
        confirms_risky_only: super::settings::agent_confirms_risky_only(),
        connections_allowed: super::settings::agent_connections_allowed(),
        spaces: spaces
            .iter()
            .map(|space| SpaceChoice {
                id: space.id.as_str().to_owned(),
                label: crate::space::space_label(space),
            })
            .collect(),
        default_space: default_space.as_str().to_owned(),
        connect_targets: targets
            .into_iter()
            .zip(lines)
            .map(|(target, line)| ConnectTargetRow {
                key: match &target {
                    ConnectTarget::Space(id) => id.as_str().to_owned(),
                    ConnectTarget::CreateAgents(profile) => format!("create:{profile}"),
                },
                target: match target {
                    ConnectTarget::Space(id) => ConnectTargetKind::Space {
                        label: crate::space::label_of(&id).unwrap_or_default(),
                    },
                    ConnectTarget::CreateAgents(profile) => ConnectTargetKind::CreateAgents {
                        space: AGENTS_SPACE_NAME.to_owned(),
                        profile_name: several.then(|| crate::space::profile_name(&profile)),
                    },
                },
                line,
            })
            .collect(),
        connect_target: u32::try_from(connect_target).unwrap_or(0),
        test_build: crate::profile::is_test_build(),
        clients,
        approved: clients::approved()
            .into_iter()
            .map(|approved| ApprovedClientRow {
                space_label: spaces
                    .iter()
                    .find(|s| s.id == approved.space)
                    .map(crate::space::space_label),
                key: approved.key,
                name: approved.name,
                path: approved.path,
                space: approved.space.as_str().to_owned(),
            })
            .collect(),
        prompts: prompt_rows(),
        recipes: recipe_rows(),
    }
}

fn prompt_rows() -> Vec<QuickPromptRow> {
    agent_prompts::prompts()
        .into_iter()
        .map(|prompt| QuickPromptRow {
            id: prompt.id,
            name: prompt.name,
            text: prompt.text,
            target: match prompt.target {
                PromptTarget::Page => QuickPromptTarget::Page,
                PromptTarget::PageAndOther => QuickPromptTarget::PageAndOther,
                PromptTarget::SpaceTabs => QuickPromptTarget::SpaceTabs,
                PromptTarget::None => QuickPromptTarget::None,
            },
            delivery: match prompt.delivery {
                PromptDelivery::Send => QuickPromptDelivery::Send,
                PromptDelivery::Insert => QuickPromptDelivery::Insert,
            },
        })
        .collect()
}

fn row_schedule(schedule: Schedule) -> RecipeSchedule {
    match schedule {
        Schedule::None => RecipeSchedule::None,
        Schedule::Daily { minute } => RecipeSchedule::Daily { minute },
        Schedule::Weekly { weekday, minute } => RecipeSchedule::Weekly {
            weekday_name: agent_recipes::weekday_names()
                .get(weekday as usize % 7)
                .cloned()
                .unwrap_or_default(),
            minute,
        },
        Schedule::Every { hours } => RecipeSchedule::Every { hours },
    }
}

fn recipe_rows() -> Vec<RecipeRow> {
    agent_recipes::recipes()
        .into_iter()
        .map(|recipe| RecipeRow {
            asks_variables: !agent_recipes::variables(&recipe.prompt).is_empty(),
            space_label: crate::space::label_of(&recipe.space),
            agent: recipe.kind.title().to_owned(),
            schedule: row_schedule(recipe.schedule),
            id: recipe.id,
            name: recipe.name,
            prompt: recipe.prompt,
        })
        .collect()
}

/// Whether each external agent's settings file registers Noctis; reads every file.
pub(crate) fn client_rows() -> Vec<AgentClientRow> {
    let bridge = crate::agent::bridge_path();
    Client::ALL
        .iter()
        .map(|&client| AgentClientRow {
            key: client_key(client),
            title: client.title().to_owned(),
            location: client.location(),
            state: match client_config::registered(client) {
                Some(path) if Some(&path) == bridge.as_ref() => AgentClientState::Registered,
                Some(_) => AgentClientState::RegisteredElsewhere,
                None => AgentClientState::NotRegistered,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weekly_recipe_names_its_day() {
        let weekly = row_schedule(Schedule::Weekly {
            weekday: 1,
            minute: 545,
        });
        assert!(matches!(
            weekly,
            RecipeSchedule::Weekly { weekday_name, minute: 545 } if weekday_name == "Monday"
        ));
    }
}
