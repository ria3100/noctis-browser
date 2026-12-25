// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Recipe list and editor sheets in the Agent settings pane, plus the "save conversation as
//! recipe" sheet and the sheet asking for variable values before a run.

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
use super::agent_prompt_settings::{
    EDITOR_FIELD_WIDTH, EDITOR_LABEL_WIDTH, EDITOR_ROW_HEIGHT, EDITOR_TEXT_HEIGHT, choice_popup,
    truncate,
};
use super::command::{Command, set_control_command};
use super::recipes::recipes_changed;
use super::settings_window::{Row, Section};
use crate::agent::{self, SessionId};
use crate::agent_recipes::{self, HOUR_INTERVALS, LocalNow, Recipe, Schedule};
use crate::cocoa::TargetAction as _;
use crate::space::SpaceId;
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::tokens::spacing;

/// Prompt length shown in the list description, in characters.
const DESCRIPTION_MAX_CHARS: usize = 50;

const MINUTE_STEP: u32 = 5;

const KINDS: [AgentKind; 2] = [AgentKind::ClaudeCode, AgentKind::Agy];

/// Never, daily, weekly, plus one entry per hour interval.
const SCHEDULE_CHOICES: usize = 3 + HOUR_INTERVALS.len();

/// Tags of the editor's weekday, hour and minute pop-up buttons.
const TAG_WEEKDAY: isize = 1;
const TAG_HOUR: isize = 2;
const TAG_MINUTE: isize = 3;

/// In the editor, enables the weekday only for weekly runs and the time only for daily and
/// weekly runs.
pub(crate) fn schedule_changed(schedule: &NSPopUpButton) {
    // SAFETY: Reads the superview of a view on the main thread.
    let Some(form) = (unsafe { schedule.superview() }) else {
        return;
    };
    let index = selected(schedule);
    let weekly = schedule_index(Schedule::Weekly {
        weekday: 0,
        minute: 0,
    });
    let daily = schedule_index(Schedule::Daily { minute: 0 });
    for view in &form.subviews() {
        if let Some(popup) = view.downcast_ref::<NSPopUpButton>() {
            match popup.tag() {
                TAG_WEEKDAY => popup.setEnabled(index == weekly),
                TAG_HOUR | TAG_MINUTE => popup.setEnabled(index == daily || index == weekly),
                _ => {}
            }
        }
    }
}

fn schedule_titles() -> Vec<String> {
    let mut titles = vec![
        tr!("recipes-schedule-never"),
        tr!("recipes-schedule-daily"),
        tr!("recipes-schedule-weekly"),
    ];
    titles.extend(
        HOUR_INTERVALS
            .iter()
            .map(|h| tr!("recipes-schedule-every", hours = *h)),
    );
    titles
}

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

fn describe(recipe: &Recipe) -> String {
    let space =
        crate::space::label_of(&recipe.space).unwrap_or_else(|| tr!("recipes-space-removed"));
    let agent = recipe.kind.title();
    let summary = if let Some(schedule) = recipe.schedule.describe() {
        tr!(
            "recipes-summary-scheduled",
            space = space,
            agent = agent,
            schedule = schedule
        )
    } else {
        tr!("recipes-summary", space = space, agent = agent)
    };
    format!(
        "{summary}\n{}",
        truncate(&recipe.prompt, DESCRIPTION_MAX_CHARS)
    )
}

/// A selection of -1 maps to 0.
fn selected(popup: &NSPopUpButton) -> usize {
    usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0)
}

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

/// What the editor holds: the texts, and the chosen index of each pop-up button.
struct RecipeForm {
    name: String,
    prompt: String,
    space: usize,
    kind: usize,
    schedule: usize,
    weekday: usize,
    hour: usize,
    minute: usize,
}

/// The recipe `form` describes, keeping `base`'s ID; `None` if the name or prompt is empty.
fn recipe_from(base: &Recipe, form: &RecipeForm, spaces: &[SpaceId]) -> Option<Recipe> {
    let name = form.name.trim().to_owned();
    let prompt = form.prompt.trim().to_owned();
    if name.is_empty() || prompt.is_empty() {
        return None;
    }
    let minute = u32::try_from(form.hour * 60 + form.minute * MINUTE_STEP as usize).unwrap_or(0);
    let schedule = schedule_from(
        form.schedule,
        u32::try_from(form.weekday).unwrap_or(0),
        minute,
    );
    // When the schedule changes, mark the current slot as done so it doesn't run right after saving.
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
            .get(form.space)
            .cloned()
            .unwrap_or_else(|| base.space.clone()),
        kind: KINDS
            .get(form.kind)
            .copied()
            .unwrap_or(AgentKind::ClaudeCode),
        schedule,
        last_slot,
    })
}

impl EditorFields {
    fn form(&self) -> RecipeForm {
        RecipeForm {
            name: self.name.stringValue().to_string(),
            prompt: self.prompt.stringValue().to_string(),
            space: selected(&self.space),
            kind: selected(&self.kind),
            schedule: selected(&self.schedule),
            weekday: selected(&self.weekday),
            hour: selected(&self.hour),
            minute: selected(&self.minute),
        }
    }
}

/// `list` with `saved` added when `new`, else in place of the recipe with its ID; `None` if that
/// one was deleted meanwhile, which keeps it deleted.
fn with_recipe(mut list: Vec<Recipe>, saved: Recipe, new: bool) -> Option<Vec<Recipe>> {
    match list.iter_mut().find(|r| r.id == saved.id) {
        Some(slot) if !new => *slot = saved,
        None if !new => return None,
        _ => list.push(saved),
    }
    Some(list)
}

/// Saves what the editor opened on `recipe` holds.
fn save_recipe(recipe: &Recipe, form: &RecipeForm, spaces: &[SpaceId], new: bool) {
    let list = agent_recipes::recipes();
    // The scheduler may have run the recipe since the sheet opened.
    let mut base = recipe.clone();
    if !new && let Some(stored) = list.iter().find(|r| r.id == base.id) {
        base.last_slot = stored.last_slot;
    }
    let Some(saved) = recipe_from(&base, form, spaces) else {
        return;
    };
    if saved.schedule != Schedule::None {
        crate::notifications::request_authorization();
    }
    if let Some(list) = with_recipe(list, saved, new) {
        agent_recipes::save(list);
        recipes_changed();
    }
}

/// The hour and minute of day, and the weekday, the editor shows for `recipe`.
fn shown_time(recipe: &Recipe) -> (u32, u32) {
    match recipe.schedule {
        Schedule::Daily { minute } => (1, minute),
        Schedule::Weekly { weekday, minute } => (weekday, minute),
        _ => (1, 9 * 60),
    }
}

fn hour_titles() -> Vec<String> {
    (0..24).map(|h| tr!("recipes-hour", hour = h)).collect()
}

fn minute_titles() -> Vec<String> {
    (0..60 / MINUTE_STEP)
        .map(|m| tr!("recipes-minute", minute = format!("{:02}", m * MINUTE_STEP)))
        .collect()
}

/// The editor as a sheet with a form; `recipe_reply` reads its answer.
fn editor_confirmation(
    title: &str,
    confirm: &str,
    recipe: &Recipe,
    spaces: &[(SpaceId, String)],
) -> crate::sheet::Confirmation {
    let (weekday, minute) = shown_time(recipe);
    let daily = schedule_index(Schedule::Daily { minute: 0 });
    let weekly = schedule_index(Schedule::Weekly {
        weekday: 0,
        minute: 0,
    });
    // The index of the schedule's item: after the two fields, the space and the agent.
    let schedule_item = 4;
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Plain,
        title.to_owned(),
        confirm.to_owned(),
        tr!("recipes-cancel"),
    )
    .message(tr!("recipes-editor-message"))
    .columns()
    .field(
        tr!("recipes-field-name"),
        recipe.name.clone(),
        tr!("recipes-name-placeholder"),
    )
    .titled()
    .required()
    .multiline_field(
        tr!("recipes-field-prompt"),
        recipe.prompt.clone(),
        tr!("recipes-prompt-placeholder"),
    )
    .required()
    .choice(
        tr!("recipes-field-space"),
        spaces.iter().map(|(_, name)| name.clone()).collect(),
        spaces
            .iter()
            .position(|(id, _)| *id == recipe.space)
            .unwrap_or(0),
    )
    .choice(
        tr!("recipes-field-agent"),
        KINDS.map(AgentKind::title).map(str::to_owned).to_vec(),
        KINDS.iter().position(|k| *k == recipe.kind).unwrap_or(0),
    )
    .choice(
        tr!("recipes-field-schedule"),
        schedule_titles(),
        schedule_index(recipe.schedule),
    )
    .choice(
        tr!("recipes-field-weekday"),
        agent_recipes::weekday_names(),
        weekday as usize,
    )
    .enabled_for(schedule_item, &[weekly])
    .choice(
        tr!("recipes-field-time"),
        hour_titles(),
        (minute / 60) as usize,
    )
    .enabled_for(schedule_item, &[daily, weekly])
    .untitled_choice(
        tr!("recipes-field-time"),
        minute_titles(),
        ((minute % 60) / MINUTE_STEP) as usize,
    )
    .inline()
    .enabled_for(schedule_item, &[daily, weekly])
}

/// The form of a confirmed `editor_confirmation`.
fn recipe_reply(reply: &crate::sheet::Reply) -> Option<RecipeForm> {
    let [name, prompt] = reply.texts.as_slice() else {
        return None;
    };
    let [space, kind, schedule, weekday, hour, minute] = *reply.choices.as_slice() else {
        return None;
    };
    reply.confirmed.then(|| RecipeForm {
        name: name.clone(),
        prompt: prompt.clone(),
        space,
        kind,
        schedule,
        weekday,
        hour,
        minute,
    })
}

fn add_label(form: &NSView, text: &str, y: f64) {
    let label = NSTextField::labelWithString(&NSString::from_str(text), form.mtm());
    label.setAlignment(NSTextAlignment::Right);
    label.setFrame(NSRect::new(
        NSPoint::new(0.0, y + 4.0),
        NSSize::new(EDITOR_LABEL_WIDTH, 20.0),
    ));
    form.addSubview(&label);
}

fn add_text_fields(
    form: &NSView,
    recipe: &Recipe,
    x: f64,
    name_y: f64,
    prompt_y: f64,
) -> (Retained<NSTextField>, Retained<NSTextField>) {
    let mtm = form.mtm();
    let name = crate::ui::field::text_field(mtm, &recipe.name);
    name.setPlaceholderString(Some(&NSString::from_str(&tr!("recipes-name-placeholder"))));
    name.setFrame(NSRect::new(
        NSPoint::new(x, name_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
    ));
    form.addSubview(&name);
    let prompt = crate::ui::multiline_field::multiline_field(
        mtm,
        &recipe.prompt,
        &tr!("recipes-prompt-placeholder"),
    );
    prompt.setFrame(NSRect::new(
        NSPoint::new(x, prompt_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, EDITOR_TEXT_HEIGHT),
    ));
    form.addSubview(&prompt);
    (name, prompt)
}

/// The weekday, hour and minute pop-up buttons, tagged for `schedule_changed`; `frame` gives
/// the frame for a row, x offset and width.
fn time_popups(
    recipe: &Recipe,
    popup_frame: &impl Fn(f64, f64, f64) -> NSRect,
) -> [Retained<NSPopUpButton>; 3] {
    let mtm = objc2::MainThreadMarker::new().expect("settings open on the main thread");
    let full = EDITOR_FIELD_WIDTH + 6.0;
    let (weekday_value, minute_value) = shown_time(recipe);
    let weekdays = agent_recipes::weekday_names();
    let weekdays: Vec<&str> = weekdays.iter().map(String::as_str).collect();
    let weekday = choice_popup(
        mtm,
        &weekdays,
        weekday_value as usize,
        popup_frame(4.0, 0.0, full),
    );
    let hours = hour_titles();
    let hours: Vec<&str> = hours.iter().map(String::as_str).collect();
    let half = (full - 8.0) / 2.0;
    let hour = choice_popup(
        mtm,
        &hours,
        (minute_value / 60) as usize,
        popup_frame(5.0, 0.0, half),
    );
    let minutes = minute_titles();
    let minutes: Vec<&str> = minutes.iter().map(String::as_str).collect();
    let minute = choice_popup(
        mtm,
        &minutes,
        ((minute_value % 60) / MINUTE_STEP) as usize,
        popup_frame(5.0, half + 8.0, half),
    );
    weekday.setTag(TAG_WEEKDAY);
    hour.setTag(TAG_HOUR);
    minute.setTag(TAG_MINUTE);
    [weekday, hour, minute]
}

fn make_editor_fields(recipe: &Recipe, spaces: &[(SpaceId, String)]) -> EditorFields {
    let mtm = objc2::MainThreadMarker::new().expect("settings open on the main thread");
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
    add_label(&form, &tr!("recipes-field-name"), name_y);
    add_label(
        &form,
        &tr!("recipes-field-prompt"),
        prompt_y + EDITOR_TEXT_HEIGHT - 24.0,
    );
    for (n, text) in [
        (1.0, tr!("recipes-field-space")),
        (2.0, tr!("recipes-field-agent")),
        (3.0, tr!("recipes-field-schedule")),
        (4.0, tr!("recipes-field-weekday")),
        (5.0, tr!("recipes-field-time")),
    ] {
        add_label(&form, &text, row(n));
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
    let [weekday, hour, minute] = time_popups(recipe, &popup_frame);
    for popup in [&space, &kind, &schedule, &weekday, &hour, &minute] {
        form.addSubview(popup);
    }
    schedule_changed(&schedule);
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

fn delete_recipe(id: &str) {
    let mut list = agent_recipes::recipes();
    let before = list.len();
    list.retain(|r| r.id != id);
    if list.len() != before {
        agent_recipes::save(list);
        recipes_changed();
    }
}

impl WindowController {
    pub(super) fn recipe_settings_section(&self) -> Section {
        let mut rows: Vec<Row> = agent_recipes::recipes()
            .iter()
            .map(|recipe| Row {
                title: recipe.name.clone(),
                description: Some(describe(recipe)),
                help: None,
                reveal: true,
                control: self.recipe_controls(recipe),
            })
            .collect();
        rows.push(Row {
            title: tr!("recipes-add"),
            description: None,
            help: Some(tr!("recipes-add-description")),
            reveal: false,
            control: self.settings_button(&tr!("recipes-add-button"), sel!(addRecipe:)),
        });
        Section::new("recipes", Some(tr!("recipes-heading")), rows)
    }

    /// Run, edit and delete buttons for one row. Run asks for the prompt's variables first when
    /// it has any.
    fn recipe_controls(&self, recipe: &Recipe) -> Retained<NSView> {
        let run = if agent_recipes::variables(&recipe.prompt).is_empty() {
            tr!("recipes-run")
        } else {
            tr!("recipes-run-ask")
        };
        let mtm = self.mtm();
        let controls = NSStackView::new(mtm);
        controls.setSpacing(spacing::STANDARD);
        let id = recipe.id.clone();
        for (kind, title, command) in [
            (
                ButtonKind::Normal,
                run,
                Command::RunRecipe { recipe: id.clone() },
            ),
            (
                ButtonKind::Normal,
                tr!("recipes-edit"),
                Command::EditRecipe { recipe: id.clone() },
            ),
            (
                ButtonKind::Destructive,
                tr!("recipes-delete-ask"),
                Command::DeleteRecipe { recipe: id },
            ),
        ] {
            let control = ui_button(mtm, kind, &title, self, sel!(performCommand:));
            set_control_command(&control, self, &command);
            controls.addArrangedSubview(&control);
        }
        Retained::into_super(controls)
    }

    /// Asks before deleting the recipe at `tag`; Cancel is the default.
    pub(crate) fn confirm_delete_recipe(&self, id: &str) {
        let Some(recipe) = agent_recipes::recipes().into_iter().find(|r| r.id == id) else {
            return;
        };
        let id = recipe.id;
        self.confirm_delete(
            &tr!("recipes-delete-title", name = recipe.name.as_str()),
            &tr!("recipes-delete-message"),
            move || delete_recipe(&id),
        );
    }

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
        self.edit_recipe_sheet(
            &tr!("recipes-add-title"),
            &tr!("recipes-add-confirm"),
            blank,
            true,
        );
    }

    pub(crate) fn edit_recipe(&self, id: &str) {
        let Some(current) = agent_recipes::recipes().into_iter().find(|r| r.id == id) else {
            return;
        };
        self.edit_recipe_sheet(
            &tr!("recipes-edit-title"),
            &tr!("recipes-save"),
            current,
            false,
        );
    }

    /// Opens the recipe sheet prefilled with the conversation's first prompt.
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
        self.edit_recipe_sheet(
            &tr!("recipes-from-conversation-title"),
            &tr!("recipes-save"),
            recipe,
            true,
        );
    }

    /// Appends to the list when `new`.
    fn edit_recipe_sheet(&self, title: &str, confirm: &str, recipe: Recipe, new: bool) {
        let spaces: Vec<(SpaceId, String)> = crate::space::all()
            .into_iter()
            .map(|s| (s.id.clone(), crate::space::space_label(&s)))
            .collect();
        let space_ids: Vec<SpaceId> = spaces.iter().map(|(id, _)| id.clone()).collect();
        if crate::swift_ui::enabled() {
            let confirmation = editor_confirmation(title, confirm, &recipe, &spaces);
            self.confirm(&confirmation, move |reply| {
                if let Some(form) = recipe_reply(&reply) {
                    save_recipe(&recipe, &form, &space_ids, new);
                }
            });
            return;
        }
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(&tr!("recipes-editor-message")));
        let confirm = alert.addButtonWithTitle(&NSString::from_str(confirm));
        crate::ui::add_cancel_button(&alert, &tr!("recipes-cancel"));
        let fields = make_editor_fields(&recipe, &spaces);
        fields
            .schedule
            .set_target_action(self, sel!(recipeScheduleChanged:));
        let watch =
            crate::ui::enable_when_filled(&confirm, &[fields.name.clone(), fields.prompt.clone()]);
        alert.setAccessoryView(Some(&fields.form));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&fields.name));
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let _ = &watch;
            if response == NSAlertFirstButtonReturn {
                save_recipe(&recipe, &fields.form(), &space_ids, new);
            }
        });
    }

    /// Asks for prompt variable values before running, prefilled with defaults.
    pub(super) fn ask_recipe_variables(
        &self,
        recipe: &Recipe,
        variables: &[(String, String)],
        done: impl Fn(Vec<(String, String)>) + 'static,
    ) {
        let names: Vec<String> = variables.iter().map(|(name, _)| name.clone()).collect();
        self.confirm(
            &variables_confirmation(&recipe.name, variables),
            move |reply| {
                if reply.confirmed {
                    done(names.iter().cloned().zip(reply.texts).collect());
                }
            },
        );
    }
}

/// The values of `variables` (names and defaults) of recipe `name`, one titled field apiece;
/// Return runs it.
fn variables_confirmation(
    name: &str,
    variables: &[(String, String)],
) -> crate::sheet::Confirmation {
    variables.iter().fold(
        crate::sheet::Confirmation::new(
            crate::sheet::Kind::Plain,
            tr!("recipes-variables-title", name = name),
            tr!("recipes-run"),
            tr!("recipes-cancel"),
        )
        .message(tr!("recipes-variables-message")),
        |confirmation, (variable, default)| {
            confirmation.titled_field(
                tr!("recipes-variable-label", name = variable.as_str()),
                default.clone(),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_get_a_titled_field_each_with_the_default() {
        let c = variables_confirmation(
            "Digest",
            &[("topic".into(), "rust".into()), ("days".into(), "7".into())],
        );
        let fields = c.fields();
        assert_eq!(fields.len(), 2);
        assert!(fields.iter().all(|f| f.titled));
        assert_eq!(fields[0].text, "rust");
    }

    fn recipe(id: &str) -> Recipe {
        Recipe {
            id: id.into(),
            name: "Digest".into(),
            prompt: "Summarize".into(),
            space: SpaceId::new("a"),
            kind: AgentKind::ClaudeCode,
            schedule: Schedule::None,
            last_slot: None,
        }
    }

    fn form() -> RecipeForm {
        RecipeForm {
            name: " Weekly ".into(),
            prompt: "Read\nthe news".into(),
            space: 1,
            kind: 1,
            schedule: 2,
            weekday: 3,
            hour: 9,
            minute: 1,
        }
    }

    #[test]
    fn the_editor_makes_the_recipe_and_needs_a_name_and_a_prompt() {
        let spaces = [SpaceId::new("a"), SpaceId::new("b")];
        let saved = recipe_from(&recipe("r"), &form(), &spaces).unwrap();
        assert_eq!((saved.id.as_str(), saved.name.as_str()), ("r", "Weekly"));
        assert_eq!(saved.space, spaces[1]);
        assert_eq!(saved.kind, KINDS[1]);
        assert_eq!(
            saved.schedule,
            Schedule::Weekly {
                weekday: 3,
                minute: 545
            }
        );
        for blank in [
            RecipeForm {
                name: " ".into(),
                ..form()
            },
            RecipeForm {
                prompt: "\n".into(),
                ..form()
            },
        ] {
            assert!(recipe_from(&recipe("r"), &blank, &spaces).is_none());
        }
    }

    #[test]
    fn a_recipe_deleted_while_edited_stays_deleted() {
        assert!(with_recipe(vec![recipe("other")], recipe("r"), false).is_none());
        assert_eq!(with_recipe(Vec::new(), recipe("r"), true).unwrap().len(), 1);
    }

    #[test]
    fn the_editor_sheet_answers_with_the_form() {
        let spaces = [(SpaceId::new("a"), "A".to_owned())];
        let c = editor_confirmation("t", "c", &recipe("r"), &spaces);
        assert!(matches!(
            &c.items[4],
            crate::sheet::Item::Choice { options, .. } if options.len() == SCHEDULE_CHOICES
        ));
        let fields = c.fields();
        assert!(fields.iter().all(|f| f.required && f.titled));
        assert!(!fields[0].multiline && fields[1].multiline);
        let reply = crate::sheet::Reply {
            confirmed: true,
            texts: vec!["n".into(), "p".into()],
            choices: vec![0, 1, 2, 3, 4, 5],
            ..Default::default()
        };
        let form = recipe_reply(&reply).unwrap();
        assert_eq!((form.schedule, form.hour, form.minute), (2, 4, 5));
        assert!(recipe_reply(&crate::sheet::Reply::default()).is_none());
    }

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
