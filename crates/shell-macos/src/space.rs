// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! スペース。タブ・Cookie などのサイトのデータ・履歴・ブックマークを、スペースごとに分ける。
//!
//! 一覧（名前・アイコン・色・並び）は NSUserDefaults に保存する。
//! 最初からある「Personal」は、スペースを入れる前のデータ（既定のデータストア・履歴）をそのまま使う。

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSColor;
use objc2_foundation::{NSArray, NSDictionary, NSString, NSUUID, NSUserDefaults};

/// スペースの一覧を保存する NSUserDefaults のキー
const DEFAULTS_SPACES: &str = "Spaces";

/// 改称（ワークスペース → スペース）の前のキー。読めたら新しいキーに移して消す
const LEGACY_DEFAULTS_SPACES: &str = "Workspaces";

/// 最初からあるスペースの ID（スペースを入れる前のデータを使う）
pub(crate) const PERSONAL_ID: &str = "personal";

/// 最初からあるスペースの名前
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

/// スペースの色
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpaceColor {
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

impl SpaceColor {
    pub(crate) const ALL: [SpaceColor; 9] = [
        SpaceColor::Blue,
        SpaceColor::Purple,
        SpaceColor::Pink,
        SpaceColor::Red,
        SpaceColor::Orange,
        SpaceColor::Yellow,
        SpaceColor::Green,
        SpaceColor::Teal,
        SpaceColor::Gray,
    ];

    /// 保存するときの値
    fn key(self) -> &'static str {
        match self {
            SpaceColor::Blue => "blue",
            SpaceColor::Purple => "purple",
            SpaceColor::Pink => "pink",
            SpaceColor::Red => "red",
            SpaceColor::Orange => "orange",
            SpaceColor::Yellow => "yellow",
            SpaceColor::Green => "green",
            SpaceColor::Teal => "teal",
            SpaceColor::Gray => "gray",
        }
    }

    fn from_key(key: &str) -> Option<SpaceColor> {
        Self::ALL.into_iter().find(|color| color.key() == key)
    }

    /// 色の名前（メニューに出す）
    pub(crate) fn title(self) -> &'static str {
        match self {
            SpaceColor::Blue => "青",
            SpaceColor::Purple => "紫",
            SpaceColor::Pink => "ピンク",
            SpaceColor::Red => "赤",
            SpaceColor::Orange => "オレンジ",
            SpaceColor::Yellow => "黄",
            SpaceColor::Green => "緑",
            SpaceColor::Teal => "ティール",
            SpaceColor::Gray => "グレー",
        }
    }

    /// システムの色（ダークモードやコントラストの設定に合わせて変わる）
    pub(crate) fn color(self) -> Retained<NSColor> {
        match self {
            SpaceColor::Blue => NSColor::systemBlueColor(),
            SpaceColor::Purple => NSColor::systemPurpleColor(),
            SpaceColor::Pink => NSColor::systemPinkColor(),
            SpaceColor::Red => NSColor::systemRedColor(),
            SpaceColor::Orange => NSColor::systemOrangeColor(),
            SpaceColor::Yellow => NSColor::systemYellowColor(),
            SpaceColor::Green => NSColor::systemGreenColor(),
            SpaceColor::Teal => NSColor::systemTealColor(),
            SpaceColor::Gray => NSColor::systemGrayColor(),
        }
    }
}

/// スペース 1 つ
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Space {
    /// 一意な ID（Personal 以外は UUID。サイトのデータの保存先にも使う）
    pub(crate) id: String,
    pub(crate) name: String,
    /// アイコン（SF Symbols の名前）
    pub(crate) symbol: String,
    pub(crate) color: SpaceColor,
}

impl Space {
    fn personal() -> Space {
        Space {
            id: PERSONAL_ID.to_owned(),
            name: PERSONAL_NAME.to_owned(),
            symbol: "person".to_owned(),
            color: SpaceColor::Blue,
        }
    }
}

thread_local! {
    /// スペースの一覧（初めて使うときに NSUserDefaults から読む）
    static SPACES: RefCell<Option<Vec<Space>>> = const { RefCell::new(None) };
}

fn with_spaces<R>(f: impl FnOnce(&mut Vec<Space>) -> R) -> R {
    SPACES.with(|cell| {
        let mut cell = cell.borrow_mut();
        f(cell.get_or_insert_with(load))
    })
}

/// スペースの一覧（並びの順。少なくとも 1 つある）
pub(crate) fn all() -> Vec<Space> {
    with_spaces(|spaces| spaces.clone())
}

/// ID のスペース
pub(crate) fn get(id: &str) -> Option<Space> {
    with_spaces(|spaces| spaces.iter().find(|w| w.id == id).cloned())
}

/// 最初のスペースの ID（タブのスペースが分からないときに使う）
pub(crate) fn first_id() -> String {
    with_spaces(|spaces| {
        spaces
            .first()
            .map_or_else(|| PERSONAL_ID.to_owned(), |w| w.id.clone())
    })
}

/// スペースを末尾に足す
pub(crate) fn add(name: &str, symbol: &str, color: SpaceColor) -> Space {
    let space = Space {
        id: NSUUID::UUID().UUIDString().to_string(),
        name: name.to_owned(),
        symbol: symbol.to_owned(),
        color,
    };
    with_spaces(|spaces| {
        spaces.push(space.clone());
        save(spaces);
    });
    space
}

/// スペースの名前・アイコン・色を変える
pub(crate) fn update(space: &Space) {
    with_spaces(|spaces| {
        if let Some(found) = spaces.iter_mut().find(|w| w.id == space.id) {
            *found = space.clone();
            save(spaces);
        }
    });
}

/// スペースを一覧から外す（最後の 1 つは外さない）。外したら true
pub(crate) fn remove(id: &str) -> bool {
    with_spaces(|spaces| {
        if spaces.len() <= 1 {
            return false;
        }
        let before = spaces.len();
        spaces.retain(|w| w.id != id);
        let removed = spaces.len() != before;
        if removed {
            save(spaces);
        }
        removed
    })
}

/// 保存しないか（一時プロファイルでは一覧も保存しない）
fn is_temporary() -> bool {
    crate::profile::is_temporary()
}

fn load() -> Vec<Space> {
    if is_temporary() {
        return vec![Space::personal()];
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    let legacy = NSString::from_str(LEGACY_DEFAULTS_SPACES);
    let (saved, migrated) = match defaults.arrayForKey(&NSString::from_str(DEFAULTS_SPACES)) {
        Some(array) => (Some(array), false),
        None => (defaults.arrayForKey(&legacy), true),
    };
    let spaces: Vec<Space> =
        saved.map_or_default(|array| array.iter().filter_map(|item| decode(&item)).collect());
    // 古いキーから読めたら、新しいキーに保存し直して古いキーを消す
    if migrated && !spaces.is_empty() {
        save(&spaces);
        defaults.removeObjectForKey(&legacy);
    }
    if spaces.is_empty() {
        vec![Space::personal()]
    } else {
        spaces
    }
}

fn save(spaces: &[Space]) {
    if is_temporary() {
        return;
    }
    let items: Vec<Retained<NSDictionary<NSString, NSString>>> =
        spaces.iter().map(encode).collect();
    let array = NSArray::from_retained_slice(&items);
    // SAFETY: NSString だけの辞書の配列（プロパティリストとして保存できる値）を入れる
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_SPACES));
    }
}

fn encode(space: &Space) -> Retained<NSDictionary<NSString, NSString>> {
    let keys = [
        NSString::from_str("id"),
        NSString::from_str("name"),
        NSString::from_str("symbol"),
        NSString::from_str("color"),
    ];
    let values = [
        NSString::from_str(&space.id),
        NSString::from_str(&space.name),
        NSString::from_str(&space.symbol),
        NSString::from_str(space.color.key()),
    ];
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    NSDictionary::from_retained_objects(&key_refs, &values)
}

fn decode(item: &AnyObject) -> Option<Space> {
    let dictionary = item.downcast_ref::<NSDictionary>()?;
    let text = |key: &str| {
        dictionary
            .objectForKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|value| value.to_string())
    };
    Some(Space {
        id: text("id")?,
        name: text("name").unwrap_or_default(),
        symbol: text("symbol").unwrap_or_else(|| "person".to_owned()),
        color: text("color")
            .and_then(|key| SpaceColor::from_key(&key))
            .unwrap_or(SpaceColor::Blue),
    })
}
