// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Extensions pane of the settings window: a box of install sources (Chrome Web Store, file,
//! Safari extensions) followed by one box per installed extension with per-space enablement,
//! private windows, toolbar pinning, options, and removal.
//!
//! Per-extension controls encode their target in the identifier as `kind:extension id[:space id]`.

use std::path::PathBuf;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSButton, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSPopUpButton, NSSwitch, NSTextField, NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::WindowController;
use super::settings_window::Row;
use crate::cocoa::TargetAction;
use crate::extensions::{self, Installed, PRIVATE_KEY, Source, install};

/// Width of the Chrome Web Store URL field.
const STORE_FIELD_WIDTH: f64 = 320.0;

const STORE_FIELD_HEIGHT: f64 = 24.0;

/// Identifier kinds for per-extension switches and buttons.
const KIND_SPACE: &str = "space";
const KIND_PRIVATE: &str = "private";
const KIND_PINNED: &str = "pinned";
const KIND_OPTIONS: &str = "options";
const KIND_REMOVE: &str = "remove";

impl WindowController {
    pub(super) fn extension_sections(&self) -> Vec<(Option<String>, Vec<Row>)> {
        let mut sections = vec![(Some("追加".to_owned()), self.extension_add_rows())];
        for entry in extensions::installed() {
            let heading = extension_heading(&entry);
            sections.push((Some(heading), self.extension_rows(&entry)));
        }
        sections
    }

    fn extension_add_rows(&self) -> Vec<Row> {
        vec![
            Row {
                title: "Chrome ウェブストア".into(),
                description: Some("拡張のページの URL を入れて追加します".into()),
                control: self.settings_button("追加…", sel!(addExtensionFromStore:)),
            },
            Row {
                title: "ファイル".into(),
                description: Some(
                    "Chrome の拡張（.crx）、ZIP、manifest.json の入ったフォルダ".into(),
                ),
                control: self.settings_button("選ぶ…", sel!(addExtensionFromFile:)),
            },
            Row {
                title: "Safari 拡張".into(),
                description: Some("インストール済みのアプリに入っている拡張".into()),
                control: self.safari_extension_popup(),
            },
        ]
    }

    /// Item tags are indices into the found extensions.
    fn safari_extension_popup(&self) -> Retained<NSView> {
        let mtm = self.mtm();
        let popup = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
            true,
        );
        // In a pull-down menu the first item is the button title.
        popup.addItemWithTitle(&NSString::from_str("追加"));
        let found = install::safari_extensions();
        if found.is_empty() {
            popup.addItemWithTitle(&NSString::from_str("見つかりません"));
            if let Some(item) = popup.lastItem() {
                item.setEnabled(false);
            }
            popup.setAutoenablesItems(false);
        }
        for (index, (name, _)) in found.iter().enumerate() {
            popup.addItemWithTitle(&NSString::from_str(name));
            if let Some(item) = popup.lastItem() {
                item.setTag(isize::try_from(index).unwrap_or(0));
                item.set_target_action(self, sel!(addSafariExtension:));
            }
        }
        Retained::into_super(Retained::into_super(Retained::into_super(popup)))
    }

    fn extension_rows(&self, entry: &Installed) -> Vec<Row> {
        let extension = extensions::extension(&entry.id);
        let mut info = vec![source_text(&entry.source)];
        if let Some(error) = extensions::failure(&entry.id) {
            info.push(format!("読み込めませんでした: {error}"));
        }
        if let Some(extension) = &extension {
            let unsupported = extensions::unsupported_permissions(extension);
            if !unsupported.is_empty() {
                info.push(format!("使えない権限: {}", unsupported.join("、")));
            }
        }
        // SAFETY: Reads properties of a loaded extension.
        let description = extension
            .as_ref()
            .and_then(|e| unsafe { e.displayDescription() })
            .map_or_else(|| "説明はありません".to_owned(), |d| d.to_string());
        let mut rows = vec![Row {
            title: description,
            description: Some(info.join("\n")),
            control: self.extension_button("削除…", KIND_REMOVE, &entry.id),
        }];
        for space in crate::space::all() {
            rows.push(Row {
                title: space.name.clone(),
                description: None,
                control: self.extension_switch(
                    entry.is_enabled(&space.id),
                    &format!("{KIND_SPACE}:{}:{}", entry.id, space.id),
                ),
            });
        }
        rows.push(Row {
            title: "プライベートウィンドウ".into(),
            description: Some("プライベートウィンドウのページでも動かします".into()),
            control: self.extension_switch(entry.private, &format!("{KIND_PRIVATE}:{}", entry.id)),
        });
        rows.push(Row {
            title: "ツールバーに表示".into(),
            description: Some("表示しないものは、パズルのボタンから使えます".into()),
            control: self.extension_switch(entry.pinned, &format!("{KIND_PINNED}:{}", entry.id)),
        });
        if extension
            .as_ref()
            // SAFETY: Reads properties of a loaded extension.
            .is_some_and(|e| unsafe { e.hasOptionsPage() })
        {
            rows.push(Row {
                title: "拡張の設定".into(),
                description: Some("表示中のスペースのタブで開きます".into()),
                control: self.extension_button("開く", KIND_OPTIONS, &entry.id),
            });
        }
        rows
    }

    fn extension_switch(&self, on: bool, identifier: &str) -> Retained<NSView> {
        let view = self.settings_switch(on, sel!(extensionSwitchChanged:));
        view.setIdentifier(Some(&NSString::from_str(identifier)));
        view
    }

    fn extension_button(&self, title: &str, kind: &str, id: &str) -> Retained<NSView> {
        let view = self.settings_button(title, sel!(extensionButtonPressed:));
        view.setIdentifier(Some(&NSString::from_str(&format!("{kind}:{id}"))));
        view
    }

    pub(crate) fn extension_switch_changed(sender: &NSSwitch) {
        let on = sender.state() == objc2_app_kit::NSControlStateValueOn;
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        let parts: Vec<&str> = identifier.splitn(3, ':').collect();
        match parts.as_slice() {
            [KIND_SPACE, id, space] => extensions::set_enabled(id, space, on),
            [KIND_PRIVATE, id] => extensions::set_enabled(id, PRIVATE_KEY, on),
            [KIND_PINNED, id] => extensions::set_pinned(id, on),
            _ => {}
        }
    }

    pub(crate) fn extension_button_pressed(&self, sender: &NSButton) {
        let identifier = sender.identifier().map_or_default(|i| i.to_string());
        match identifier.split_once(':') {
            Some((KIND_REMOVE, id)) => self.confirm_remove_extension(id),
            Some((KIND_OPTIONS, id)) => self.open_extension_options(id),
            _ => {}
        }
    }

    fn present_settings_sheet(
        &self,
        alert: &NSAlert,
        on_response: impl Fn(NSModalResponse) + 'static,
    ) {
        let Some(window) = self.settings_window() else {
            return;
        };
        // The completion handler keeps the NSAlert alive until the sheet closes.
        let keep = alert.retain_alert();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let _ = &keep;
            on_response(response);
        });
        alert.beginSheetModalForWindow_completionHandler(&window, Some(&handler));
    }

    fn show_settings_message(&self, title: &str, message: &str) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        self.present_settings_sheet(&alert, |_| {});
    }

    fn confirm_remove_extension(&self, id: &str) {
        let name = extensions::installed()
            .iter()
            .find(|e| e.id == id)
            .map_or_default(extension_heading);
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&format!("「{name}」を削除しますか")));
        alert.setInformativeText(&NSString::from_str(
            "拡張のファイルと、拡張がすべてのスペースに保存した設定とデータを削除します。",
        ));
        alert.addButtonWithTitle(&NSString::from_str("削除"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let id = id.to_owned();
        let mtm = self.mtm();
        self.present_settings_sheet(&alert, move |response| {
            if response == NSAlertFirstButtonReturn {
                extensions::remove(mtm, &id);
            }
        });
    }

    /// Opens the extension's options page in a tab of the front window's current space.
    fn open_extension_options(&self, id: &str) {
        let Some(front) = super::front_controller() else {
            return;
        };
        let key = if front.is_private() {
            PRIVATE_KEY.to_owned()
        } else {
            front.current_space().unwrap_or_default()
        };
        let url = extensions::contexts(&key)
            .into_iter()
            .find(|(entry, _)| entry.id == id)
            // SAFETY: Reads properties of a loaded extension context.
            .and_then(|(_, context)| unsafe { context.optionsPageURL() })
            .and_then(|u| u.absoluteString())
            .and_then(|s| url::Url::parse(&s.to_string()).ok());
        let Some(url) = url else {
            self.show_settings_message(
                "拡張の設定を開けません",
                "表示中のスペースでこの拡張を有効にしてください。",
            );
            return;
        };
        let space = (key != PRIVATE_KEY).then_some(key);
        front.add_tab(space, Some(&url));
        if let Some(window) = front.window() {
            window.makeKeyAndOrderFront(None);
        }
    }

    pub(crate) fn add_extension_from_store(&self) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Chrome ウェブストアから追加"));
        alert.setInformativeText(&NSString::from_str(
            "chromewebstore.google.com の拡張のページの URL を入れてください。",
        ));
        alert.addButtonWithTitle(&NSString::from_str("追加"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(STORE_FIELD_WIDTH, STORE_FIELD_HEIGHT),
            ),
        );
        field.setPlaceholderString(Some(&NSString::from_str(
            "https://chromewebstore.google.com/detail/…",
        )));
        alert.setAccessoryView(Some(&field));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&field));
        let this = self.retain();
        self.present_settings_sheet(&alert, move |response| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let input = field.stringValue().to_string();
            let this_for_done = this.clone();
            install::from_store(mtm, &input, move |result| {
                this_for_done.confirm_install(result);
            });
        });
    }

    pub(crate) fn add_extension_from_file(&self) {
        let Some(window) = self.settings_window() else {
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(&NSString::from_str(
            "Chrome の拡張（.crx）、ZIP、manifest.json の入ったフォルダを選んでください",
        )));
        let this = self.retain();
        let panel_for_handler = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response != NSModalResponseOK {
                return;
            }
            let Some(path) = panel_for_handler
                .URL()
                .and_then(|u| u.path())
                .map(|p| PathBuf::from(p.to_string()))
            else {
                return;
            };
            let this_for_done = this.clone();
            install::from_file(this.mtm(), &path, move |result| {
                this_for_done.confirm_install(result);
            });
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }

    pub(crate) fn add_safari_extension(&self, index: isize) {
        let found = install::safari_extensions();
        let Some((_, path)) = usize::try_from(index).ok().and_then(|i| found.get(i)) else {
            return;
        };
        let this = self.retain();
        install::from_safari(self.mtm(), path, move |result| this.confirm_install(result));
    }

    /// Shows the loaded extension's name and permissions and asks whether to install it.
    fn confirm_install(&self, result: Result<install::Pending, String>) {
        let pending = match result {
            Ok(pending) => pending,
            Err(message) => {
                self.show_settings_message("拡張機能を追加できません", &message);
                return;
            }
        };
        let extension = &pending.extension;
        // SAFETY: Reads properties of a loaded extension.
        let (name, version, permissions, patterns) = unsafe {
            (
                extension
                    .displayName()
                    .map_or_else(|| "拡張機能".to_owned(), |n| n.to_string()),
                extension
                    .displayVersion()
                    .map_or_else(String::new, |v| v.to_string()),
                extension
                    .requestedPermissions()
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>(),
                extension
                    .requestedPermissionMatchPatterns()
                    .iter()
                    .map(|p| p.string().to_string())
                    .collect::<Vec<_>>(),
            )
        };
        let mut lines = Vec::new();
        if !patterns.is_empty() {
            lines.push(format!("読み書きするサイト: {}", patterns.join("、")));
        }
        if !permissions.is_empty() {
            let mut permissions = permissions;
            permissions.sort();
            lines.push(format!("権限: {}", permissions.join("、")));
        }
        let unsupported = extensions::unsupported_permissions(extension);
        if !unsupported.is_empty() {
            lines.push(format!(
                "使えない権限: {}（この機能を使う部分は動きません）",
                unsupported.join("、")
            ));
        }
        lines.push("すべてのスペースで有効にします（設定で切り替えられます）。".to_owned());
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&format!(
            "「{name}」{version} を追加しますか"
        )));
        alert.setInformativeText(&NSString::from_str(&lines.join("\n\n")));
        // SAFETY: Reads the loaded extension's icon to use as the sheet icon.
        unsafe {
            if let Some(icon) = extension.iconForSize(NSSize::new(64.0, 64.0)) {
                alert.setIcon(Some(&icon));
            }
        }
        alert.addButtonWithTitle(&NSString::from_str("追加"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        // The completion handler is a reusable Fn, so take the pending install only once.
        let pending = Rc::new(std::cell::RefCell::new(Some(pending)));
        let this = self.retain();
        self.present_settings_sheet(&alert, move |response| {
            let Some(pending) = pending.borrow_mut().take() else {
                return;
            };
            if response != NSAlertFirstButtonReturn {
                pending.discard();
                return;
            }
            if let Err(message) = install::commit(&pending) {
                this.show_settings_message("拡張機能を追加できません", &message);
            }
        });
    }
}

fn extension_heading(entry: &Installed) -> String {
    // SAFETY: Reads properties of a loaded extension.
    let name = extensions::extension(&entry.id)
        .and_then(|e| unsafe { e.displayName() })
        .map_or_else(|| "読み込めない拡張機能".to_owned(), |n| n.to_string());
    if entry.version.is_empty() {
        name
    } else {
        format!("{name}  {}", entry.version)
    }
}

fn source_text(source: &Source) -> String {
    match source {
        Source::Store(_) => "Chrome ウェブストア（1 日 1 回、更新を確かめます）".to_owned(),
        Source::File => "ファイルから追加".to_owned(),
        Source::Safari => "Safari 拡張".to_owned(),
    }
}

/// Strong reference that keeps an NSAlert alive until its sheet closes.
trait RetainAlert {
    fn retain_alert(&self) -> Retained<NSAlert>;
}

impl RetainAlert for NSAlert {
    fn retain_alert(&self) -> Retained<NSAlert> {
        objc2::Message::retain(self)
    }
}
