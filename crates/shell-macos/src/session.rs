// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 開いているタブの保存と復元（次に起動したときに同じタブを開く）。
//!
//! ~/Library/Application Support/noctis/session.plist に、ウィンドウごとのタブ
//! （URL・タイトル・戻る / 進むの履歴）と表示中のタブを保存する。
//! 履歴は WKWebView の interactionState（WebKit が作る NSData）をそのまま保存する。
//!
//! NOCTIS_TEMPORARY_PROFILE のときは保存も復元もしない（NOCTIS_SESSION_FILE で保存先を指定したときを除く）。

use std::path::PathBuf;

use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSArray, NSData, NSDataWritingOptions, NSDictionary, NSNumber, NSPropertyListFormat,
    NSPropertyListMutabilityOptions, NSPropertyListSerialization, NSString, NSURL,
};

const VERSION: i64 = 1;

pub struct SavedTab {
    pub url: String,
    pub title: String,
    /// タブのスペースの ID（スペースを入れる前に保存したタブは None）
    pub space: Option<String>,
    /// 戻る / 進むの履歴（WKWebView の interactionState）
    pub state: Option<Retained<NSData>>,
    /// ピン留めしたタブか
    pub pinned: bool,
    /// 入れているフォルダの ID
    pub folder: Option<String>,
    /// このタブでエージェントのカラムと下部ターミナルを開いていたか
    pub chat: bool,
    pub terminal: bool,
    /// このタブの会話（エージェントのセッションの保存用の ID）
    pub chat_session: Option<String>,
}

pub struct SavedWindow {
    pub tabs: Vec<SavedTab>,
    /// 表示中のタブの位置
    pub active: usize,
    /// サイドバーでたたんでいるスペースの ID
    pub collapsed: Vec<String>,
    /// ウィンドウの位置と大きさ（NSWindow の stringWithSavedFrame の形）
    pub frame: Option<String>,
    /// サイドバーを隠していたか（保存していなければ None。そのときは NSUserDefaults の値を使う）
    pub sidebar_hidden: Option<bool>,
    /// チャットのカラムの幅と、下部ターミナルの高さ（保存していなければ None。NSUserDefaults の値を使う）
    pub chat_width: Option<f64>,
    pub terminal_height: Option<f64>,
    /// 左右に並べて表示していたタブの位置（左・右。並べていなければ None）
    pub split: Option<(usize, usize)>,
    /// 並べて表示していたときの、左の幅の割合
    pub split_ratio: Option<f64>,
}

/// 保存先（保存しないときは None）
fn path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("NOCTIS_SESSION_FILE") {
        return Some(PathBuf::from(path));
    }
    if crate::profile::is_temporary() {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/session.plist"))
}

fn key(name: &str) -> Retained<NSString> {
    NSString::from_str(name)
}

fn object<T: objc2::Message>(value: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: どの Objective-C のオブジェクトも AnyObject として扱える。
    unsafe { Retained::cast_unchecked(value) }
}

fn dictionary(entries: Vec<(&str, Retained<AnyObject>)>) -> Retained<AnyObject> {
    let keys: Vec<Retained<NSString>> = entries.iter().map(|(k, _)| key(k)).collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<Retained<AnyObject>> = entries.into_iter().map(|(_, v)| v).collect();
    object(NSDictionary::from_retained_objects(&key_refs, &values))
}

pub fn save(windows: &[SavedWindow]) {
    let Some(path) = path() else {
        return;
    };
    let windows: Vec<Retained<AnyObject>> = windows
        .iter()
        .map(|window| {
            let tabs: Vec<Retained<AnyObject>> = window
                .tabs
                .iter()
                .map(|tab| {
                    let mut entries = vec![
                        ("url", object(NSString::from_str(&tab.url))),
                        ("title", object(NSString::from_str(&tab.title))),
                    ];
                    if let Some(state) = &tab.state {
                        entries.push(("state", object(state.clone())));
                    }
                    if let Some(space) = &tab.space {
                        entries.push(("space", object(NSString::from_str(space))));
                    }
                    if tab.pinned {
                        entries.push(("pinned", object(NSNumber::numberWithBool(true))));
                    }
                    if let Some(folder) = &tab.folder {
                        entries.push(("folder", object(NSString::from_str(folder))));
                    }
                    if tab.chat {
                        entries.push(("chat", object(NSNumber::numberWithBool(true))));
                    }
                    if tab.terminal {
                        entries.push(("terminal", object(NSNumber::numberWithBool(true))));
                    }
                    if let Some(session) = &tab.chat_session {
                        entries.push(("chatSession", object(NSString::from_str(session))));
                    }
                    dictionary(entries)
                })
                .collect();
            let collapsed: Vec<Retained<NSString>> = window
                .collapsed
                .iter()
                .map(|id| NSString::from_str(id))
                .collect();
            let mut entries = vec![
                ("tabs", object(NSArray::from_retained_slice(&tabs))),
                ("active", object(NSNumber::new_usize(window.active))),
                (
                    "collapsed",
                    object(NSArray::from_retained_slice(&collapsed)),
                ),
            ];
            if let Some((left, right)) = window.split {
                let pair = [NSNumber::new_usize(left), NSNumber::new_usize(right)];
                entries.push(("split", object(NSArray::from_retained_slice(&pair))));
            }
            if let Some(ratio) = window.split_ratio {
                entries.push(("splitRatio", object(NSNumber::new_f64(ratio))));
            }
            if let Some(width) = window.chat_width {
                entries.push(("chatWidth", object(NSNumber::new_f64(width))));
            }
            if let Some(height) = window.terminal_height {
                entries.push(("terminalHeight", object(NSNumber::new_f64(height))));
            }
            if let Some(hidden) = window.sidebar_hidden {
                entries.push(("sidebarHidden", object(NSNumber::numberWithBool(hidden))));
            }
            if let Some(frame) = &window.frame {
                entries.push(("frame", object(NSString::from_str(frame))));
            }
            dictionary(entries)
        })
        .collect();
    let root = dictionary(vec![
        ("version", object(NSNumber::new_i64(VERSION))),
        ("windows", object(NSArray::from_retained_slice(&windows))),
    ]);
    // SAFETY: root は NSString・NSNumber・NSData・NSArray・NSDictionary だけでできたプロパティリスト
    let data = match unsafe {
        NSPropertyListSerialization::dataWithPropertyList_format_options_error(
            &root,
            NSPropertyListFormat::BinaryFormat_v1_0,
            0,
        )
    } {
        Ok(data) => data,
        Err(error) => {
            eprintln!("noctis: タブを保存できませんでした: {error:?}");
            return;
        }
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    if let Err(error) = data.writeToURL_options_error(&url, NSDataWritingOptions::Atomic) {
        eprintln!("noctis: タブを保存できませんでした: {error:?}");
    }
}

pub fn load() -> Vec<SavedWindow> {
    let Some(windows) = read_windows() else {
        return Vec::new();
    };
    windows
        .iter()
        .filter_map(|window| {
            let mut tabs: Vec<SavedTab> = get(&window, "tabs")?
                .downcast::<NSArray>()
                .ok()?
                .iter()
                .filter_map(|tab| {
                    let url = get(&tab, "url")?.downcast::<NSString>().ok()?.to_string();
                    let title = get(&tab, "title")
                        .and_then(|t| t.downcast::<NSString>().ok())
                        .map_or_default(|t| t.to_string());
                    let state = get(&tab, "state").and_then(|s| s.downcast::<NSData>().ok());
                    // 改称（ワークスペース → スペース）の前に保存したものは workspace のキーにある
                    let space = get(&tab, "space")
                        .or_else(|| get(&tab, "workspace"))
                        .and_then(|w| w.downcast::<NSString>().ok())
                        .map(|w| w.to_string());
                    let pinned = get(&tab, "pinned")
                        .and_then(|p| p.downcast::<NSNumber>().ok())
                        .is_some_and(|p| p.boolValue());
                    let folder = get(&tab, "folder")
                        .and_then(|f| f.downcast::<NSString>().ok())
                        .map(|f| f.to_string());
                    let flag = |key| {
                        get(&tab, key)
                            .and_then(|v| v.downcast::<NSNumber>().ok())
                            .is_some_and(|v| v.boolValue())
                    };
                    let chat_session = get(&tab, "chatSession")
                        .and_then(|s| s.downcast::<NSString>().ok())
                        .map(|s| s.to_string());
                    Some(SavedTab {
                        url,
                        title,
                        space,
                        state,
                        pinned,
                        folder,
                        chat: flag("chat"),
                        terminal: flag("terminal"),
                        chat_session,
                    })
                })
                .collect();
            let active = get(&window, "active")
                .and_then(|a| a.downcast::<NSNumber>().ok())
                .map_or(0, |a| usize::try_from(a.integerValue()).unwrap_or(0));
            let collapsed = get(&window, "collapsed")
                .and_then(|c| c.downcast::<NSArray>().ok())
                .map_or_default(|c| {
                    c.iter()
                        .filter_map(|id| id.downcast::<NSString>().ok().map(|id| id.to_string()))
                        .collect()
                });
            let frame = get(&window, "frame")
                .and_then(|f| f.downcast::<NSString>().ok())
                .map(|f| f.to_string());
            let flag = |key| {
                get(&window, key)
                    .and_then(|v| v.downcast::<NSNumber>().ok())
                    .is_some_and(|v| v.boolValue())
            };
            // タブごとに持つ前（ウィンドウで 1 つ）に保存したものは、表示中のタブで開いていたことにする
            let legacy = tabs.iter().all(|t| !t.chat && !t.terminal);
            let last = tabs.len().saturating_sub(1);
            if legacy && let Some(tab) = tabs.get_mut(active.min(last)) {
                tab.chat = flag("chat");
                tab.terminal = flag("terminal");
            }
            let number = |key| {
                get(&window, key)
                    .and_then(|v| v.downcast::<NSNumber>().ok())
                    .map(|v| v.doubleValue())
                    .filter(|v| *v > 0.0)
            };
            let chat_width = number("chatWidth");
            let terminal_height = number("terminalHeight");
            let split = split_pair(&window, tabs.len());
            let split_ratio = number("splitRatio").filter(|r| *r < 1.0);
            let sidebar_hidden = get(&window, "sidebarHidden")
                .and_then(|v| v.downcast::<NSNumber>().ok())
                .map(|v| v.boolValue());
            (!tabs.is_empty()).then(|| SavedWindow {
                active: active.min(tabs.len() - 1),
                tabs,
                collapsed,
                frame,
                sidebar_hidden,
                chat_width,
                terminal_height,
                split,
                split_ratio,
            })
        })
        .collect()
}

/// 保存したファイルを読み、ウィンドウの一覧を返す（ないか読めなければ None）
fn read_windows() -> Option<Retained<NSArray>> {
    let path = path()?;
    let data = NSData::dataWithContentsOfFile(&NSString::from_str(&path.to_string_lossy()))?;
    // SAFETY: 読み込んだファイルの中身を、変更しないプロパティリストとして読むだけ
    let root = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            &data,
            NSPropertyListMutabilityOptions::Immutable,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    get(&root, "windows").and_then(|w| w.downcast::<NSArray>().ok())
}

/// 左右に並べて表示していたタブの位置（`count` はタブの数。おかしな値なら None）
fn split_pair(window: &AnyObject, count: usize) -> Option<(usize, usize)> {
    let pair = get(window, "split")?.downcast::<NSArray>().ok()?;
    let index = |i: usize| {
        let n = pair.iter().nth(i)?.downcast::<NSNumber>().ok()?;
        usize::try_from(n.integerValue()).ok()
    };
    Some((index(0)?, index(1)?)).filter(|(l, r)| l != r && *l < count && *r < count)
}

/// 辞書（NSDictionary）の値。辞書でなければ None
fn get(dictionary: &AnyObject, name: &str) -> Option<Retained<AnyObject>> {
    let dictionary = dictionary.retain().downcast::<NSDictionary>().ok()?;
    let key = key(name);
    dictionary.objectForKey(&object(key))
}
