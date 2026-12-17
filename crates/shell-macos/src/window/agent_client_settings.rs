// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 設定の「エージェント」の、noctis の外のエージェントとの接続。
//!
//! 「外部のエージェント」の見出しの下に、Claude Code・Codex・Cursor・Gemini CLI の設定への登録と解除のボタンを並べ、
//! その下に、承認したプログラム（つなぐスペース）と取り消しのボタンを並べる。

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::sel;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSView};
use objc2_foundation::NSString;

use super::WindowController;
use super::settings_window::{Pane, Row};
use crate::agent::client_config::{self, Client};
use crate::agent::clients;

/// 開いている設定の「エージェント」を描き直す
pub(crate) fn refresh() {
    for controller in super::all_controllers() {
        controller.refresh_settings_pane(Pane::Agent);
    }
}

impl WindowController {
    /// 「外部のエージェント」の見出しと行
    pub(super) fn agent_client_settings_section(&self) -> (Option<String>, Vec<Row>) {
        let bridge = crate::agent::bridge_path();
        let mut rows: Vec<Row> = Client::ALL
            .iter()
            .enumerate()
            .map(|(index, client)| {
                let registered = client_config::registered(*client);
                let (description, title, action) = match &registered {
                    Some(path) if Some(path) == bridge.as_ref() => (
                        format!("{} に登録済み", client.location()),
                        "登録を解除",
                        sel!(unregisterAgentClient:),
                    ),
                    Some(_) => (
                        format!(
                            "{} に別の場所の noctis が登録されています",
                            client.location()
                        ),
                        "登録し直す",
                        sel!(registerAgentClient:),
                    ),
                    None => (
                        format!("{} に noctis を登録します", client.location()),
                        "登録",
                        sel!(registerAgentClient:),
                    ),
                };
                Row {
                    title: client.title().into(),
                    description: Some(description),
                    control: self.tagged_button(title, action, index),
                }
            })
            .collect();
        let spaces = crate::space::all();
        for (index, approved) in clients::approved().iter().enumerate() {
            let space = spaces
                .iter()
                .find(|s| s.id == approved.space)
                .map_or("（不明なスペース）", |s| s.name.as_str());
            rows.push(Row {
                title: format!("{}（{space}）", approved.name),
                description: Some(approved.path.clone()),
                control: self.tagged_button("取り消す", sel!(revokeAgentClient:), index),
            });
        }
        (Some("外部のエージェント".into()), rows)
    }

    /// tag に番号を入れた文字のボタン
    fn tagged_button(&self, title: &str, action: Sel, index: usize) -> Retained<NSView> {
        let button = crate::cocoa::button(self.mtm(), title, self, action);
        button.setTag(isize::try_from(index).unwrap_or(0));
        Retained::into_super(Retained::into_super(button))
    }

    /// 登録・解除のボタンを押した
    pub(super) fn change_agent_client(&self, index: isize, register: bool) {
        let Some(client) = usize::try_from(index)
            .ok()
            .and_then(|i| Client::ALL.get(i).copied())
        else {
            return;
        };
        let result = if register {
            client_config::register(client)
        } else {
            client_config::unregister(client)
        };
        refresh();
        if let Err(error) = result {
            let alert = NSAlert::new(self.mtm());
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.setMessageText(&NSString::from_str(&format!(
                "{} の設定を変えられませんでした",
                client.title()
            )));
            alert.setInformativeText(&NSString::from_str(&error));
            self.present_alert_sheet(&alert, |_| {});
        } else if register {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(&format!(
                "{} に noctis を登録しました",
                client.title()
            )));
            alert.setInformativeText(&NSString::from_str(
                "次に起動したときから使えます。最初につないだときに、接続を許可するかとつなぐスペースを尋ねます。",
            ));
            self.present_alert_sheet(&alert, |_| {});
        }
    }

    /// 承認の「取り消す」を押した
    pub(super) fn revoke_agent_client(&self, index: isize) {
        let Some(approved) = usize::try_from(index)
            .ok()
            .and_then(|i| clients::approved().get(i).cloned())
        else {
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&format!(
            "「{}」の接続の許可を取り消しますか？",
            approved.name
        )));
        alert.setInformativeText(&NSString::from_str(
            "つないでいれば切ります。会話の記録は残ります。次につないだときに、もう一度尋ねます。",
        ));
        alert.addButtonWithTitle(&NSString::from_str("取り消す"));
        alert.addButtonWithTitle(&NSString::from_str("キャンセル"));
        self.present_alert_sheet(&alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                clients::revoke(&approved.key);
                refresh();
            }
        });
    }
}
