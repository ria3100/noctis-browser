// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェント・レシピ。うまくいった依頼（依頼の文・スペース・エージェント）を保存して、実行し直す。
//! 依頼の文には `{{名前}}` か `{{名前=既定値}}` の変数を書ける（手で実行するときに値を尋ね、
//! 決めた時刻に実行するときは既定値を使う）。決めた時刻の実行は noctis を起動している間だけ。
//!
//! 一覧はすべてのウィンドウで共通で、NSUserDefaults の `AgentRecipes` に JSON で保存する。

use std::cell::RefCell;

use noctis_agent::adapter::AgentKind;
use objc2_foundation::{NSString, NSTimeZone, NSUserDefaults};
use serde_json::{Value, json};

/// 保存する NSUserDefaults のキー
const DEFAULTS_KEY: &str = "AgentRecipes";

/// 1 日の秒数
const SECONDS_PER_DAY: i64 = 86_400;

/// 1970-01-01 の曜日（0 が日曜。木曜）
const EPOCH_WEEKDAY: i64 = 4;

/// 「◯ 時間ごと」で選べる間隔
pub(crate) const HOUR_INTERVALS: [u32; 4] = [1, 3, 6, 12];

/// 曜日の名前（0 が日曜）
pub(crate) const WEEKDAYS: [&str; 7] = [
    "日曜日",
    "月曜日",
    "火曜日",
    "水曜日",
    "木曜日",
    "金曜日",
    "土曜日",
];

/// 決めた時刻の実行
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Schedule {
    /// 手で実行するだけ
    None,
    /// 毎日 `minute`（0 時からの分）に
    Daily { minute: u32 },
    /// 毎週 `weekday`（0 が日曜）の `minute` に
    Weekly { weekday: u32, minute: u32 },
    /// `hours` 時間ごとに
    Every { hours: u32 },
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

    /// 一覧に出す説明（「毎日 9:00」など。手で実行するだけなら None）
    pub(crate) fn describe(self) -> Option<String> {
        let time = |minute: u32| format!("{}:{:02}", minute / 60, minute % 60);
        match self {
            Self::None => None,
            Self::Daily { minute } => Some(format!("毎日 {}", time(minute))),
            Self::Weekly { weekday, minute } => Some(format!(
                "毎週{} {}",
                WEEKDAYS[weekday as usize % 7],
                time(minute)
            )),
            Self::Every { hours } => Some(format!("{hours} 時間ごと")),
        }
    }

    /// いま（`now`）の回の印。前に実行した回の印と違えば、実行する時刻を過ぎている。
    /// 毎日・毎週は、いちばん近い過去の予定の日（UNIX 時間からの日数）、◯ 時間ごとは区切りの番号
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

/// 時刻の判定に使う、いまの時刻（地域の時刻）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LocalNow {
    /// UNIX 時間（秒）
    pub(crate) unix: i64,
    /// 地域の時刻での、1970-01-01 からの日数
    pub(crate) day: i64,
    /// 地域の時刻での、0 時からの分
    pub(crate) minute_of_day: u32,
}

impl LocalNow {
    /// UNIX 時間と、UTC からの時差（秒）から作る
    pub(crate) fn new(unix: i64, offset: i64) -> Self {
        let local = unix + offset;
        Self {
            unix,
            day: local.div_euclid(SECONDS_PER_DAY),
            minute_of_day: u32::try_from(local.rem_euclid(SECONDS_PER_DAY) / 60).unwrap_or(0),
        }
    }

    /// いま
    pub(crate) fn current() -> Self {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        let offset = i64::try_from(NSTimeZone::localTimeZone().secondsFromGMT()).unwrap_or(0);
        Self::new(unix, offset)
    }
}

/// 1 つのレシピ
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Recipe {
    /// 保存の ID（作った時刻から作る。一覧の中で一意）
    pub(crate) id: String,
    pub(crate) name: String,
    /// 依頼の文（`{{名前}}`・`{{名前=既定値}}` の変数を含められる）
    pub(crate) prompt: String,
    /// 実行するスペースの ID
    pub(crate) space: String,
    pub(crate) kind: AgentKind,
    pub(crate) schedule: Schedule,
    /// 前に決めた時刻で実行した回の印（`Schedule::slot`）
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
            space: text("space")?,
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

/// 新しいレシピの ID
pub(crate) fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("r{nanos:x}")
}

/// 依頼の文の変数（名前と既定値）。同じ名前は 1 つにまとめる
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

/// 依頼の文の変数を、`values`（名前と値）で置き換える。値がない変数は既定値にする
pub(crate) fn fill(prompt: &str, values: &[(String, String)]) -> String {
    // 既定値は、その変数が最初に出てきたところで決めたもの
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

/// `{{` と `}}` の間の文字列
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

/// `名前=既定値` を分ける（前後の空白は除く）
fn split_placeholder(body: &str) -> (&str, &str) {
    match body.split_once('=') {
        Some((name, default)) => (name.trim(), default.trim()),
        None => (body.trim(), ""),
    }
}

/// 保存した JSON を読む（壊れた項目は飛ばす）
pub(crate) fn parse_recipes(json: &str) -> Vec<Recipe> {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(Recipe::from_json)
        .collect()
}

/// 保存する JSON
pub(crate) fn format_recipes(recipes: &[Recipe]) -> String {
    Value::Array(recipes.iter().map(Recipe::to_json).collect()).to_string()
}

thread_local! {
    /// 読み込んだ一覧（初めて使うときに NSUserDefaults から読む）
    static RECIPES: RefCell<Option<Vec<Recipe>>> = const { RefCell::new(None) };
}

/// レシピの一覧
pub(crate) fn recipes() -> Vec<Recipe> {
    RECIPES.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                NSUserDefaults::standardUserDefaults()
                    .stringForKey(&NSString::from_str(DEFAULTS_KEY))
                    .map_or_default(|s| parse_recipes(&s.to_string()))
            })
            .clone()
    })
}

/// 一覧を保存する
pub(crate) fn save(recipes: Vec<Recipe>) {
    let json = format_recipes(&recipes);
    RECIPES.with(|cell| *cell.borrow_mut() = Some(recipes));
    // SAFETY: NSString は NSUserDefaults に保存できる値（プロパティリストの型）
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&json)),
            &NSString::from_str(DEFAULTS_KEY),
        );
    }
}

/// `id` のレシピを `change` で変えて保存する（なければ何もしない）
pub(crate) fn update(id: &str, change: impl FnOnce(&mut Recipe)) {
    let mut list = recipes();
    if let Some(recipe) = list.iter_mut().find(|r| r.id == id) {
        change(recipe);
        save(list);
    }
}

/// スペースを消した。そのスペースのレシピも消す
pub(crate) fn space_removed(space: &str) {
    let list = recipes();
    if list.iter().any(|r| r.space == space) {
        save(list.into_iter().filter(|r| r.space != space).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(schedule: Schedule) -> Recipe {
        Recipe {
            id: "r1".into(),
            name: "朝のまとめ".into(),
            prompt: "{{話題=Rust}} のニュースをまとめて".into(),
            space: "s1".into(),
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
        assert_eq!(parse_recipes("[{\"name\":\"x\"}, 3]"), Vec::new());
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
        // 2026-12-17（木）は 1970-01-01 から 20_804 日目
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
        assert_eq!((day + EPOCH_WEEKDAY).rem_euclid(7), 4, "2026-12-17 は木曜");
        let at = |minute: u32| LocalNow {
            unix: 0,
            day,
            minute_of_day: minute,
        };
        // 月曜 10:00 → 3 日前
        let monday = Schedule::Weekly {
            weekday: 1,
            minute: 600,
        };
        assert_eq!(monday.slot(at(0)), Some(day - 3));
        // 木曜 10:00 → 10:00 前なら 1 週間前、過ぎたら今日
        let thursday = Schedule::Weekly {
            weekday: 4,
            minute: 600,
        };
        assert_eq!(thursday.slot(at(599)), Some(day - 7));
        assert_eq!(thursday.slot(at(600)), Some(day));
    }

    #[test]
    fn local_now_applies_offset() {
        // UTC 2026-12-17 00:30 は、日本時間（+9 時間）で 09:30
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
            Some("毎週月曜日 9:05")
        );
    }
}
