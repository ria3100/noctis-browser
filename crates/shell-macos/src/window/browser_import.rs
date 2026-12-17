// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 「ファイル」>「ほかのブラウザから取り込む…」。Safari・Chrome 系・Firefox 系のブックマークと履歴を、
//! 選んだスペースに足す（読み込みは `noctis_storage::import`。Safari のブックマークだけはここで読む）。

use std::path::{Path, PathBuf};

use noctis_storage::import::{self, Family, ImportError, Source};
use noctis_storage::{Bookmark, HistoryEntry};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSButton, NSControlStateValueOn, NSModalResponse,
    NSPopUpButton, NSTextAlignment, NSTextField, NSView, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSPoint, NSPropertyListReadOptions, NSPropertyListSerialization,
    NSRect, NSSize, NSString, NSURL,
};

use super::WindowController;
use super::agent_prompt_settings::choice_popup;

/// シートの、見出しの幅・欄の幅・1 行の高さ
const LABEL_WIDTH: f64 = 90.0;
const FIELD_WIDTH: f64 = 280.0;
const ROW_HEIGHT: f64 = 30.0;

/// システム設定の「フルディスクアクセス」を開く URL
const FULL_DISK_ACCESS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Safari のリーディングリストのフォルダ（ブックマークとしては取り込まない）
const SAFARI_READING_LIST: &str = "com.apple.ReadingList";

/// 取り込むもの
#[derive(Clone, Copy)]
struct Choice {
    bookmarks: bool,
    history: bool,
}

/// 取り込んだ件数
struct Imported {
    bookmarks: usize,
    history: usize,
}

/// ホームフォルダ
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Safari の Bookmarks.plist のブックマーク（フォルダは平らにする。リーディングリストは除く）
fn safari_bookmarks(profile: &Path) -> Result<Vec<Bookmark>, ImportError> {
    let path = profile.join("Bookmarks.plist");
    // 先に Rust で開いて、読ませてもらえないか（フルディスクアクセスがないなど）を確かめる
    let bytes = std::fs::read(&path)?;
    let data = NSData::with_bytes(&bytes);
    // SAFETY: format に null を渡してよい（形式を受け取らない）。data はこの関数の間生きている
    let root = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            &data,
            NSPropertyListReadOptions::Immutable,
            std::ptr::null_mut(),
        )
    }
    .map_err(|_| ImportError::Format)?;
    let mut out = Vec::new();
    walk_safari(&root, &mut out);
    Ok(out)
}

/// plist の辞書の文字列の値
fn plist_string(dict: &NSDictionary, key: &str) -> Option<String> {
    dict.objectForKey(&NSString::from_str(key))
        .and_then(|v| v.downcast::<NSString>().ok())
        .map(|s| s.to_string())
}

fn walk_safari(node: &AnyObject, out: &mut Vec<Bookmark>) {
    let Some(dict) = node.downcast_ref::<NSDictionary>() else {
        return;
    };
    match plist_string(dict, "WebBookmarkType").as_deref() {
        Some("WebBookmarkTypeLeaf") => {
            let url = plist_string(dict, "URLString").unwrap_or_default();
            if import::is_web_url(&url) {
                let title = dict
                    .objectForKey(&NSString::from_str("URIDictionary"))
                    .and_then(|v| v.downcast::<NSDictionary>().ok())
                    .and_then(|d| plist_string(&d, "title"))
                    .unwrap_or_default();
                out.push(Bookmark {
                    url,
                    title,
                    created: 0,
                });
            }
        }
        Some("WebBookmarkTypeList") => {
            if plist_string(dict, "Title").as_deref() == Some(SAFARI_READING_LIST) {
                return;
            }
            if let Some(children) = dict
                .objectForKey(&NSString::from_str("Children"))
                .and_then(|v| v.downcast::<NSArray>().ok())
            {
                for child in &children {
                    walk_safari(&child, out);
                }
            }
        }
        _ => {}
    }
}

/// ブックマークを読む（Safari はここで、ほかは storage で）
fn read_bookmarks(source: &Source) -> Result<Vec<Bookmark>, ImportError> {
    if source.family == Family::Safari {
        safari_bookmarks(&source.profile)
    } else {
        import::read_bookmarks(source)
    }
}

/// `source` から `space` に取り込む
fn run_import(source: &Source, space: &str, choice: Choice) -> Result<Imported, ImportError> {
    let read_marks: Vec<Bookmark> = if choice.bookmarks {
        read_bookmarks(source)?
    } else {
        Vec::new()
    };
    let read_history: Vec<HistoryEntry> = if choice.history {
        import::read_history(source)?
    } else {
        Vec::new()
    };
    let now = crate::library::now();
    // 追加した時刻が分からないものは、いまにする
    let read_marks: Vec<Bookmark> = read_marks
        .into_iter()
        .map(|b| Bookmark {
            created: if b.created > 0 { b.created } else { now },
            ..b
        })
        .collect();
    let result = crate::library::with_storage(space, |storage| {
        let bookmarks = storage.import_bookmarks(&read_marks)?;
        let history = storage.import_history(&read_history)?;
        Ok::<_, noctis_storage::Error>(Imported { bookmarks, history })
    });
    match result {
        Some(Ok(imported)) => Ok(imported),
        Some(Err(error)) => Err(ImportError::Sqlite(error)),
        None => Err(ImportError::NotFound),
    }
}

/// 読めなかったときの説明
fn error_message(source: &Source, error: &ImportError) -> String {
    match error {
        ImportError::NoPermission => format!(
            "macOS が {} のデータを読ませませんでした。システム設定の「プライバシーとセキュリティ」>「フルディスクアクセス」で noctis を許可してから、もう一度試してください。",
            source.name
        ),
        ImportError::NotFound => format!("{} のデータが見つかりませんでした。", source.name),
        ImportError::Format => format!("{} のデータの形式を読めませんでした。", source.name),
        ImportError::Io(e) => format!("{} のデータを読めませんでした（{e}）。", source.name),
        ImportError::Sqlite(e) => {
            format!("{} のデータベースを読めませんでした（{e}）。", source.name)
        }
    }
}

/// 見出しを置く
fn add_label(form: &NSView, text: &str, y: f64) {
    let label = NSTextField::labelWithString(&NSString::from_str(text), form.mtm());
    label.setAlignment(NSTextAlignment::Right);
    label.setFrame(NSRect::new(
        NSPoint::new(0.0, y + 4.0),
        NSSize::new(LABEL_WIDTH, 20.0),
    ));
    form.addSubview(&label);
}

/// チェックボックス（入れた状態）
fn checkbox(form: &NSView, title: &str, x: f64, y: f64) -> Retained<NSButton> {
    // SAFETY: target・action は持たせない（値を後で読むだけ）
    let button = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(title),
            None,
            None,
            form.mtm(),
        )
    };
    button.setState(NSControlStateValueOn);
    button.setFrame(NSRect::new(
        NSPoint::new(x, y + 2.0),
        NSSize::new(120.0, 22.0),
    ));
    form.addSubview(&button);
    button
}

impl WindowController {
    /// 「ファイル」>「ほかのブラウザから取り込む…」。取り込むブラウザ・項目・スペースを選ぶシートを出す
    pub(crate) fn import_from_browser(&self) {
        let mtm = self.mtm();
        let sources = home().map_or_default(|h| import::detect(&h));
        if sources.is_empty() {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str("取り込めるブラウザがありません"));
            alert.setInformativeText(&NSString::from_str(
                "Safari・Chrome 系（Chrome・Arc・Brave・Edge・Vivaldi・Opera）・Firefox 系（Firefox・Zen）のデータが見つかりませんでした。",
            ));
            self.present_alert_sheet(&alert, |_| {});
            return;
        }
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("ほかのブラウザから取り込む"));
        alert.setInformativeText(&NSString::from_str(
            "選んだスペースに、ブックマークと履歴を足します（同じ URL は重ねません。フォルダは平らにします）。取り込むブラウザは閉じなくてかまいません。",
        ));
        alert.addButtonWithTitle(&NSString::from_str("取り込む"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let height = ROW_HEIGHT * 4.0;
        let form = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(LABEL_WIDTH + 8.0 + FIELD_WIDTH, height),
            ),
        );
        let x = LABEL_WIDTH + 8.0;
        let row = |n: f64| height - ROW_HEIGHT * n;
        add_label(&form, "ブラウザ:", row(1.0));
        add_label(&form, "取り込む:", row(2.0));
        add_label(&form, "スペース:", row(4.0));
        let popup_frame = |n: f64| {
            NSRect::new(
                NSPoint::new(x - 3.0, row(n)),
                NSSize::new(FIELD_WIDTH + 6.0, 26.0),
            )
        };
        let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
        let browser: Retained<NSPopUpButton> = choice_popup(mtm, &names, 0, popup_frame(1.0));
        form.addSubview(&browser);
        let bookmarks = checkbox(&form, "ブックマーク", x, row(2.0));
        let history = checkbox(&form, "履歴", x, row(3.0));
        let spaces: Vec<(String, String)> = crate::space::all()
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect();
        let current = self.current_space().unwrap_or_else(crate::space::first_id);
        let space_names: Vec<&str> = spaces.iter().map(|(_, n)| n.as_str()).collect();
        let space_index = spaces
            .iter()
            .position(|(id, _)| *id == current)
            .unwrap_or(0);
        let space = choice_popup(mtm, &space_names, space_index, popup_frame(4.0));
        form.addSubview(&space);
        alert.setAccessoryView(Some(&form));
        alert.layout();
        let this = objc2::Message::retain(self);
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let index =
                |popup: &NSPopUpButton| usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            let Some(source) = sources.get(index(&browser)).cloned() else {
                return;
            };
            let Some((space_id, _)) = spaces.get(index(&space)).cloned() else {
                return;
            };
            let choice = Choice {
                bookmarks: bookmarks.state() == NSControlStateValueOn,
                history: history.state() == NSControlStateValueOn,
            };
            if !choice.bookmarks && !choice.history {
                return;
            }
            // シートを閉じてから次のシートを出す
            let this = this.clone();
            let block = block2::RcBlock::new(move || {
                this.finish_import(&source, &space_id, choice);
            });
            // SAFETY: メインキューはブロックをメインスレッドで動かす（ここもメインスレッド）
            unsafe {
                objc2_foundation::NSOperationQueue::mainQueue().addOperationWithBlock(&block);
            };
        });
    }

    /// 取り込んで、結果を見せる
    fn finish_import(&self, source: &Source, space: &str, choice: Choice) {
        let alert = NSAlert::new(self.mtm());
        match run_import(source, space, choice) {
            Ok(imported) => {
                crate::library::imported();
                alert.setMessageText(&NSString::from_str(&format!(
                    "{} から取り込みました",
                    source.name
                )));
                let mut parts = Vec::new();
                if choice.bookmarks {
                    parts.push(format!(
                        "ブックマーク {} 件（新しく足したもの）",
                        imported.bookmarks
                    ));
                }
                if choice.history {
                    parts.push(format!("履歴 {} 件", imported.history));
                }
                alert.setInformativeText(&NSString::from_str(&parts.join("、")));
                self.present_alert_sheet(&alert, |_| {});
            }
            Err(error) => {
                alert.setMessageText(&NSString::from_str("取り込めませんでした"));
                alert.setInformativeText(&NSString::from_str(&error_message(source, &error)));
                let permission = matches!(error, ImportError::NoPermission);
                if permission {
                    alert.addButtonWithTitle(&NSString::from_str("システム設定を開く"));
                    alert
                        .addButtonWithTitle(&NSString::from_str("閉じる"))
                        .setKeyEquivalent(&NSString::from_str("\u{1b}"));
                }
                self.present_alert_sheet(&alert, move |response| {
                    if permission
                        && response == NSAlertFirstButtonReturn
                        && let Some(url) =
                            NSURL::URLWithString(&NSString::from_str(FULL_DISK_ACCESS_URL))
                    {
                        NSWorkspace::sharedWorkspace().openURL(&url);
                    }
                });
            }
        }
    }
}
