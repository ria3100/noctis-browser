// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページからの要求をネイティブ UI（シート・ポップアップメニュー）で表示する。
//!
//! ダイアログは NSAlert / NSOpenPanel のシートで非同期に出す（runModal は使わない）。
//! 選択肢とコンテキストメニューは NSMenu のポップアップで出す。
//! いずれも Servo の処理中ではなく、メインキューに積んでから表示する。

use std::collections::BTreeSet;
use std::path::PathBuf;

use block2::RcBlock;
use noctis_engine::{MenuEntry, Prompt, PromptId, PromptResponse, Rect, SelectEntry};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSControlStateValueOn, NSMenu, NSMenuItem,
    NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSecureTextField, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use crate::{AppDelegate, app_delegate, with_browser};

const FIELD_WIDTH: f64 = 300.0;
const FIELD_HEIGHT: f64 = 24.0;
const FIELD_GAP: f64 = 8.0;

fn respond(id: PromptId, response: PromptResponse) {
    with_browser(|browser| browser.respond(id, response));
}

fn ns(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

impl AppDelegate {
    pub(crate) fn present_prompt(&self, id: PromptId, prompt: Prompt) {
        match prompt {
            Prompt::Alert { message } => {
                self.alert_sheet(
                    id,
                    "このページからのメッセージ",
                    &message,
                    &["OK"],
                    None,
                    |_, _| PromptResponse::Accept,
                );
            }
            Prompt::Confirm { message } => {
                self.alert_sheet(
                    id,
                    "このページからのメッセージ",
                    &message,
                    &["OK", "キャンセル"],
                    None,
                    |_, ok| {
                        if ok {
                            PromptResponse::Accept
                        } else {
                            PromptResponse::Dismiss
                        }
                    },
                );
            }
            Prompt::Prompt {
                message,
                default_value,
            } => {
                let field = self.text_field(&default_value, NSPoint::new(0.0, 0.0));
                let accessory = self.accessory(&[&field], 1);
                self.alert_sheet(
                    id,
                    "このページからのメッセージ",
                    &message,
                    &["OK", "キャンセル"],
                    Some(&accessory),
                    move |_, ok| {
                        if ok {
                            PromptResponse::Text(field.stringValue().to_string())
                        } else {
                            PromptResponse::Dismiss
                        }
                    },
                );
            }
            Prompt::Authentication { url, for_proxy } => {
                let mtm = self.mtm();
                let host = url.host_str().unwrap_or(url.as_str()).to_owned();
                let username = self.text_field("", NSPoint::new(0.0, FIELD_HEIGHT + FIELD_GAP));
                username.setPlaceholderString(Some(&ns("ユーザ名")));
                let password = NSSecureTextField::initWithFrame(
                    NSSecureTextField::alloc(mtm),
                    NSRect::new(
                        NSPoint::new(0.0, 0.0),
                        NSSize::new(FIELD_WIDTH, FIELD_HEIGHT),
                    ),
                );
                password.setPlaceholderString(Some(&ns("パスワード")));
                let accessory = self.accessory(&[&username, &password], 2);
                let title = if for_proxy {
                    format!("プロキシ {host} へのログイン")
                } else {
                    format!("{host} へのログイン")
                };
                self.alert_sheet(
                    id,
                    &title,
                    "ユーザ名とパスワードを入力してください。",
                    &["ログイン", "キャンセル"],
                    Some(&accessory),
                    move |_, ok| {
                        if ok {
                            PromptResponse::Credentials {
                                username: username.stringValue().to_string(),
                                password: password.stringValue().to_string(),
                            }
                        } else {
                            PromptResponse::Dismiss
                        }
                    },
                );
            }
            Prompt::Permission { feature } => {
                self.alert_sheet(
                    id,
                    &format!("このページが{feature}の使用を求めています"),
                    "",
                    &["許可", "許可しない"],
                    None,
                    |_, ok| {
                        if ok {
                            PromptResponse::Accept
                        } else {
                            PromptResponse::Dismiss
                        }
                    },
                );
            }
            Prompt::Unload => {
                self.alert_sheet(
                    id,
                    "このページから移動しますか？",
                    "入力した内容が保存されない可能性があります。",
                    &["移動", "キャンセル"],
                    None,
                    |_, ok| {
                        if ok {
                            PromptResponse::Accept
                        } else {
                            PromptResponse::Dismiss
                        }
                    },
                );
            }
            Prompt::Devtools => {
                self.alert_sheet(
                    id,
                    "開発者ツールからの接続を許可しますか？",
                    "許可すると、接続したツールから開いているページの内容を読み取り・操作できます。\
                     自分で接続した覚えがない場合は許可しないでください。",
                    &["許可", "許可しない"],
                    None,
                    |_, ok| {
                        if ok {
                            PromptResponse::Accept
                        } else {
                            PromptResponse::Dismiss
                        }
                    },
                );
            }
            Prompt::File { multiple, filters } => self.open_panel(id, multiple, &filters),
            Prompt::Select {
                entries,
                selected,
                multiple,
                rect,
            } => self.select_menu(id, &entries, &selected, multiple, rect),
            Prompt::ContextMenu { entries, rect, .. } => self.context_menu(id, &entries, rect),
        }
    }

    /// ページ側から取り消された要求のシートを閉じる。
    pub(crate) fn dismiss_prompt(&self, id: PromptId) {
        let sheet = self.ivars().sheets.borrow_mut().remove(&id);
        if let Some(sheet) = sheet
            && let Some(parent) = sheet.sheetParent()
        {
            // 完了ハンドラは Abort で呼ばれるが、engine 側で既に取り消されているため無視される
            parent.endSheet_returnCode(&sheet, objc2_app_kit::NSModalResponseAbort);
        }
    }

    /// 表示中のシートをすべて閉じる（アプリ終了前に呼ぶ。シートがあると終了が保留されるため）。
    pub(crate) fn dismiss_all_prompts(&self) {
        let ids: Vec<PromptId> = self.ivars().sheets.borrow().keys().copied().collect();
        for id in ids {
            self.dismiss_prompt(id);
        }
    }

    fn text_field(&self, value: &str, origin: NSPoint) -> Retained<NSTextField> {
        let field = NSTextField::initWithFrame(
            NSTextField::alloc(self.mtm()),
            NSRect::new(origin, NSSize::new(FIELD_WIDTH, FIELD_HEIGHT)),
        );
        field.setStringValue(&ns(value));
        field
    }

    fn accessory(&self, fields: &[&NSView], rows: usize) -> Retained<NSView> {
        let height = rows as f64 * FIELD_HEIGHT + (rows.saturating_sub(1)) as f64 * FIELD_GAP;
        let view = NSView::initWithFrame(
            NSView::alloc(self.mtm()),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(FIELD_WIDTH, height)),
        );
        for field in fields {
            view.addSubview(field);
        }
        view
    }

    /// NSAlert をウィンドウのシートとして表示する。
    /// `make_response` は（押されたボタンの index, 最初のボタンが押されたか）から応答を作る。
    fn alert_sheet(
        &self,
        id: PromptId,
        title: &str,
        message: &str,
        buttons: &[&str],
        accessory: Option<&NSView>,
        make_response: impl Fn(NSModalResponse, bool) -> PromptResponse + 'static,
    ) {
        let Some(window) = self.ivars().window.get() else {
            respond(id, PromptResponse::Dismiss);
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&ns(title));
        alert.setInformativeText(&ns(message));
        for button in buttons {
            alert.addButtonWithTitle(&ns(button));
        }
        if let Some(accessory) = accessory {
            alert.setAccessoryView(Some(accessory));
            alert.layout();
            alert
                .window()
                .setInitialFirstResponder(accessory.subviews().firstObject().as_deref());
        }

        self.ivars().sheets.borrow_mut().insert(id, alert.window());
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let was_pending = app_delegate()
                .map(|d| d.ivars().sheets.borrow_mut().remove(&id).is_some())
                .unwrap_or(false);
            if was_pending {
                respond(
                    id,
                    make_response(response, response == NSAlertFirstButtonReturn),
                );
            }
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
    }

    fn open_panel(&self, id: PromptId, multiple: bool, _filters: &[String]) {
        let Some(window) = self.ivars().window.get() else {
            respond(id, PromptResponse::Dismiss);
            return;
        };
        // TODO: accept 属性のフィルタ（拡張子・MIME タイプ）を UTType に変換して絞り込む
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(multiple);

        self.ivars().sheets.borrow_mut().insert(
            id,
            Retained::into_super(Retained::into_super(Retained::into_super(panel.clone()))),
        );
        let panel_for_handler = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let was_pending = app_delegate()
                .map(|d| d.ivars().sheets.borrow_mut().remove(&id).is_some())
                .unwrap_or(false);
            if !was_pending {
                return;
            }
            if response == NSModalResponseOK {
                let paths: Vec<PathBuf> = panel_for_handler
                    .URLs()
                    .iter()
                    .filter_map(|url| url.path().map(|p| PathBuf::from(p.to_string())))
                    .collect();
                respond(id, PromptResponse::Files(paths));
            } else {
                respond(id, PromptResponse::Dismiss);
            }
        });
        panel.beginSheetModalForWindow_completionHandler(window, &handler);
    }

    fn menu_item(&self, label: &str, tag: Option<usize>, enabled: bool) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &ns(label),
                tag.map(|_| sel!(promptMenuItemChosen:)),
                &ns(""),
            )
        };
        if let Some(tag) = tag {
            item.setTag(tag as isize);
            unsafe { item.setTarget(Some(self)) };
        }
        item.setEnabled(enabled && tag.is_some());
        item
    }

    /// メニューをポップアップし、選ばれた項目の tag を返す（同期。メニューのトラッキング中は戻らない）。
    fn pop_up(&self, menu: &NSMenu, rect: Rect, below: bool) -> Option<usize> {
        let view = self.ivars().content_view.get()?;
        let scale = view.window().map_or(1.0, |w| w.backingScaleFactor());
        // 描画領域は左上原点（isFlipped）なので、y はそのまま下方向
        let y = if below { rect.y + rect.height } else { rect.y };
        let location = NSPoint::new(rect.x as f64 / scale, y as f64 / scale);
        self.ivars().menu_choice.set(None);
        menu.popUpMenuPositioningItem_atLocation_inView(None, location, Some(view));
        self.ivars().menu_choice.take().map(|tag| tag as usize)
    }

    fn select_menu(
        &self,
        id: PromptId,
        entries: &[SelectEntry],
        selected: &[usize],
        multiple: bool,
        rect: Rect,
    ) {
        let menu = NSMenu::new(self.mtm());
        menu.setAutoenablesItems(false);
        fn add(
            this: &AppDelegate,
            menu: &NSMenu,
            entries: &[SelectEntry],
            selected: &[usize],
            indent: isize,
        ) {
            for entry in entries {
                match entry {
                    SelectEntry::Option {
                        index,
                        label,
                        disabled,
                    } => {
                        let item = this.menu_item(label, Some(*index), !disabled);
                        item.setIndentationLevel(indent);
                        if selected.contains(index) {
                            item.setState(NSControlStateValueOn);
                        }
                        menu.addItem(&item);
                    }
                    SelectEntry::Group { label, options } => {
                        menu.addItem(&this.menu_item(label, None, false));
                        add(this, menu, options, selected, indent + 1);
                    }
                }
            }
        }
        add(self, &menu, entries, selected, 0);

        let response = match self.pop_up(&menu, rect, true) {
            // 複数選択では、選んだ項目の選択状態を切り替える
            Some(index) if multiple => {
                let mut set: BTreeSet<usize> = selected.iter().copied().collect();
                if !set.remove(&index) {
                    set.insert(index);
                }
                PromptResponse::Selected(set.into_iter().collect())
            }
            Some(index) => PromptResponse::Selected(vec![index]),
            None => PromptResponse::Dismiss,
        };
        respond(id, response);
    }

    fn context_menu(&self, id: PromptId, entries: &[MenuEntry], rect: Rect) {
        let menu = NSMenu::new(self.mtm());
        menu.setAutoenablesItems(false);
        for entry in entries {
            match entry {
                MenuEntry::Item {
                    index,
                    label,
                    enabled,
                } => menu.addItem(&self.menu_item(label, Some(*index), *enabled)),
                MenuEntry::Separator => menu.addItem(&NSMenuItem::separatorItem(self.mtm())),
            }
        }
        let response = match self.pop_up(&menu, rect, false) {
            Some(index) => PromptResponse::Selected(vec![index]),
            None => PromptResponse::Dismiss,
        };
        respond(id, response);
    }
}
