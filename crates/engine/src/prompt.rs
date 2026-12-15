// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページからの要求（ダイアログ・選択肢・ファイル選択・コンテキストメニュー・認証・権限）。
//!
//! Servo の要求オブジェクトは engine 内に保持し、UI 層には [`Prompt`] として内容だけを渡す。
//! UI 層は表示後、[`crate::Browser::respond`] に同じ [`PromptId`] と [`PromptResponse`] を渡す。
//! 応答しないまま破棄された要求は Servo の既定動作（キャンセル相当）になる。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use servo::{
    AllowOrDenyRequest, AuthenticationRequest, ColorPicker, ContextMenu, ContextMenuAction,
    ContextMenuItem, EmbedderControl, EmbedderControlId, FilePicker, PermissionFeature,
    PermissionRequest, SelectElement, SelectElementOptionOrOptgroup, SimpleDialog,
};
use url::Url;

use crate::Rect;

pub type PromptId = u64;

/// 選択肢（`<select>`）の 1 項目。
#[derive(Clone, Debug)]
pub enum SelectEntry {
    Option {
        index: usize,
        label: String,
        disabled: bool,
    },
    Group {
        label: String,
        options: Vec<SelectEntry>,
    },
}

/// コンテキストメニューの 1 項目。
#[derive(Clone, Debug)]
pub enum MenuEntry {
    Item {
        index: usize,
        label: String,
        enabled: bool,
    },
    Separator,
}

#[derive(Clone, Debug)]
pub enum Prompt {
    Alert {
        message: String,
    },
    Confirm {
        message: String,
    },
    Prompt {
        message: String,
        default_value: String,
    },
    /// `rect` はページ内の要素の位置（デバイスピクセル）
    Select {
        entries: Vec<SelectEntry>,
        selected: Vec<usize>,
        multiple: bool,
        rect: Rect,
    },
    File {
        multiple: bool,
        /// 拡張子などのフィルタ（`accept` 属性由来）
        filters: Vec<String>,
    },
    ContextMenu {
        entries: Vec<MenuEntry>,
        rect: Rect,
        link_url: Option<Url>,
        image_url: Option<Url>,
    },
    Authentication {
        url: Url,
        for_proxy: bool,
    },
    /// サイトからの権限要求（通知・位置情報など）
    Permission {
        feature: String,
    },
    /// ページ離脱の確認（beforeunload）
    Unload,
    /// 開発者ツール（devtools クライアント）からの接続要求
    Devtools,
}

#[derive(Clone, Debug)]
pub enum PromptResponse {
    /// OK / 許可
    Accept,
    /// キャンセル / 拒否
    Dismiss,
    /// prompt() の入力値
    Text(String),
    /// 選択肢・コンテキストメニューで選ばれた項目の index
    Selected(Vec<usize>),
    Files(Vec<PathBuf>),
    Credentials {
        username: String,
        password: String,
    },
}

enum Pending {
    Dialog(SimpleDialog),
    Select(SelectElement),
    File(FilePicker),
    ContextMenu(ContextMenu, Vec<ContextMenuAction>),
    // 色の選択 UI は未実装。保持だけして、閉じる要求で破棄する（既定値で応答）
    Color(#[allow(dead_code)] ColorPicker),
    Authentication(AuthenticationRequest),
    Permission(PermissionRequest),
    Unload(AllowOrDenyRequest),
    Devtools(AllowOrDenyRequest),
}

#[derive(Default)]
pub(crate) struct Prompts {
    next_id: Cell<PromptId>,
    pending: RefCell<HashMap<PromptId, Pending>>,
    /// Servo の EmbedderControlId から PromptId への対応（閉じる要求用）。
    /// EmbedderControlId は Hash を実装していないため Vec で持つ（同時に開く数は少ない）
    by_control: RefCell<Vec<(EmbedderControlId, PromptId)>>,
}

impl Prompts {
    fn insert(&self, pending: Pending, control: Option<EmbedderControlId>) -> PromptId {
        let id = self.next_id.get() + 1;
        self.next_id.set(id);
        self.pending.borrow_mut().insert(id, pending);
        if let Some(control) = control {
            self.by_control.borrow_mut().push((control, id));
        }
        id
    }

    /// 表示が必要なら `Some((id, prompt))`。
    pub(crate) fn add_control(
        &self,
        control: EmbedderControl,
        hidpi_scale: f32,
    ) -> Option<(PromptId, Prompt)> {
        let control_id = control.id();
        let (pending, prompt) = match control {
            EmbedderControl::SimpleDialog(dialog) => {
                let prompt = match &dialog {
                    SimpleDialog::Alert(d) => Prompt::Alert {
                        message: d.message().to_owned(),
                    },
                    SimpleDialog::Confirm(d) => Prompt::Confirm {
                        message: d.message().to_owned(),
                    },
                    SimpleDialog::Prompt(d) => Prompt::Prompt {
                        message: d.message().to_owned(),
                        default_value: d.current_value().to_owned(),
                    },
                };
                (Pending::Dialog(dialog), prompt)
            }
            EmbedderControl::SelectElement(select) => {
                let prompt = Prompt::Select {
                    entries: select.options().iter().map(select_entry).collect(),
                    selected: select.selected_options(),
                    multiple: select.allow_select_multiple(),
                    rect: Rect::from_control_position(select.position(), hidpi_scale),
                };
                (Pending::Select(select), prompt)
            }
            EmbedderControl::FilePicker(picker) => {
                let prompt = Prompt::File {
                    multiple: picker.allow_select_multiple(),
                    filters: picker
                        .filter_patterns()
                        .iter()
                        .map(|p| p.0.clone())
                        .collect(),
                };
                (Pending::File(picker), prompt)
            }
            EmbedderControl::ContextMenu(menu) => {
                let mut actions = Vec::new();
                let entries = menu
                    .items()
                    .iter()
                    .map(|item| match item {
                        ContextMenuItem::Item {
                            label,
                            action,
                            enabled,
                        } => {
                            actions.push(*action);
                            MenuEntry::Item {
                                index: actions.len() - 1,
                                label: label.clone(),
                                enabled: *enabled,
                            }
                        }
                        ContextMenuItem::Separator => MenuEntry::Separator,
                    })
                    .collect();
                let info = menu.element_info();
                let prompt = Prompt::ContextMenu {
                    entries,
                    rect: Rect::from_control_position(menu.position(), hidpi_scale),
                    link_url: info.link_url.clone(),
                    image_url: info.image_url.clone(),
                };
                (Pending::ContextMenu(menu, actions), prompt)
            }
            EmbedderControl::ColorPicker(picker) => {
                self.insert(Pending::Color(picker), Some(control_id));
                return None;
            }
            // IME は別途扱う
            EmbedderControl::InputMethod(_) => return None,
        };
        let id = self.insert(pending, Some(control_id));
        Some((id, prompt))
    }

    pub(crate) fn add_authentication(&self, request: AuthenticationRequest) -> (PromptId, Prompt) {
        let prompt = Prompt::Authentication {
            url: request.url().clone(),
            for_proxy: request.for_proxy(),
        };
        (self.insert(Pending::Authentication(request), None), prompt)
    }

    pub(crate) fn add_permission(&self, request: PermissionRequest) -> (PromptId, Prompt) {
        let prompt = Prompt::Permission {
            feature: feature_name(request.feature()),
        };
        (self.insert(Pending::Permission(request), None), prompt)
    }

    pub(crate) fn add_unload(&self, request: AllowOrDenyRequest) -> (PromptId, Prompt) {
        (self.insert(Pending::Unload(request), None), Prompt::Unload)
    }

    pub(crate) fn add_devtools(&self, request: AllowOrDenyRequest) -> (PromptId, Prompt) {
        (
            self.insert(Pending::Devtools(request), None),
            Prompt::Devtools,
        )
    }

    /// Servo 側から閉じられた要求。UI に閉じるよう伝える id を返す。
    pub(crate) fn remove_control(&self, control: EmbedderControlId) -> Option<PromptId> {
        let id = {
            let mut by_control = self.by_control.borrow_mut();
            let index = by_control.iter().position(|(c, _)| *c == control)?;
            by_control.swap_remove(index).1
        };
        self.pending.borrow_mut().remove(&id);
        Some(id)
    }

    pub(crate) fn respond(&self, id: PromptId, response: PromptResponse) {
        let Some(pending) = self.pending.borrow_mut().remove(&id) else {
            return;
        };
        self.by_control.borrow_mut().retain(|(_, v)| *v != id);

        // 以下の Servo 呼び出しは pending の借用を解放してから行う（応答中に新しい要求が来てもよいように）
        match (pending, response) {
            (Pending::Dialog(SimpleDialog::Prompt(mut dialog)), PromptResponse::Text(value)) => {
                dialog.set_current_value(&value);
                dialog.confirm();
            }
            (Pending::Dialog(dialog), PromptResponse::Accept | PromptResponse::Text(_)) => {
                dialog.confirm()
            }
            (Pending::Dialog(dialog), _) => dialog.dismiss(),
            (Pending::Select(mut select), PromptResponse::Selected(indices)) => {
                select.select(indices);
                select.submit();
            }
            (Pending::Select(select), _) => select.submit(),
            (Pending::File(mut picker), PromptResponse::Files(paths)) => {
                picker.select(&paths);
                picker.submit();
            }
            (Pending::File(picker), _) => picker.dismiss(),
            (Pending::ContextMenu(menu, actions), PromptResponse::Selected(indices)) => {
                match indices.first().and_then(|i| actions.get(*i)) {
                    Some(action) => menu.select(*action),
                    None => menu.dismiss(),
                }
            }
            (Pending::ContextMenu(menu, _), _) => menu.dismiss(),
            (Pending::Color(_), _) => {}
            (
                Pending::Authentication(request),
                PromptResponse::Credentials { username, password },
            ) => request.authenticate(username, password),
            (Pending::Authentication(_), _) => {}
            (Pending::Permission(request), PromptResponse::Accept) => request.allow(),
            (Pending::Permission(request), _) => request.deny(),
            (Pending::Unload(request), PromptResponse::Accept) => request.allow(),
            (Pending::Unload(request), _) => request.deny(),
            (Pending::Devtools(request), PromptResponse::Accept) => request.allow(),
            (Pending::Devtools(request), _) => request.deny(),
        }
    }
}

fn select_entry(entry: &SelectElementOptionOrOptgroup) -> SelectEntry {
    match entry {
        SelectElementOptionOrOptgroup::Option(option) => SelectEntry::Option {
            index: option.id,
            label: option.label.clone(),
            disabled: option.is_disabled,
        },
        SelectElementOptionOrOptgroup::Optgroup { label, options } => SelectEntry::Group {
            label: label.clone(),
            options: options
                .iter()
                .map(|option| SelectEntry::Option {
                    index: option.id,
                    label: option.label.clone(),
                    disabled: option.is_disabled,
                })
                .collect(),
        },
    }
}

fn feature_name(feature: PermissionFeature) -> String {
    match feature {
        PermissionFeature::Geolocation => "位置情報",
        PermissionFeature::Notifications | PermissionFeature::Push => "通知",
        PermissionFeature::Midi => "MIDI デバイス",
        PermissionFeature::Camera => "カメラ",
        PermissionFeature::Microphone => "マイク",
        PermissionFeature::Speaker => "スピーカー",
        PermissionFeature::DeviceInfo => "デバイス情報",
        PermissionFeature::BackgroundSync => "バックグラウンド同期",
        PermissionFeature::Bluetooth => "Bluetooth",
        PermissionFeature::PersistentStorage => "永続ストレージ",
        PermissionFeature::ScreenWakeLock(_) => "画面のスリープ防止",
        PermissionFeature::Gamepad => "ゲームパッド",
    }
    .to_owned()
}
