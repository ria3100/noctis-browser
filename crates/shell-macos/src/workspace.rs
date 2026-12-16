// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ワークスペース。タブ・Cookie などのサイトのデータ・履歴・ブックマークを、ワークスペースごとに分ける。
//!
//! 一覧（名前・アイコン・色・並び）は NSUserDefaults に保存する。
//! 最初からある「Personal」は、ワークスペースを入れる前のデータ（既定のデータストア・履歴）をそのまま使う。

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSColor;
use objc2_foundation::{NSArray, NSDictionary, NSString, NSUUID, NSUserDefaults};

/// ワークスペースの一覧を保存する NSUserDefaults のキー
const DEFAULTS_WORKSPACES: &str = "Workspaces";

/// 最初からあるワークスペースの ID（ワークスペースを入れる前のデータを使う）
pub(crate) const PERSONAL_ID: &str = "personal";

/// 最初からあるワークスペースの名前
const PERSONAL_NAME: &str = "Personal";

/// 選べるアイコン（SF Symbols の名前と、VoiceOver で読む説明）
pub(crate) const SYMBOLS: &[(&str, &str)] = &[
    ("person", "人"),
    ("briefcase", "かばん"),
    ("house", "家"),
    ("book", "本"),
    ("graduationcap", "学校"),
    ("hammer", "ハンマー"),
    ("paintbrush", "筆"),
    ("flask", "フラスコ"),
    ("cart", "カート"),
    ("airplane", "飛行機"),
    ("gamecontroller", "ゲーム"),
    ("music.note", "音楽"),
    ("heart", "ハート"),
    ("star", "星"),
];

/// ワークスペースの色
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkspaceColor {
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Gray,
}

impl WorkspaceColor {
    pub(crate) const ALL: [WorkspaceColor; 9] = [
        WorkspaceColor::Blue,
        WorkspaceColor::Purple,
        WorkspaceColor::Pink,
        WorkspaceColor::Red,
        WorkspaceColor::Orange,
        WorkspaceColor::Yellow,
        WorkspaceColor::Green,
        WorkspaceColor::Teal,
        WorkspaceColor::Gray,
    ];

    /// 保存するときの値
    fn key(self) -> &'static str {
        match self {
            WorkspaceColor::Blue => "blue",
            WorkspaceColor::Purple => "purple",
            WorkspaceColor::Pink => "pink",
            WorkspaceColor::Red => "red",
            WorkspaceColor::Orange => "orange",
            WorkspaceColor::Yellow => "yellow",
            WorkspaceColor::Green => "green",
            WorkspaceColor::Teal => "teal",
            WorkspaceColor::Gray => "gray",
        }
    }

    fn from_key(key: &str) -> Option<WorkspaceColor> {
        Self::ALL.into_iter().find(|color| color.key() == key)
    }

    /// 色の名前（メニューに出す）
    pub(crate) fn title(self) -> &'static str {
        match self {
            WorkspaceColor::Blue => "青",
            WorkspaceColor::Purple => "紫",
            WorkspaceColor::Pink => "ピンク",
            WorkspaceColor::Red => "赤",
            WorkspaceColor::Orange => "オレンジ",
            WorkspaceColor::Yellow => "黄",
            WorkspaceColor::Green => "緑",
            WorkspaceColor::Teal => "ティール",
            WorkspaceColor::Gray => "グレー",
        }
    }

    /// システムの色（ダークモードやコントラストの設定に合わせて変わる）
    pub(crate) fn color(self) -> Retained<NSColor> {
        match self {
            WorkspaceColor::Blue => NSColor::systemBlueColor(),
            WorkspaceColor::Purple => NSColor::systemPurpleColor(),
            WorkspaceColor::Pink => NSColor::systemPinkColor(),
            WorkspaceColor::Red => NSColor::systemRedColor(),
            WorkspaceColor::Orange => NSColor::systemOrangeColor(),
            WorkspaceColor::Yellow => NSColor::systemYellowColor(),
            WorkspaceColor::Green => NSColor::systemGreenColor(),
            WorkspaceColor::Teal => NSColor::systemTealColor(),
            WorkspaceColor::Gray => NSColor::systemGrayColor(),
        }
    }
}

/// ワークスペース 1 つ
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Workspace {
    /// 一意な ID（Personal 以外は UUID。サイトのデータの保存先にも使う）
    pub(crate) id: String,
    pub(crate) name: String,
    /// アイコン（SF Symbols の名前）
    pub(crate) symbol: String,
    pub(crate) color: WorkspaceColor,
}

impl Workspace {
    fn personal() -> Workspace {
        Workspace {
            id: PERSONAL_ID.to_owned(),
            name: PERSONAL_NAME.to_owned(),
            symbol: "person".to_owned(),
            color: WorkspaceColor::Blue,
        }
    }
}

thread_local! {
    /// ワークスペースの一覧（初めて使うときに NSUserDefaults から読む）
    static WORKSPACES: RefCell<Option<Vec<Workspace>>> = const { RefCell::new(None) };
}

fn with_workspaces<R>(f: impl FnOnce(&mut Vec<Workspace>) -> R) -> R {
    WORKSPACES.with(|cell| {
        let mut cell = cell.borrow_mut();
        f(cell.get_or_insert_with(load))
    })
}

/// ワークスペースの一覧（並びの順。少なくとも 1 つある）
pub(crate) fn all() -> Vec<Workspace> {
    with_workspaces(|workspaces| workspaces.clone())
}

/// ID のワークスペース
pub(crate) fn get(id: &str) -> Option<Workspace> {
    with_workspaces(|workspaces| workspaces.iter().find(|w| w.id == id).cloned())
}

/// 最初のワークスペースの ID（タブのワークスペースが分からないときに使う）
pub(crate) fn first_id() -> String {
    with_workspaces(|workspaces| {
        workspaces
            .first()
            .map_or_else(|| PERSONAL_ID.to_owned(), |w| w.id.clone())
    })
}

/// ワークスペースを末尾に足す
pub(crate) fn add(name: &str, symbol: &str, color: WorkspaceColor) -> Workspace {
    let workspace = Workspace {
        id: NSUUID::UUID().UUIDString().to_string(),
        name: name.to_owned(),
        symbol: symbol.to_owned(),
        color,
    };
    with_workspaces(|workspaces| {
        workspaces.push(workspace.clone());
        save(workspaces);
    });
    workspace
}

/// ワークスペースの名前・アイコン・色を変える
pub(crate) fn update(workspace: &Workspace) {
    with_workspaces(|workspaces| {
        if let Some(found) = workspaces.iter_mut().find(|w| w.id == workspace.id) {
            *found = workspace.clone();
            save(workspaces);
        }
    });
}

/// ワークスペースを一覧から外す（最後の 1 つは外さない）。外したら true
pub(crate) fn remove(id: &str) -> bool {
    with_workspaces(|workspaces| {
        if workspaces.len() <= 1 {
            return false;
        }
        let before = workspaces.len();
        workspaces.retain(|w| w.id != id);
        let removed = workspaces.len() != before;
        if removed {
            save(workspaces);
        }
        removed
    })
}

/// 保存しないか（一時プロファイルでは一覧も保存しない）
fn is_temporary() -> bool {
    crate::profile::is_temporary()
}

fn load() -> Vec<Workspace> {
    if is_temporary() {
        return vec![Workspace::personal()];
    }
    let saved = NSUserDefaults::standardUserDefaults()
        .arrayForKey(&NSString::from_str(DEFAULTS_WORKSPACES));
    let workspaces: Vec<Workspace> =
        saved.map_or_default(|array| array.iter().filter_map(|item| decode(&item)).collect());
    if workspaces.is_empty() {
        vec![Workspace::personal()]
    } else {
        workspaces
    }
}

fn save(workspaces: &[Workspace]) {
    if is_temporary() {
        return;
    }
    let items: Vec<Retained<NSDictionary<NSString, NSString>>> =
        workspaces.iter().map(encode).collect();
    let array = NSArray::from_retained_slice(&items);
    // SAFETY: NSString だけの辞書の配列（プロパティリストとして保存できる値）を入れる
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_WORKSPACES));
    }
}

fn encode(workspace: &Workspace) -> Retained<NSDictionary<NSString, NSString>> {
    let keys = [
        NSString::from_str("id"),
        NSString::from_str("name"),
        NSString::from_str("symbol"),
        NSString::from_str("color"),
    ];
    let values = [
        NSString::from_str(&workspace.id),
        NSString::from_str(&workspace.name),
        NSString::from_str(&workspace.symbol),
        NSString::from_str(workspace.color.key()),
    ];
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    NSDictionary::from_retained_objects(&key_refs, &values)
}

fn decode(item: &AnyObject) -> Option<Workspace> {
    let dictionary = item.downcast_ref::<NSDictionary>()?;
    let text = |key: &str| {
        dictionary
            .objectForKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|value| value.to_string())
    };
    Some(Workspace {
        id: text("id")?,
        name: text("name").unwrap_or_default(),
        symbol: text("symbol").unwrap_or_else(|| "person".to_owned()),
        color: text("color")
            .and_then(|key| WorkspaceColor::from_key(&key))
            .unwrap_or(WorkspaceColor::Blue),
    })
}
