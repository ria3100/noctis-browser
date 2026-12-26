// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Quick prompt list and editor sheet in the "agent" settings.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{NSControl, NSStackView, NSView};

use super::WindowController;
use super::command::{Command, set_control_command};
use super::settings_window::{Pane, Row, Section};
use crate::agent_prompts::{self, PromptDelivery, PromptTarget, QuickPrompt};
use crate::sheet::{Confirmation, Kind};
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::icon_button::IconButton;
use crate::ui::tokens::spacing;

const DESCRIPTION_MAX_CHARS: usize = 60;

pub(super) fn truncate(text: &str, max: usize) -> String {
    let flat = text.replace('\n', " ");
    if flat.chars().count() <= max {
        flat
    } else {
        format!("{}…", flat.chars().take(max).collect::<String>())
    }
}

/// Syncs open "agent" settings and the agent column buttons after quick prompts change.
fn prompts_changed() {
    for controller in super::all_controllers() {
        controller.refresh_settings_pane(Pane::Agent);
        if let Some(panel) = controller.chat_panel() {
            panel.refresh_prompts();
        }
    }
}

pub(crate) fn move_prompt(id: &str, up: bool) {
    agent_prompts::save(agent_prompts::moved(agent_prompts::prompts(), id, up));
    prompts_changed();
}

fn delete_prompt(id: &str) {
    let mut prompts = agent_prompts::prompts();
    let before = prompts.len();
    prompts.retain(|p| p.id != id);
    if prompts.len() != before {
        agent_prompts::save(prompts);
        prompts_changed();
    }
}

/// The quick prompt the editor's texts and chosen indices describe; `None` if the name or text
/// is empty. Its ID is new: saving an edit keeps the old one.
fn prompt_from(name: &str, text: &str, target: usize, delivery: usize) -> Option<QuickPrompt> {
    let (name, text) = (name.trim(), text.trim());
    if name.is_empty() || text.is_empty() {
        return None;
    }
    Some(QuickPrompt {
        id: agent_prompts::new_id(),
        name: name.to_owned(),
        text: text.to_owned(),
        target: PromptTarget::ALL
            .get(target)
            .copied()
            .unwrap_or(PromptTarget::Page),
        delivery: PromptDelivery::ALL
            .get(delivery)
            .copied()
            .unwrap_or(PromptDelivery::Send),
    })
}

/// The editor as a sheet with a form; `prompt_reply` reads its answer.
fn editor_confirmation(title: &str, confirm: &str, prompt: &QuickPrompt) -> Confirmation {
    Confirmation::new(
        Kind::Plain,
        title.to_owned(),
        confirm.to_owned(),
        tr!("agent-cancel"),
    )
    .message(tr!("agent-prompts-editor-message"))
    .columns()
    .field(
        tr!("agent-prompts-name-label"),
        prompt.name.clone(),
        tr!("agent-prompts-name-placeholder"),
    )
    .titled()
    .required()
    .multiline_field(
        tr!("agent-prompts-text-label"),
        prompt.text.clone(),
        tr!("agent-prompts-text-placeholder"),
    )
    .required()
    .choice(
        tr!("agent-prompts-target-label"),
        PromptTarget::ALL
            .map(PromptTarget::title)
            .iter()
            .map(ToString::to_string)
            .collect(),
        PromptTarget::ALL
            .iter()
            .position(|t| *t == prompt.target)
            .unwrap_or(0),
    )
    .choice(
        tr!("agent-prompts-delivery-label"),
        PromptDelivery::ALL
            .map(PromptDelivery::title)
            .iter()
            .map(ToString::to_string)
            .collect(),
        PromptDelivery::ALL
            .iter()
            .position(|d| *d == prompt.delivery)
            .unwrap_or(0),
    )
}

/// The quick prompt of a confirmed `editor_confirmation`.
fn prompt_reply(reply: &crate::sheet::Reply) -> Option<QuickPrompt> {
    let ([name, text], [target, delivery]) = (reply.texts.as_slice(), reply.choices.as_slice())
    else {
        return None;
    };
    reply
        .confirmed
        .then(|| prompt_from(name, text, *target, *delivery))
        .flatten()
}

impl WindowController {
    /// Confirmation, external agents, then the lists that grow: quick prompts and recipes.
    pub(super) fn agent_settings_sections(&self) -> Vec<Section> {
        let prompts = agent_prompts::prompts();
        let last = prompts.len().saturating_sub(1);
        let mut rows: Vec<Row> = prompts
            .iter()
            .enumerate()
            .map(|(index, prompt)| Row {
                title: prompt.name.clone(),
                description: Some(tr!(
                    "agent-prompts-row-description",
                    text = truncate(&prompt.text, DESCRIPTION_MAX_CHARS),
                    target = prompt.target.title(),
                    delivery = prompt.delivery.title()
                )),
                help: None,
                reveal: true,
                control: self.agent_prompt_controls(&prompt.id, index, last),
            })
            .collect();
        rows.push(Row {
            title: tr!("agent-prompts-add"),
            description: None,
            help: Some(tr!("agent-prompts-add-description")),
            reveal: false,
            control: self.settings_button(&tr!("agent-prompts-add-button"), sel!(addAgentPrompt:)),
        });
        let confirm = [
            tr!("settings-agent-confirm-site"),
            tr!("settings-agent-confirm-risky"),
        ];
        vec![
            Section::new(
                "safety",
                Some(tr!("settings-heading-safety")),
                vec![Row {
                    title: tr!("settings-agent-confirm"),
                    description: Some(tr!("settings-agent-confirm-note")),
                    help: Some(tr!("settings-agent-confirm-description")),
                    reveal: false,
                    control: self.settings_popup(
                        &[(confirm[0].as_str(), 0), (confirm[1].as_str(), 1)],
                        usize::from(super::settings::agent_confirms_risky_only()),
                        sel!(agentConfirmChanged:),
                    ),
                }],
            ),
            self.agent_client_settings_section(),
            Section::new("prompts", Some(tr!("agent-prompts")), rows),
            self.recipe_settings_section(),
        ]
    }

    /// Up, down, edit and delete buttons for prompt `id`, the `index`th of `last + 1`.
    fn agent_prompt_controls(&self, id: &str, index: usize, last: usize) -> Retained<NSView> {
        let mtm = self.mtm();
        let command = |command: Command, control: &NSControl| {
            set_control_command(control, self, &command);
        };
        let controls = NSStackView::new(mtm);
        controls.setSpacing(spacing::STANDARD);
        let up = IconButton::new(
            mtm,
            &tr!("agent-prompts-move-up"),
            self,
            sel!(performCommand:),
        );
        up.setImage(
            crate::ui::symbol_image("chevron.up", &tr!("agent-prompts-move-up")).as_deref(),
        );
        for side in [up.widthAnchor(), up.heightAnchor()] {
            side.constraintEqualToConstant(crate::ui::icon_button::SIZE)
                .setActive(true);
        }
        command(
            Command::MoveQuickPrompt {
                prompt: id.to_owned(),
                up: true,
            },
            &up,
        );
        up.setEnabled(index > 0);
        let down = IconButton::new(
            mtm,
            &tr!("agent-prompts-move-down"),
            self,
            sel!(performCommand:),
        );
        down.setImage(
            crate::ui::symbol_image("chevron.down", &tr!("agent-prompts-move-down")).as_deref(),
        );
        for side in [down.widthAnchor(), down.heightAnchor()] {
            side.constraintEqualToConstant(crate::ui::icon_button::SIZE)
                .setActive(true);
        }
        command(
            Command::MoveQuickPrompt {
                prompt: id.to_owned(),
                up: false,
            },
            &down,
        );
        down.setEnabled(index < last);
        let edit = ui_button(
            mtm,
            ButtonKind::Normal,
            &tr!("agent-prompts-edit-button"),
            self,
            sel!(performCommand:),
        );
        command(
            Command::EditQuickPrompt {
                prompt: id.to_owned(),
            },
            &edit,
        );
        let delete = ui_button(
            mtm,
            ButtonKind::Destructive,
            &tr!("agent-prompts-delete-ask"),
            self,
            sel!(performCommand:),
        );
        command(
            Command::DeleteQuickPrompt {
                prompt: id.to_owned(),
            },
            &delete,
        );
        for view in [&*up, &*down] {
            controls.addArrangedSubview(view);
        }
        for view in [&edit, &delete] {
            controls.addArrangedSubview(view);
        }
        Retained::into_super(controls)
    }

    pub(crate) fn add_agent_prompt(&self) {
        let blank = QuickPrompt {
            id: agent_prompts::new_id(),
            name: String::new(),
            text: String::new(),
            target: PromptTarget::Page,
            delivery: PromptDelivery::Send,
        };
        let (title, confirm) = (
            tr!("agent-prompts-add-title"),
            tr!("agent-prompts-add-confirm"),
        );
        self.edit_agent_prompt_sheet(&title, &confirm, &blank, |prompt| {
            let mut prompts = agent_prompts::prompts();
            prompts.push(prompt);
            agent_prompts::save(prompts);
            prompts_changed();
        });
    }

    pub(crate) fn edit_agent_prompt(&self, id: &str) {
        let Some(current) = agent_prompts::find(id) else {
            return;
        };
        let (title, confirm) = (tr!("agent-prompts-edit-title"), tr!("agent-prompts-save"));
        let id = id.to_owned();
        self.edit_agent_prompt_sheet(&title, &confirm, &current, move |prompt| {
            let mut prompts = agent_prompts::prompts();
            // Skipped if the prompt was deleted meanwhile.
            if let Some(slot) = prompts.iter_mut().find(|p| p.id == id) {
                *slot = QuickPrompt {
                    id: id.clone(),
                    ..prompt
                };
                agent_prompts::save(prompts);
                prompts_changed();
            }
        });
    }

    /// Asks before deleting prompt `id`; Cancel is the default.
    pub(crate) fn confirm_delete_agent_prompt(&self, id: &str) {
        let Some(prompt) = agent_prompts::find(id) else {
            return;
        };
        let id = prompt.id;
        self.confirm_delete(
            &tr!("agent-prompts-delete-title", name = prompt.name.as_str()),
            &tr!("agent-prompts-delete-message"),
            move || delete_prompt(&id),
        );
    }

    /// A warning sheet whose Delete button runs `delete`, with Cancel as the default.
    pub(super) fn confirm_delete(&self, title: &str, message: &str, delete: impl Fn() + 'static) {
        self.confirm(&delete_confirmation(title, message), move |reply| {
            if reply.confirmed {
                delete();
            }
        });
    }

    /// Calls `done` on confirm; confirming needs a name and a prompt.
    fn edit_agent_prompt_sheet(
        &self,
        title: &str,
        confirm: &str,
        prompt: &QuickPrompt,
        done: impl Fn(QuickPrompt) + 'static,
    ) {
        let confirmation = editor_confirmation(title, confirm, prompt);
        self.confirm(&confirmation, move |reply| {
            if let Some(prompt) = prompt_reply(&reply) {
                done(prompt);
            }
        });
    }
}

/// Deleting a quick prompt or a recipe: cannot be undone.
fn delete_confirmation(title: &str, message: &str) -> Confirmation {
    Confirmation::new(
        Kind::Destructive,
        title.to_owned(),
        tr!("agent-prompts-delete"),
        tr!("agent-cancel"),
    )
    .message(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{
        PromptDelivery, PromptTarget, delete_confirmation, editor_confirmation, prompt_from,
        prompt_reply, truncate,
    };
    use crate::sheet::Kind;

    #[test]
    fn deleting_prompts_and_recipes_is_irreversible() {
        let c = delete_confirmation(&tr!("recipes-delete-title", name = "Daily news"), "m");
        assert_eq!(c.kind, Kind::Destructive);
        assert!(c.title.contains("Daily news"), "{}", c.title);
        assert_eq!(c.message, "m");
    }

    #[test]
    fn the_editor_sheet_answers_with_the_prompt_and_needs_a_name_and_a_text() {
        let current = prompt_from("Name", "Text", 1, 1).unwrap();
        let c = editor_confirmation("t", "c", &current);
        let fields = c.fields();
        assert!(fields.iter().all(|f| f.required && f.titled));
        assert!(!fields[0].multiline && fields[1].multiline);
        let reply = |texts: [&str; 2]| crate::sheet::Reply {
            confirmed: true,
            texts: texts.map(str::to_owned).to_vec(),
            choices: vec![1, 1],
            ..Default::default()
        };
        let saved = prompt_reply(&reply([" New ", "a\nb\n"])).unwrap();
        assert_eq!((saved.name.as_str(), saved.text.as_str()), ("New", "a\nb"));
        assert_eq!(
            (saved.target, saved.delivery),
            (PromptTarget::ALL[1], PromptDelivery::ALL[1])
        );
        assert!(prompt_reply(&reply(["", "x"])).is_none());
        assert!(prompt_reply(&reply(["x", " "])).is_none());
        assert!(prompt_reply(&crate::sheet::Reply::default()).is_none());
    }

    #[test]
    fn truncates_by_chars() {
        assert_eq!(truncate("短い", 5), "短い");
        assert_eq!(truncate("あいうえおか", 5), "あいうえお…");
        assert_eq!(truncate("1行目\n2行目", 20), "1行目 2行目");
    }
}
