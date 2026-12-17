// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定の「エージェント」の、レシピの一覧と編集のシート。会話をレシピにするシートと、
//! 実行するときに変数の値を尋ねるシートもここに置く。

use noctis_agent::adapter::AgentKind;
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSPopUpButton, NSStackView,
    NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::agent_prompt_settings::{choice_popup, truncate};
use super::recipes::recipes_changed;
use super::settings_window::Row;
use crate::agent::{self, SessionId};
use crate::agent_recipes::{self, HOUR_INTERVALS, LocalNow, Recipe, Schedule, WEEKDAYS};
use crate::cocoa::button;

/// 一覧の説明に出す、依頼の文の最大の文字数
const DESCRIPTION_MAX_CHARS: usize = 50;

/// 編集のシートの、見出しの幅・欄の幅・1 行の高さ・依頼の文の欄の高さ
const EDITOR_LABEL_WIDTH: f64 = 90.0;
const EDITOR_FIELD_WIDTH: f64 = 320.0;
const EDITOR_ROW_HEIGHT: f64 = 32.0;
const EDITOR_TEXT_HEIGHT: f64 = 96.0;

/// 時刻の「分」で選べる刻み
const MINUTE_STEP: u32 = 5;

/// 選べるエージェント
const KINDS: [AgentKind; 2] = [AgentKind::ClaudeCode, AgentKind::Agy];

/// 「定期実行」のポップアップの項目の数（なし・毎日・毎週・◯ 時間ごと）
const SCHEDULE_CHOICES: usize = 3 + HOUR_INTERVALS.len();

/// 「定期実行」のポップアップの項目の題名
fn schedule_titles() -> Vec<String> {
    let mut titles = vec!["しない".to_owned(), "毎日".to_owned(), "毎週".to_owned()];
    titles.extend(HOUR_INTERVALS.iter().map(|h| format!("{h} 時間ごと")));
    titles
}

/// 「定期実行」のポップアップで選ぶ項目の番号
fn schedule_index(schedule: Schedule) -> usize {
    match schedule {
        Schedule::None => 0,
        Schedule::Daily { .. } => 1,
        Schedule::Weekly { .. } => 2,
        Schedule::Every { hours } => {
            3 + HOUR_INTERVALS.iter().position(|h| *h == hours).unwrap_or(0)
        }
    }
}

/// ポップアップで選んだものから、決めた時刻の実行を作る
fn schedule_from(index: usize, weekday: u32, minute: u32) -> Schedule {
    match index {
        1 => Schedule::Daily { minute },
        2 => Schedule::Weekly { weekday, minute },
        i if (3..SCHEDULE_CHOICES).contains(&i) => Schedule::Every {
            hours: HOUR_INTERVALS[i - 3],
        },
        _ => Schedule::None,
    }
}

/// 一覧に出す説明（スペース・エージェント・いつ実行するか・依頼の文）
fn describe(recipe: &Recipe) -> String {
    let space = crate::space::get(&recipe.space)
        .map_or_else(|| "（削除したスペース）".to_owned(), |s| s.name);
    // 定期実行しないなら、いつ実行するかは書かない
    let when = recipe
        .schedule
        .describe()
        .map_or_default(|w| format!("・{w}"));
    format!(
        "{space}・{}{when}\n{}",
        recipe.kind.title(),
        truncate(&recipe.prompt, DESCRIPTION_MAX_CHARS)
    )
}

/// 行の数を寸法の計算に使う値にする（変数の数は少ないので精度は落ちない）
fn row_count(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

/// 選んだ番号（-1 なら 0）
fn selected(popup: &NSPopUpButton) -> usize {
    usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0)
}

/// 編集のシートの欄
struct EditorFields {
    form: Retained<NSView>,
    name: Retained<NSTextField>,
    prompt: Retained<NSTextField>,
    space: Retained<NSPopUpButton>,
    kind: Retained<NSPopUpButton>,
    schedule: Retained<NSPopUpButton>,
    weekday: Retained<NSPopUpButton>,
    hour: Retained<NSPopUpButton>,
    minute: Retained<NSPopUpButton>,
}

impl EditorFields {
    /// 欄の値からレシピを作る（名前か依頼の文が空なら None）。`base` の ID と実行の印を引き継ぐ
    fn recipe(&self, base: &Recipe, spaces: &[String]) -> Option<Recipe> {
        let name = self.name.stringValue().to_string().trim().to_owned();
        let prompt = self.prompt.stringValue().to_string().trim().to_owned();
        if name.is_empty() || prompt.is_empty() {
            return None;
        }
        let minute = u32::try_from(
            selected(&self.hour) * 60 + selected(&self.minute) * MINUTE_STEP as usize,
        )
        .unwrap_or(0);
        let schedule = schedule_from(
            selected(&self.schedule),
            u32::try_from(selected(&self.weekday)).unwrap_or(0),
            minute,
        );
        // いつ実行するかを変えたら、いまの回は実行済みにする（保存した直後に動かさない）
        let last_slot = if schedule == base.schedule && base.last_slot.is_some() {
            base.last_slot
        } else {
            schedule.slot(LocalNow::current())
        };
        Some(Recipe {
            id: base.id.clone(),
            name,
            prompt,
            space: spaces
                .get(selected(&self.space))
                .cloned()
                .unwrap_or_else(|| base.space.clone()),
            kind: KINDS
                .get(selected(&self.kind))
                .copied()
                .unwrap_or(AgentKind::ClaudeCode),
            schedule,
            last_slot,
        })
    }
}

/// 見出しの文字（右寄せ）を置く
fn add_label(form: &NSView, text: &str, y: f64) {
    let label = NSTextField::labelWithString(&NSString::from_str(text), form.mtm());
    label.setAlignment(NSTextAlignment::Right);
    label.setFrame(NSRect::new(
        NSPoint::new(0.0, y + 4.0),
        NSSize::new(EDITOR_LABEL_WIDTH, 20.0),
    ));
    form.addSubview(&label);
}

/// 名前と依頼の文の欄を置く
fn add_text_fields(
    form: &NSView,
    recipe: &Recipe,
    x: f64,
    name_y: f64,
    prompt_y: f64,
) -> (Retained<NSTextField>, Retained<NSTextField>) {
    let mtm = form.mtm();
    let name = NSTextField::textFieldWithString(&NSString::from_str(&recipe.name), mtm);
    name.setPlaceholderString(Some(&NSString::from_str("朝のニュースのまとめ")));
    name.setFrame(NSRect::new(
        NSPoint::new(x, name_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
    ));
    form.addSubview(&name);
    let prompt = NSTextField::textFieldWithString(&NSString::from_str(&recipe.prompt), mtm);
    prompt.setPlaceholderString(Some(&NSString::from_str(
        "{{話題=Rust}} の今日のニュースを 5 件探して、要点をまとめてください。",
    )));
    prompt.setUsesSingleLineMode(false);
    if let Some(cell) = prompt.cell() {
        cell.setWraps(true);
        cell.setScrollable(false);
    }
    prompt.setFrame(NSRect::new(
        NSPoint::new(x, prompt_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, EDITOR_TEXT_HEIGHT),
    ));
    form.addSubview(&prompt);
    (name, prompt)
}

/// 編集のシートの欄を並べたビュー（`recipe` の値を入れておく）
fn make_editor_fields(recipe: &Recipe, spaces: &[(String, String)]) -> EditorFields {
    let mtm = objc2::MainThreadMarker::new().expect("設定はメインスレッドで開く");
    let height = EDITOR_ROW_HEIGHT * 6.0 + EDITOR_TEXT_HEIGHT + 8.0;
    let width = EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH;
    let form = NSView::initWithFrame(
        NSView::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
    );
    let x = EDITOR_LABEL_WIDTH + 8.0;
    let name_y = height - EDITOR_ROW_HEIGHT;
    let prompt_y = name_y - EDITOR_TEXT_HEIGHT - 8.0;
    let row = |n: f64| prompt_y - EDITOR_ROW_HEIGHT * n;
    add_label(&form, "名前:", name_y);
    add_label(&form, "依頼の文:", prompt_y + EDITOR_TEXT_HEIGHT - 24.0);
    for (n, text) in [
        (1.0, "スペース:"),
        (2.0, "エージェント:"),
        (3.0, "定期実行:"),
        (4.0, "曜日:"),
        (5.0, "時刻:"),
    ] {
        add_label(&form, text, row(n));
    }
    let (name, prompt) = add_text_fields(&form, recipe, x, name_y, prompt_y);
    let popup_frame = |n: f64, offset: f64, w: f64| {
        NSRect::new(NSPoint::new(x - 3.0 + offset, row(n)), NSSize::new(w, 26.0))
    };
    let full = EDITOR_FIELD_WIDTH + 6.0;
    let space_titles: Vec<&str> = spaces.iter().map(|(_, n)| n.as_str()).collect();
    let space_index = spaces
        .iter()
        .position(|(id, _)| *id == recipe.space)
        .unwrap_or(0);
    let space = choice_popup(mtm, &space_titles, space_index, popup_frame(1.0, 0.0, full));
    let kind_index = KINDS.iter().position(|k| *k == recipe.kind).unwrap_or(0);
    let kind = choice_popup(
        mtm,
        &KINDS.map(AgentKind::title),
        kind_index,
        popup_frame(2.0, 0.0, full),
    );
    let titles = schedule_titles();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let schedule = choice_popup(
        mtm,
        &titles,
        schedule_index(recipe.schedule),
        popup_frame(3.0, 0.0, full),
    );
    let (weekday_value, minute_value) = match recipe.schedule {
        Schedule::Daily { minute } => (1, minute),
        Schedule::Weekly { weekday, minute } => (weekday, minute),
        _ => (1, 9 * 60),
    };
    let weekday = choice_popup(
        mtm,
        &WEEKDAYS,
        weekday_value as usize,
        popup_frame(4.0, 0.0, full),
    );
    let hours: Vec<String> = (0..24).map(|h| format!("{h} 時")).collect();
    let hours: Vec<&str> = hours.iter().map(String::as_str).collect();
    let half = (full - 8.0) / 2.0;
    let hour = choice_popup(
        mtm,
        &hours,
        (minute_value / 60) as usize,
        popup_frame(5.0, 0.0, half),
    );
    let minutes: Vec<String> = (0..60 / MINUTE_STEP)
        .map(|m| format!("{:02} 分", m * MINUTE_STEP))
        .collect();
    let minutes: Vec<&str> = minutes.iter().map(String::as_str).collect();
    let minute = choice_popup(
        mtm,
        &minutes,
        ((minute_value % 60) / MINUTE_STEP) as usize,
        popup_frame(5.0, half + 8.0, half),
    );
    for popup in [&space, &kind, &schedule, &weekday, &hour, &minute] {
        form.addSubview(popup);
    }
    EditorFields {
        form,
        name,
        prompt,
        space,
        kind,
        schedule,
        weekday,
        hour,
        minute,
    }
}

/// 依頼を消す
pub(crate) fn delete_recipe(tag: isize) {
    let mut list = agent_recipes::recipes();
    if let Some(index) = usize::try_from(tag).ok().filter(|i| *i < list.len()) {
        list.remove(index);
        agent_recipes::save(list);
        recipes_changed();
    }
}

impl WindowController {
    /// 設定の「エージェント」の、レシピの見出しと行
    pub(super) fn recipe_settings_section(&self) -> (Option<String>, Vec<Row>) {
        let mut rows: Vec<Row> = agent_recipes::recipes()
            .iter()
            .enumerate()
            .map(|(index, recipe)| Row {
                title: recipe.name.clone(),
                description: Some(describe(recipe)),
                control: self.recipe_controls(index),
            })
            .collect();
        rows.push(Row {
            title: "レシピを追加".into(),
            description: Some(
                "依頼の文・スペース・エージェントを保存して、いつでも実行し直せます。\
                 決めた時刻に実行することもできます（noctis を起動している間だけ）。\
                 エージェントのカラムの「…」の「この会話をレシピにする…」からも作れます"
                    .into(),
            ),
            control: self.settings_button("追加…", sel!(addRecipe:)),
        });
        (Some("レシピ".into()), rows)
    }

    /// 一覧の 1 行の、実行・編集・削除のボタン（tag はレシピの番号）
    fn recipe_controls(&self, index: usize) -> Retained<NSView> {
        let mtm = self.mtm();
        let tag = isize::try_from(index).unwrap_or(0);
        let controls = NSStackView::new(mtm);
        controls.setSpacing(6.0);
        for (title, action) in [
            ("実行", sel!(runRecipeAt:)),
            ("編集…", sel!(editRecipe:)),
            ("削除", sel!(deleteRecipe:)),
        ] {
            let control = button(mtm, title, self, action);
            control.setTag(tag);
            controls.addArrangedSubview(&control);
        }
        Retained::into_super(controls)
    }

    /// 一覧の `tag` 番目のレシピの ID
    pub(crate) fn recipe_id_at(tag: isize) -> Option<String> {
        let index = usize::try_from(tag).ok()?;
        agent_recipes::recipes().get(index).map(|r| r.id.clone())
    }

    /// レシピを足すシートを出す
    pub(crate) fn add_recipe(&self) {
        let space = self.current_space().unwrap_or_else(crate::space::first_id);
        let blank = Recipe {
            id: agent_recipes::new_id(),
            name: String::new(),
            prompt: String::new(),
            space,
            kind: AgentKind::ClaudeCode,
            schedule: Schedule::None,
            last_slot: None,
        };
        self.edit_recipe_sheet("レシピを追加", "追加", blank, true);
    }

    /// `tag` 番目のレシピを編集するシートを出す
    pub(crate) fn edit_recipe(&self, tag: isize) {
        let Some(current) = usize::try_from(tag)
            .ok()
            .and_then(|i| agent_recipes::recipes().get(i).cloned())
        else {
            return;
        };
        self.edit_recipe_sheet("レシピを編集", "保存", current, false);
    }

    /// 会話の最初の依頼から、レシピを作るシートを出す（エージェントのカラムの「…」）
    pub(crate) fn save_session_as_recipe(&self, session: SessionId) {
        let Some(summary) = agent::sessions().into_iter().find(|s| s.id == session) else {
            return;
        };
        let first = agent::transcript_json(session)
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["kind"] == "user")
            .and_then(|item| item["text"].as_str().map(str::to_owned))
            .unwrap_or_default();
        let kind = if summary.kind == AgentKind::External {
            AgentKind::ClaudeCode
        } else {
            summary.kind
        };
        let recipe = Recipe {
            id: agent_recipes::new_id(),
            name: truncate(first.lines().next().unwrap_or_default(), 30),
            prompt: first,
            space: summary.space,
            kind,
            schedule: Schedule::None,
            last_slot: None,
        };
        self.edit_recipe_sheet("会話をレシピにする", "保存", recipe, true);
    }

    /// 名前・依頼の文・スペース・エージェント・実行の欄を並べたシート。`new` なら一覧の末尾に足す
    fn edit_recipe_sheet(&self, title: &str, confirm: &str, recipe: Recipe, new: bool) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(
            "依頼の文に {{名前}} か {{名前=既定値}} と書くと、実行するときに値を尋ねます\
             （決めた時刻に実行するときは既定値を使います）。曜日と時刻は、定期実行が「毎日」「毎週」のときに使います。",
        ));
        alert.addButtonWithTitle(&NSString::from_str(confirm));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let spaces: Vec<(String, String)> = crate::space::all()
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect();
        let fields = make_editor_fields(&recipe, &spaces);
        alert.setAccessoryView(Some(&fields.form));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&fields.name));
        let space_ids: Vec<String> = spaces.into_iter().map(|(id, _)| id).collect();
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let Some(saved) = fields.recipe(&recipe, &space_ids) else {
                return;
            };
            if saved.schedule != Schedule::None {
                crate::notifications::request_authorization();
            }
            let mut list = agent_recipes::recipes();
            match list.iter_mut().find(|r| r.id == saved.id) {
                Some(slot) if !new => *slot = saved,
                _ => list.push(saved),
            }
            agent_recipes::save(list);
            recipes_changed();
        });
    }

    /// 実行する前に、依頼の文の変数の値を尋ねる（既定値を入れておく）
    pub(super) fn ask_recipe_variables(
        &self,
        recipe: &Recipe,
        variables: &[(String, String)],
        done: impl Fn(Vec<(String, String)>) + 'static,
    ) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!(
            "レシピ「{}」を実行",
            recipe.name
        )));
        alert.setInformativeText(&NSString::from_str("依頼の文に入れる値を決めてください。"));
        alert.addButtonWithTitle(&NSString::from_str("実行"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let height = EDITOR_ROW_HEIGHT * row_count(variables.len());
        let form = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH, height),
            ),
        );
        let mut fields = Vec::new();
        for (index, (name, default)) in variables.iter().enumerate() {
            let y = height - EDITOR_ROW_HEIGHT * (row_count(index) + 1.0);
            add_label(&form, &format!("{name}:"), y);
            let field = NSTextField::textFieldWithString(&NSString::from_str(default), mtm);
            field.setFrame(NSRect::new(
                NSPoint::new(EDITOR_LABEL_WIDTH + 8.0, y + 2.0),
                NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
            ));
            form.addSubview(&field);
            fields.push((name.clone(), field));
        }
        alert.setAccessoryView(Some(&form));
        alert.layout();
        if let Some((_, first)) = fields.first() {
            alert.window().setInitialFirstResponder(Some(first));
        }
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response == NSAlertFirstButtonReturn {
                done(
                    fields
                        .iter()
                        .map(|(name, field)| (name.clone(), field.stringValue().to_string()))
                        .collect(),
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_popup_round_trip() {
        for schedule in [
            Schedule::None,
            Schedule::Daily { minute: 545 },
            Schedule::Weekly {
                weekday: 3,
                minute: 545,
            },
            Schedule::Every { hours: 6 },
        ] {
            assert_eq!(schedule_from(schedule_index(schedule), 3, 545), schedule);
        }
        assert_eq!(schedule_titles().len(), SCHEDULE_CHOICES);
    }
}
