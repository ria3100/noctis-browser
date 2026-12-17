// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定の「エージェント」の、よく使う依頼の一覧と編集のシート。
//!
//! 1 行が 1 つの依頼で、左に名前と依頼の文（対象・送り方）、右に並べ替え・編集・削除のボタンを置く。
//! 追加と編集は、名前・依頼の文・対象・送り方の欄を並べたシートで行う。

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::sel;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSPopUpButton, NSStackView,
    NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::settings_window::{Pane, Row};
use crate::agent_prompts::{self, PromptDelivery, PromptTarget, QuickPrompt};
use crate::cocoa::button;
use crate::ui::secondary_symbol_button;

/// 一覧の説明に出す、依頼の文の最大の文字数
const DESCRIPTION_MAX_CHARS: usize = 60;

/// 編集のシートの、見出しの幅・欄の幅・1 行の高さ・依頼の文の欄の高さ
const EDITOR_LABEL_WIDTH: f64 = 70.0;
const EDITOR_FIELD_WIDTH: f64 = 300.0;
const EDITOR_ROW_HEIGHT: f64 = 32.0;
const EDITOR_TEXT_HEIGHT: f64 = 72.0;

/// 文字数で切り詰める（切ったら … を付ける）
pub(super) fn truncate(text: &str, max: usize) -> String {
    let flat = text.replace('\n', " ");
    if flat.chars().count() <= max {
        flat
    } else {
        format!("{}…", flat.chars().take(max).collect::<String>())
    }
}

/// よく使う依頼を変えた。開いている設定の「エージェント」と、エージェントのカラムのボタンを合わせる
fn prompts_changed() {
    for controller in super::all_controllers() {
        controller.refresh_settings_pane(Pane::Agent);
        if let Some(panel) = controller.chat_panel() {
            panel.refresh_prompts();
        }
    }
}

/// 依頼を 1 つ上（`up`）か下へ動かす
pub(crate) fn move_prompt(tag: isize, up: bool) {
    if let Ok(index) = usize::try_from(tag) {
        agent_prompts::save(agent_prompts::moved(agent_prompts::prompts(), index, up));
        prompts_changed();
    }
}

/// 依頼を消す
pub(crate) fn delete_prompt(tag: isize) {
    let mut prompts = agent_prompts::prompts();
    if let Some(index) = usize::try_from(tag).ok().filter(|i| *i < prompts.len()) {
        prompts.remove(index);
        agent_prompts::save(prompts);
        prompts_changed();
    }
}

/// 編集のシートの欄
struct EditorFields {
    form: Retained<NSView>,
    name: Retained<NSTextField>,
    text: Retained<NSTextField>,
    target: Retained<NSPopUpButton>,
    delivery: Retained<NSPopUpButton>,
}

impl WindowController {
    /// 設定の「エージェント」の見出しと行
    pub(super) fn agent_settings_sections(&self) -> Vec<(Option<String>, Vec<Row>)> {
        let prompts = agent_prompts::prompts();
        let last = prompts.len().saturating_sub(1);
        let mut rows: Vec<Row> = prompts
            .iter()
            .enumerate()
            .map(|(index, prompt)| Row {
                title: prompt.name.clone(),
                description: Some(format!(
                    "{}（{}・{}）",
                    truncate(&prompt.text, DESCRIPTION_MAX_CHARS),
                    prompt.target.title(),
                    prompt.delivery.title()
                )),
                control: self.agent_prompt_controls(index, last),
            })
            .collect();
        rows.push(Row {
            title: "依頼を追加".into(),
            description: Some(
                "名前・依頼の文・一緒に渡すタブ・送り方を決めて、ボタンを足します".into(),
            ),
            control: self.settings_button("追加…", sel!(addAgentPrompt:)),
        });
        vec![
            (Some("よく使う依頼".into()), rows),
            self.recipe_settings_section(),
            self.agent_client_settings_section(),
        ]
    }

    /// 一覧の 1 行の、上へ・下へ・編集・削除のボタン（tag は依頼の番号）
    fn agent_prompt_controls(&self, index: usize, last: usize) -> Retained<NSView> {
        let mtm = self.mtm();
        let tag = isize::try_from(index).unwrap_or(0);
        let controls = NSStackView::new(mtm);
        controls.setSpacing(6.0);
        let up = secondary_symbol_button(mtm, "chevron.up", "上へ", self, sel!(agentPromptMoveUp:));
        up.setToolTip(Some(&NSString::from_str("上へ")));
        up.setTag(tag);
        up.setEnabled(index > 0);
        let down = secondary_symbol_button(
            mtm,
            "chevron.down",
            "下へ",
            self,
            sel!(agentPromptMoveDown:),
        );
        down.setToolTip(Some(&NSString::from_str("下へ")));
        down.setTag(tag);
        down.setEnabled(index < last);
        let edit = button(mtm, "編集…", self, sel!(editAgentPrompt:));
        edit.setTag(tag);
        let delete = button(mtm, "削除", self, sel!(deleteAgentPrompt:));
        delete.setTag(tag);
        for view in [&up, &down, &edit, &delete] {
            controls.addArrangedSubview(view);
        }
        Retained::into_super(controls)
    }

    /// 依頼を足すシートを出す
    pub(crate) fn add_agent_prompt(&self) {
        let blank = QuickPrompt {
            name: String::new(),
            text: String::new(),
            target: PromptTarget::Page,
            delivery: PromptDelivery::Send,
        };
        self.edit_agent_prompt_sheet("依頼を追加", "追加", &blank, |prompt| {
            let mut prompts = agent_prompts::prompts();
            prompts.push(prompt);
            agent_prompts::save(prompts);
            prompts_changed();
        });
    }

    /// `tag` 番目の依頼を編集するシートを出す
    pub(crate) fn edit_agent_prompt(&self, tag: isize) {
        let Some(index) = usize::try_from(tag).ok() else {
            return;
        };
        let Some(current) = agent_prompts::prompts().get(index).cloned() else {
            return;
        };
        self.edit_agent_prompt_sheet("依頼を編集", "保存", &current, move |prompt| {
            let mut prompts = agent_prompts::prompts();
            if let Some(slot) = prompts.get_mut(index) {
                *slot = prompt;
                agent_prompts::save(prompts);
                prompts_changed();
            }
        });
    }

    /// 名前・依頼の文・対象・送り方の欄を並べたシート。確定したら `done` に渡す（名前が空なら渡さない）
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
        alert.setInformativeText(&NSString::from_str(
            "ボタンを押すと、依頼の文を対象のタブと一緒にエージェントに渡します。",
        ));
        alert.addButtonWithTitle(&NSString::from_str(confirm));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));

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
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let name = name.stringValue().to_string().trim().to_owned();
            if name.is_empty() {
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

/// 編集のシートの欄を並べたビュー（`prompt` の値を入れておく）
fn make_editor_fields(mtm: objc2::MainThreadMarker, prompt: &QuickPrompt) -> EditorFields {
    let height = EDITOR_ROW_HEIGHT * 3.0 + EDITOR_TEXT_HEIGHT + 8.0;
    let width = EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH;
    let form = NSView::initWithFrame(
        NSView::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
    );
    let field_x = EDITOR_LABEL_WIDTH + 8.0;
    // 上から順の、行の下端（依頼の文の行だけ高い）
    let name_y = height - EDITOR_ROW_HEIGHT;
    let text_y = name_y - EDITOR_TEXT_HEIGHT - 8.0;
    let target_y = text_y - EDITOR_ROW_HEIGHT;
    let delivery_y = target_y - EDITOR_ROW_HEIGHT;
    for (y, text, top) in [
        (name_y, "名前:", 0.0),
        (text_y, "依頼の文:", EDITOR_TEXT_HEIGHT - 24.0),
        (target_y, "対象:", 0.0),
        (delivery_y, "送り方:", 0.0),
    ] {
        let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        label.setAlignment(NSTextAlignment::Right);
        label.setFrame(NSRect::new(
            NSPoint::new(0.0, y + top + 4.0),
            NSSize::new(EDITOR_LABEL_WIDTH, 20.0),
        ));
        form.addSubview(&label);
    }
    let name = NSTextField::textFieldWithString(&NSString::from_str(&prompt.name), mtm);
    name.setPlaceholderString(Some(&NSString::from_str("タブを比べて")));
    name.setFrame(NSRect::new(
        NSPoint::new(field_x, name_y + 2.0),
        NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
    ));
    form.addSubview(&name);
    let text = NSTextField::textFieldWithString(&NSString::from_str(&prompt.text), mtm);
    text.setPlaceholderString(Some(&NSString::from_str(
        "添付した 2 つのページを比べて、違いを表にまとめてください。",
    )));
    text.setUsesSingleLineMode(false);
    if let Some(cell) = text.cell() {
        cell.setWraps(true);
        cell.setScrollable(false);
    }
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

/// 項目を並べたポップアップ（`selected` 番目を選んでおく）
pub(super) fn choice_popup(
    mtm: objc2::MainThreadMarker,
    titles: &[&str],
    selected: usize,
    frame: NSRect,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    for title in titles {
        popup.addItemWithTitle(&NSString::from_str(title));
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
