// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Quick prompt list and editor sheet in the "agent" settings.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSPopUpButton, NSStackView,
    NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::settings_window::{Pane, Row, Section};
use crate::agent_prompts::{self, PromptDelivery, PromptTarget, QuickPrompt};
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::icon_button::IconButton;
use crate::ui::tokens::spacing;

const DESCRIPTION_MAX_CHARS: usize = 60;

/// Editor sheets (also for recipes): label width, field width, row height, prompt text height.
pub(super) const EDITOR_LABEL_WIDTH: f64 = 90.0;
pub(super) const EDITOR_FIELD_WIDTH: f64 = 320.0;
pub(super) const EDITOR_ROW_HEIGHT: f64 = 32.0;
pub(super) const EDITOR_TEXT_HEIGHT: f64 = 96.0;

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

pub(crate) fn move_prompt(tag: isize, up: bool) {
    if let Ok(index) = usize::try_from(tag) {
        agent_prompts::save(agent_prompts::moved(agent_prompts::prompts(), index, up));
        prompts_changed();
    }
}

/// Removes the prompt at `index` if it is still named `name`.
fn delete_prompt(index: usize, name: &str) {
    let mut prompts = agent_prompts::prompts();
    if prompts.get(index).is_some_and(|p| p.name == name) {
        prompts.remove(index);
        agent_prompts::save(prompts);
        prompts_changed();
    }
}

struct EditorFields {
    form: Retained<NSView>,
    name: Retained<NSTextField>,
    text: Retained<NSTextField>,
    target: Retained<NSPopUpButton>,
    delivery: Retained<NSPopUpButton>,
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
                control: self.agent_prompt_controls(index, last),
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

    /// Up, down, edit and delete buttons for a row; the tag is the prompt index.
    fn agent_prompt_controls(&self, index: usize, last: usize) -> Retained<NSView> {
        let mtm = self.mtm();
        let tag = isize::try_from(index).unwrap_or(0);
        let controls = NSStackView::new(mtm);
        controls.setSpacing(spacing::STANDARD);
        let up = IconButton::new(
            mtm,
            &tr!("agent-prompts-move-up"),
            self,
            sel!(agentPromptMoveUp:),
        );
        up.setImage(
            crate::ui::symbol_image("chevron.up", &tr!("agent-prompts-move-up")).as_deref(),
        );
        for side in [up.widthAnchor(), up.heightAnchor()] {
            side.constraintEqualToConstant(crate::ui::icon_button::SIZE)
                .setActive(true);
        }
        up.setTag(tag);
        up.setEnabled(index > 0);
        let down = IconButton::new(
            mtm,
            &tr!("agent-prompts-move-down"),
            self,
            sel!(agentPromptMoveDown:),
        );
        down.setImage(
            crate::ui::symbol_image("chevron.down", &tr!("agent-prompts-move-down")).as_deref(),
        );
        for side in [down.widthAnchor(), down.heightAnchor()] {
            side.constraintEqualToConstant(crate::ui::icon_button::SIZE)
                .setActive(true);
        }
        down.setTag(tag);
        down.setEnabled(index < last);
        let edit = ui_button(
            mtm,
            ButtonKind::Normal,
            &tr!("agent-prompts-edit-button"),
            self,
            sel!(editAgentPrompt:),
        );
        edit.setTag(tag);
        let delete = ui_button(
            mtm,
            ButtonKind::Destructive,
            &tr!("agent-prompts-delete-ask"),
            self,
            sel!(deleteAgentPrompt:),
        );
        delete.setTag(tag);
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

    pub(crate) fn edit_agent_prompt(&self, tag: isize) {
        let Some(index) = usize::try_from(tag).ok() else {
            return;
        };
        let Some(current) = agent_prompts::prompts().get(index).cloned() else {
            return;
        };
        let (title, confirm) = (tr!("agent-prompts-edit-title"), tr!("agent-prompts-save"));
        let name = current.name.clone();
        self.edit_agent_prompt_sheet(&title, &confirm, &current, move |prompt| {
            let mut prompts = agent_prompts::prompts();
            // Skipped if the list changed so that `index` is another prompt.
            if let Some(slot) = prompts.get_mut(index).filter(|p| p.name == name) {
                *slot = prompt;
                agent_prompts::save(prompts);
                prompts_changed();
            }
        });
    }

    /// Asks before deleting the prompt at `tag`; Cancel is the default.
    pub(crate) fn confirm_delete_agent_prompt(&self, tag: isize) {
        let Some((index, name)) = usize::try_from(tag)
            .ok()
            .and_then(|i| agent_prompts::prompts().get(i).map(|p| (i, p.name.clone())))
        else {
            return;
        };
        self.confirm_delete(
            &tr!("agent-prompts-delete-title", name = name.as_str()),
            &tr!("agent-prompts-delete-message"),
            move || delete_prompt(index, &name),
        );
    }

    /// A warning sheet whose Delete button runs `delete`, with Cancel as the default.
    pub(super) fn confirm_delete(&self, title: &str, message: &str, delete: impl Fn() + 'static) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        let confirm = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-prompts-delete")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &confirm, &cancel);
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let _ = &escape;
            if response == NSAlertFirstButtonReturn {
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
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(&tr!("agent-prompts-editor-message")));
        let confirm = alert.addButtonWithTitle(&NSString::from_str(confirm));
        crate::ui::add_cancel_button(&alert, &tr!("agent-cancel"));

        let EditorFields {
            form,
            name,
            text,
            target,
            delivery,
        } = make_editor_fields(mtm, prompt);
        alert.setAccessoryView(Some(&form));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&name));
        let watch = crate::ui::enable_when_filled(&confirm, &[name.clone(), text.clone()]);
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let _ = &watch;
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let name = name.stringValue().to_string().trim().to_owned();
            if name.is_empty() || text.stringValue().to_string().trim().is_empty() {
                return;
            }
            let index =
                |popup: &NSPopUpButton| usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            done(QuickPrompt {
                name,
                text: text.stringValue().to_string().trim().to_owned(),
                target: PromptTarget::ALL
                    .get(index(&target))
                    .copied()
                    .unwrap_or(PromptTarget::Page),
                delivery: PromptDelivery::ALL
                    .get(index(&delivery))
                    .copied()
                    .unwrap_or(PromptDelivery::Send),
            });
        });
    }
}

fn make_editor_fields(mtm: objc2::MainThreadMarker, prompt: &QuickPrompt) -> EditorFields {
    let height = EDITOR_ROW_HEIGHT * 3.0 + EDITOR_TEXT_HEIGHT + 8.0;
    let width = EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH;
    let form = NSView::initWithFrame(
        NSView::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
    );
    let field_x = EDITOR_LABEL_WIDTH + 8.0;
    // Bottom edge of each row, top to bottom; the prompt text row is taller.
    let name_y = height - EDITOR_ROW_HEIGHT;
    let text_y = name_y - EDITOR_TEXT_HEIGHT - 8.0;
    let target_y = text_y - EDITOR_ROW_HEIGHT;
    let delivery_y = target_y - EDITOR_ROW_HEIGHT;
    for (y, text, top) in [
        (name_y, tr!("agent-prompts-name-label"), 0.0),
        (
            text_y,
            tr!("agent-prompts-text-label"),
            EDITOR_TEXT_HEIGHT - 24.0,
        ),
        (target_y, tr!("agent-prompts-target-label"), 0.0),
        (delivery_y, tr!("agent-prompts-delivery-label"), 0.0),
    ] {
        let label = NSTextField::labelWithString(&NSString::from_str(&text), mtm);
        label.setAlignment(NSTextAlignment::Right);
        label.setFrame(NSRect::new(
            NSPoint::new(0.0, y + top + 4.0),
            NSSize::new(EDITOR_LABEL_WIDTH, 20.0),
        ));
        form.addSubview(&label);
    }
    let name = crate::ui::field::text_field(mtm, &prompt.name);
    name.setPlaceholderString(Some(&NSString::from_str(&tr!(
        "agent-prompts-name-placeholder"
    ))));
    name.setFrame(NSRect::new(
        NSPoint::new(field_x, name_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
    ));
    form.addSubview(&name);
    let text = crate::ui::multiline_field::multiline_field(
        mtm,
        &prompt.text,
        &tr!("agent-prompts-text-placeholder"),
    );
    text.setFrame(NSRect::new(
        NSPoint::new(field_x, text_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, EDITOR_TEXT_HEIGHT),
    ));
    form.addSubview(&text);
    let target = choice_popup(
        mtm,
        &PromptTarget::ALL.map(PromptTarget::title),
        PromptTarget::ALL
            .iter()
            .position(|t| *t == prompt.target)
            .unwrap_or(0),
        NSRect::new(
            NSPoint::new(field_x - 3.0, target_y),
            NSSize::new(EDITOR_FIELD_WIDTH + 6.0, 26.0),
        ),
    );
    form.addSubview(&target);
    let delivery = choice_popup(
        mtm,
        &PromptDelivery::ALL.map(PromptDelivery::title),
        PromptDelivery::ALL
            .iter()
            .position(|d| *d == prompt.delivery)
            .unwrap_or(0),
        NSRect::new(
            NSPoint::new(field_x - 3.0, delivery_y),
            NSSize::new(EDITOR_FIELD_WIDTH + 6.0, 26.0),
        ),
    );
    form.addSubview(&delivery);

    EditorFields {
        form,
        name,
        text,
        target,
        delivery,
    }
}

pub(super) fn choice_popup(
    mtm: objc2::MainThreadMarker,
    titles: &[impl AsRef<str>],
    selected: usize,
    frame: NSRect,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    for title in titles {
        crate::cocoa::add_popup_item(&popup, title.as_ref());
    }
    popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
    popup.setFrame(frame);
    popup
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn truncates_by_chars() {
        assert_eq!(truncate("短い", 5), "短い");
        assert_eq!(truncate("あいうえおか", 5), "あいうえお…");
        assert_eq!(truncate("1行目\n2行目", 20), "1行目 2行目");
    }
}
