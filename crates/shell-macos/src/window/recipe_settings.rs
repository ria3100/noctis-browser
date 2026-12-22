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
use super::recipes::recipes_changed;
use super::settings_window::{Row, Section};
use crate::agent::{self, SessionId};
use crate::agent_recipes::{self, HOUR_INTERVALS, LocalNow, Recipe, Schedule};
use crate::cocoa::{TargetAction as _, button};
use crate::space::SpaceId;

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

/// Converts a row count to f64 for layout; counts are small, so no precision is lost.
fn row_count(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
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

impl EditorFields {
    /// Returns `None` if the name or prompt is empty. Keeps `base`'s ID and last-run slot.
    fn recipe(&self, base: &Recipe, spaces: &[SpaceId]) -> Option<Recipe> {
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
    let name = NSTextField::textFieldWithString(&NSString::from_str(&recipe.name), mtm);
    name.setPlaceholderString(Some(&NSString::from_str(&tr!("recipes-name-placeholder"))));
    name.setFrame(NSRect::new(
        NSPoint::new(x, name_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
    ));
    form.addSubview(&name);
    let prompt = NSTextField::textFieldWithString(&NSString::from_str(&recipe.prompt), mtm);
    prompt.setPlaceholderString(Some(&NSString::from_str(&tr!(
        "recipes-prompt-placeholder"
    ))));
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

/// The weekday, hour and minute pop-up buttons, tagged for `schedule_changed`; `frame` gives
/// the frame for a row, x offset and width.
fn time_popups(
    recipe: &Recipe,
    popup_frame: &impl Fn(f64, f64, f64) -> NSRect,
) -> [Retained<NSPopUpButton>; 3] {
    let mtm = objc2::MainThreadMarker::new().expect("settings open on the main thread");
    let full = EDITOR_FIELD_WIDTH + 6.0;
    let (weekday_value, minute_value) = match recipe.schedule {
        Schedule::Daily { minute } => (1, minute),
        Schedule::Weekly { weekday, minute } => (weekday, minute),
        _ => (1, 9 * 60),
    };
    let weekdays = agent_recipes::weekday_names();
    let weekdays: Vec<&str> = weekdays.iter().map(String::as_str).collect();
    let weekday = choice_popup(
        mtm,
        &weekdays,
        weekday_value as usize,
        popup_frame(4.0, 0.0, full),
    );
    let hours: Vec<String> = (0..24).map(|h| tr!("recipes-hour", hour = h)).collect();
    let hours: Vec<&str> = hours.iter().map(String::as_str).collect();
    let half = (full - 8.0) / 2.0;
    let hour = choice_popup(
        mtm,
        &hours,
        (minute_value / 60) as usize,
        popup_frame(5.0, 0.0, half),
    );
    let minutes: Vec<String> = (0..60 / MINUTE_STEP)
        .map(|m| tr!("recipes-minute", minute = format!("{:02}", m * MINUTE_STEP)))
        .collect();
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
            .enumerate()
            .map(|(index, recipe)| Row {
                title: recipe.name.clone(),
                description: Some(describe(recipe)),
                control: self.recipe_controls(index, recipe),
            })
            .collect();
        rows.push(Row {
            title: tr!("recipes-add"),
            description: Some(tr!("recipes-add-description")),
            control: self.settings_button(&tr!("recipes-add-button"), sel!(addRecipe:)),
        });
        Section::new("recipes", Some(tr!("recipes-heading")), rows)
    }

    /// Run, edit and delete buttons for one row; tag is the recipe index. Run asks for the
    /// prompt's variables first when it has any.
    fn recipe_controls(&self, index: usize, recipe: &Recipe) -> Retained<NSView> {
        let run = if agent_recipes::variables(&recipe.prompt).is_empty() {
            tr!("recipes-run")
        } else {
            tr!("recipes-run-ask")
        };
        let mtm = self.mtm();
        let tag = isize::try_from(index).unwrap_or(0);
        let controls = NSStackView::new(mtm);
        controls.setSpacing(6.0);
        for (title, action) in [
            (run, sel!(runRecipeAt:)),
            (tr!("recipes-edit"), sel!(editRecipe:)),
            (tr!("recipes-delete-ask"), sel!(deleteRecipe:)),
        ] {
            let control = button(mtm, &title, self, action);
            control.setTag(tag);
            controls.addArrangedSubview(&control);
        }
        Retained::into_super(controls)
    }

    /// Asks before deleting the recipe at `tag`; Cancel is the default.
    pub(crate) fn confirm_delete_recipe(&self, tag: isize) {
        let Some(recipe) = usize::try_from(tag)
            .ok()
            .and_then(|i| agent_recipes::recipes().get(i).cloned())
        else {
            return;
        };
        let id = recipe.id;
        self.confirm_delete(
            &tr!("recipes-delete-title", name = recipe.name.as_str()),
            &tr!("recipes-delete-message"),
            move || delete_recipe(&id),
        );
    }

    pub(crate) fn recipe_id_at(tag: isize) -> Option<String> {
        let index = usize::try_from(tag).ok()?;
        agent_recipes::recipes().get(index).map(|r| r.id.clone())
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

    pub(crate) fn edit_recipe(&self, tag: isize) {
        let Some(current) = usize::try_from(tag)
            .ok()
            .and_then(|i| agent_recipes::recipes().get(i).cloned())
        else {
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
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(&tr!("recipes-editor-message")));
        let confirm = alert.addButtonWithTitle(&NSString::from_str(confirm));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("recipes-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let spaces: Vec<(SpaceId, String)> = crate::space::all()
            .into_iter()
            .map(|s| (s.id.clone(), crate::space::space_label(&s)))
            .collect();
        let fields = make_editor_fields(&recipe, &spaces);
        fields
            .schedule
            .set_target_action(self, sel!(recipeScheduleChanged:));
        let watch =
            crate::ui::enable_when_filled(&confirm, &[fields.name.clone(), fields.prompt.clone()]);
        alert.setAccessoryView(Some(&fields.form));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&fields.name));
        let space_ids: Vec<SpaceId> = spaces.into_iter().map(|(id, _)| id).collect();
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let _ = &watch;
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let mut list = agent_recipes::recipes();
            // The scheduler may have run the recipe since the sheet opened.
            let mut base = recipe.clone();
            if !new && let Some(stored) = list.iter().find(|r| r.id == base.id) {
                base.last_slot = stored.last_slot;
            }
            let Some(saved) = fields.recipe(&base, &space_ids) else {
                return;
            };
            if saved.schedule != Schedule::None {
                crate::notifications::request_authorization();
            }
            match list.iter_mut().find(|r| r.id == saved.id) {
                Some(slot) if !new => *slot = saved,
                // Deleted elsewhere while the sheet was open: stays deleted.
                None if !new => return,
                _ => list.push(saved),
            }
            agent_recipes::save(list);
            recipes_changed();
        });
    }

    /// Asks for prompt variable values before running, prefilled with defaults.
    pub(super) fn ask_recipe_variables(
        &self,
        recipe: &Recipe,
        variables: &[(String, String)],
        done: impl Fn(Vec<(String, String)>) + 'static,
    ) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr!(
            "recipes-variables-title",
            name = recipe.name.as_str()
        )));
        alert.setInformativeText(&NSString::from_str(&tr!("recipes-variables-message")));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("recipes-run")));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("recipes-cancel")))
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
            add_label(
                &form,
                &tr!("recipes-variable-label", name = name.as_str()),
                y,
            );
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
