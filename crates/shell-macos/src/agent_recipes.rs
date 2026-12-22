// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Agent recipes: saved requests (prompt, space, agent) that can be re-run.
//! Prompts may contain `{{name}}` or `{{name=default}}` variables; manual runs ask for values,
//! scheduled runs use defaults. Schedules only fire while Noctis is running.
//!
//! The list is shared by all windows and stored as JSON in NSUserDefaults under `AgentRecipes`.

use crate::space::SpaceId;
use std::cell::RefCell;

use noctis_agent::adapter::AgentKind;
use objc2_foundation::{NSDateFormatter, NSTimeZone};
use serde_json::{Value, json};

/// In the space's folder.
const FILE: &str = "recipes.json";
const FORMAT_VERSION: u32 = 1;

const SECONDS_PER_DAY: i64 = 86_400;

/// 1970-01-01 was a Thursday (0 = Sunday).
const EPOCH_WEEKDAY: i64 = 4;

pub(crate) const HOUR_INTERVALS: [u32; 4] = [1, 3, 6, 12];

/// Weekday names in the UI language, starting with Sunday.
pub(crate) fn weekday_names() -> Vec<String> {
    let formatter = NSDateFormatter::new();
    formatter.setLocale(Some(&crate::library::ui_locale()));
    formatter
        .standaloneWeekdaySymbols()
        .iter()
        .map(|name| name.to_string())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Schedule {
    None,
    /// `minute` is minutes after midnight.
    Daily {
        minute: u32,
    },
    /// `weekday`: 0 is Sunday.
    Weekly {
        weekday: u32,
        minute: u32,
    },
    Every {
        hours: u32,
    },
}

impl Schedule {
    fn to_json(self) -> Value {
        match self {
            Self::None => json!({ "kind": "none" }),
            Self::Daily { minute } => json!({ "kind": "daily", "minute": minute }),
            Self::Weekly { weekday, minute } => {
                json!({ "kind": "weekly", "weekday": weekday, "minute": minute })
            }
            Self::Every { hours } => json!({ "kind": "every", "hours": hours }),
        }
    }

    fn from_json(value: &Value) -> Self {
        let number = |key: &str| {
            value[key]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0)
        };
        match value["kind"].as_str() {
            Some("daily") => Self::Daily {
                minute: number("minute") % (24 * 60),
            },
            Some("weekly") => Self::Weekly {
                weekday: number("weekday") % 7,
                minute: number("minute") % (24 * 60),
            },
            Some("every") => Self::Every {
                hours: number("hours").max(1),
            },
            _ => Self::None,
        }
    }

    /// List label such as "daily 9:00"; `None` for manual-only recipes.
    pub(crate) fn describe(self) -> Option<String> {
        let time = |minute: u32| format!("{}:{:02}", minute / 60, minute % 60);
        match self {
            Self::None => None,
            Self::Daily { minute } => Some(tr!("recipes-schedule-daily-at", time = time(minute))),
            Self::Weekly { weekday, minute } => Some(tr!(
                "recipes-schedule-weekly-at",
                weekday = weekday_names()
                    .get(weekday as usize % 7)
                    .cloned()
                    .unwrap_or_default(),
                time = time(minute)
            )),
            Self::Every { hours } => Some(tr!("recipes-schedule-every", hours = hours)),
        }
    }

    /// Identifier of the occurrence due at `now`; a value different from the last run's means a run is due.
    /// Daily/weekly: the most recent scheduled day (days since the Unix epoch). Every N hours: the interval index.
    pub(crate) fn slot(self, now: LocalNow) -> Option<i64> {
        let minute_of_day = i64::from(now.minute_of_day);
        match self {
            Self::None => None,
            Self::Daily { minute } => {
                let back = i64::from(minute_of_day < i64::from(minute));
                Some(now.day - back)
            }
            Self::Weekly { weekday, minute } => {
                let today = (now.day + EPOCH_WEEKDAY).rem_euclid(7);
                let mut back = (today - i64::from(weekday)).rem_euclid(7);
                if back == 0 && minute_of_day < i64::from(minute) {
                    back = 7;
                }
                Some(now.day - back)
            }
            Self::Every { hours } => Some(now.unix.div_euclid(i64::from(hours.max(1)) * 3600)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LocalNow {
    /// Unix seconds.
    pub(crate) unix: i64,
    /// Local days since 1970-01-01.
    pub(crate) day: i64,
    /// Local minutes after midnight.
    pub(crate) minute_of_day: u32,
}

impl LocalNow {
    /// `offset` is the UTC offset in seconds.
    pub(crate) fn new(unix: i64, offset: i64) -> Self {
        let local = unix + offset;
        Self {
            unix,
            day: local.div_euclid(SECONDS_PER_DAY),
            minute_of_day: u32::try_from(local.rem_euclid(SECONDS_PER_DAY) / 60).unwrap_or(0),
        }
    }

    pub(crate) fn current() -> Self {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let offset = i64::try_from(NSTimeZone::localTimeZone().secondsFromGMT()).unwrap_or(0);
        Self::new(unix, offset)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recipe {
    /// Derived from the creation time; unique within the list.
    pub(crate) id: String,
    pub(crate) name: String,
    /// May contain `{{name}}` / `{{name=default}}` variables.
    pub(crate) prompt: String,
    pub(crate) space: SpaceId,
    pub(crate) kind: AgentKind,
    pub(crate) schedule: Schedule,
    /// `Schedule::slot` of the last scheduled run.
    pub(crate) last_slot: Option<i64>,
}

impl Recipe {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "prompt": self.prompt,
            "space": self.space,
            "kind": self.kind.key(),
            "schedule": self.schedule.to_json(),
            "last_slot": self.last_slot,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value[key].as_str().map(str::to_owned);
        Some(Self {
            id: text("id")?,
            name: text("name")?,
            prompt: text("prompt").unwrap_or_default(),
            space: SpaceId::new(text("space")?),
            kind: value["kind"]
                .as_str()
                .and_then(AgentKind::from_key)
                .filter(|k| *k != AgentKind::External)
                .unwrap_or(AgentKind::ClaudeCode),
            schedule: Schedule::from_json(&value["schedule"]),
            last_slot: value["last_slot"].as_i64(),
        })
    }
}

pub(crate) fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("r{nanos:x}")
}

pub(crate) fn variables(prompt: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for body in placeholders(prompt) {
        let (name, default) = split_placeholder(body);
        if !name.is_empty() && !found.iter().any(|(n, _)| n == name) {
            found.push((name.to_owned(), default.to_owned()));
        }
    }
    found
}

pub(crate) fn fill(prompt: &str, values: &[(String, String)]) -> String {
    // The default is the one given at the variable's first occurrence.
    let defaults = variables(prompt);
    let mut out = String::with_capacity(prompt.len());
    let mut rest = prompt;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start..].find("}}").map(|e| start + e) else {
            break;
        };
        out.push_str(&rest[..start]);
        let (name, default) = split_placeholder(&rest[start + 2..end]);
        if name.is_empty() {
            out.push_str(&rest[start..end + 2]);
        } else {
            let fallback = defaults
                .iter()
                .find(|(n, _)| n == name)
                .map_or(default, |(_, d)| d.as_str());
            let value = values
                .iter()
                .find(|(n, _)| n == name)
                .map_or(fallback, |(_, v)| v.as_str());
            out.push_str(value);
        }
        rest = &rest[end + 2..];
    }
    out.push_str(rest);
    out
}

fn placeholders(prompt: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = prompt;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start..].find("}}").map(|e| start + e) else {
            break;
        };
        found.push(&rest[start + 2..end]);
        rest = &rest[end + 2..];
    }
    found
}

fn split_placeholder(body: &str) -> (&str, &str) {
    match body.split_once('=') {
        Some((name, default)) => (name.trim(), default.trim()),
        None => (body.trim(), ""),
    }
}

pub(crate) fn parse_recipes(data: &Value) -> Vec<Recipe> {
    data.as_array()
        .into_iter()
        .flatten()
        .filter_map(Recipe::from_json)
        .collect()
}

pub(crate) fn format_recipes(recipes: &[Recipe]) -> Value {
    Value::Array(recipes.iter().map(Recipe::to_json).collect())
}

thread_local! {
    /// Loaded once; in a temporary profile it starts empty and is never persisted.
    static RECIPES: RefCell<Option<Vec<Recipe>>> = const { RefCell::new(None) };
}

/// Every space's recipes, oldest first.
pub(crate) fn recipes() -> Vec<Recipe> {
    RECIPES.with(|cell| cell.borrow_mut().get_or_insert_with(load).clone())
}

fn load() -> Vec<Recipe> {
    let mut list: Vec<Recipe> = crate::space::all()
        .into_iter()
        .flat_map(|space| {
            let data = crate::profile::space_file(&space.id, FILE)
                .and_then(|path| crate::profile::read_json(&path, FORMAT_VERSION))
                .unwrap_or_default();
            parse_recipes(&data)
                .into_iter()
                .filter(move |recipe| recipe.space == space.id)
        })
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

/// Writes the files of the spaces whose recipes changed.
pub(crate) fn save(list: Vec<Recipe>) {
    let before = recipes();
    for space in crate::space::all() {
        let of_space = |list: &[Recipe]| -> Vec<Recipe> {
            list.iter()
                .filter(|r| r.space == space.id)
                .cloned()
                .collect()
        };
        let after = of_space(&list);
        if after != of_space(&before)
            && let Some(path) = crate::profile::space_file(&space.id, FILE)
        {
            crate::profile::write_json(&path, FORMAT_VERSION, &format_recipes(&after));
        }
    }
    RECIPES.with(|cell| *cell.borrow_mut() = Some(list));
}

pub(crate) fn update(id: &str, change: impl FnOnce(&mut Recipe)) {
    let mut list = recipes();
    if let Some(recipe) = list.iter_mut().find(|r| r.id == id) {
        change(recipe);
        save(list);
    }
}

/// Forgets a deleted space's recipes (its file goes with its folder).
pub(crate) fn space_removed(space: &SpaceId) {
    RECIPES.with(|cell| {
        if let Some(list) = cell.borrow_mut().as_mut() {
            list.retain(|r| r.space != *space);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(schedule: Schedule) -> Recipe {
        Recipe {
            id: "r1".into(),
            name: "朝のまとめ".into(),
            prompt: "{{話題=Rust}} のニュースをまとめて".into(),
            space: SpaceId::new("s1"),
            kind: AgentKind::Agy,
            schedule,
            last_slot: Some(3),
        }
    }

    #[test]
    fn round_trip() {
        let list = vec![
            recipe(Schedule::None),
            recipe(Schedule::Daily { minute: 540 }),
            recipe(Schedule::Weekly {
                weekday: 1,
                minute: 600,
            }),
            recipe(Schedule::Every { hours: 6 }),
        ];
        assert_eq!(parse_recipes(&format_recipes(&list)), list);
        assert_eq!(parse_recipes(&json!([{ "name": "x" }, 3])), Vec::new());
    }

    #[test]
    fn variables_and_fill() {
        let prompt = "{{話題=Rust}} と {{期間}} の {{話題}} をまとめて {{}}";
        assert_eq!(
            variables(prompt),
            vec![
                ("話題".to_owned(), "Rust".to_owned()),
                ("期間".to_owned(), String::new())
            ]
        );
        let values = vec![("期間".to_owned(), "今週".to_owned())];
        assert_eq!(
            fill(prompt, &values),
            "Rust と 今週 の Rust をまとめて {{}}"
        );
        assert_eq!(fill("閉じない {{名前", &[]), "閉じない {{名前");
    }

    #[test]
    fn daily_slot_changes_at_the_time() {
        // 2026-12-17 (Thursday) is day 20_804 since 1970-01-01.
        let day = 20_804;
        let at = |minute: u32| LocalNow {
            unix: day * SECONDS_PER_DAY + i64::from(minute) * 60,
            day,
            minute_of_day: minute,
        };
        let daily = Schedule::Daily { minute: 9 * 60 };
        assert_eq!(daily.slot(at(8 * 60 + 59)), Some(day - 1));
        assert_eq!(daily.slot(at(9 * 60)), Some(day));
    }

    #[test]
    fn weekly_slot_uses_the_last_weekday() {
        let day = 20_804;
        assert_eq!(
            (day + EPOCH_WEEKDAY).rem_euclid(7),
            4,
            "2026-12-17 is a Thursday"
        );
        let at = |minute: u32| LocalNow {
            unix: 0,
            day,
            minute_of_day: minute,
        };
        // Monday 10:00 -> 3 days ago.
        let monday = Schedule::Weekly {
            weekday: 1,
            minute: 600,
        };
        assert_eq!(monday.slot(at(0)), Some(day - 3));
        // Thursday 10:00 -> a week ago before 10:00, today from 10:00.
        let thursday = Schedule::Weekly {
            weekday: 4,
            minute: 600,
        };
        assert_eq!(thursday.slot(at(599)), Some(day - 7));
        assert_eq!(thursday.slot(at(600)), Some(day));
    }

    #[test]
    fn local_now_applies_offset() {
        // UTC 2026-12-17 00:30 is 09:30 at +9 hours.
        let unix = 20_804 * SECONDS_PER_DAY + 30 * 60;
        let now = LocalNow::new(unix, 9 * 3600);
        assert_eq!(now.day, 20_804);
        assert_eq!(now.minute_of_day, 9 * 60 + 30);
        assert_eq!(
            Schedule::Every { hours: 6 }.slot(now),
            Some(unix / (6 * 3600))
        );
    }

    #[test]
    fn describes_schedule() {
        assert_eq!(Schedule::None.describe(), None);
        assert_eq!(
            Schedule::Weekly {
                weekday: 1,
                minute: 545
            }
            .describe()
            .as_deref(),
            Some("Every Monday at 9:05")
        );
    }
}
