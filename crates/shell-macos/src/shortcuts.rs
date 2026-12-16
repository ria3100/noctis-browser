// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 新しいタブのページに並べるショートカット（スペースごと）。
//!
//! NSUserDefaults の `NewTabShortcuts.<スペースの ID>` に、題名・URL・アイコン（画像のデータ）の辞書の配列で保存する。
//! アイコンは追加・編集したときにサイトから取ってくる（Cookie を残さないセッションで）。
//! 一時プロファイルでは保存せず、起動している間だけ覚える。

use std::cell::RefCell;
use std::collections::HashMap;

use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSImage;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSError, NSOperationQueue, NSString, NSURL, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration, NSUserDefaults,
};

/// 並べられる数の上限（5 列 × 2 行）
pub(crate) const MAX_SHORTCUTS: usize = 10;

/// NSUserDefaults のキーの頭
const DEFAULTS_PREFIX: &str = "NewTabShortcuts.";

/// サイトのアイコンを探す場所（大きいものから）
const ICON_PATHS: [&str; 2] = ["/apple-touch-icon.png", "/favicon.ico"];

#[derive(Clone)]
pub(crate) struct Shortcut {
    pub(crate) title: String,
    pub(crate) url: String,
    /// サイトのアイコン（取れなければ None。そのときは頭文字を出す）
    pub(crate) icon: Option<Retained<NSData>>,
}

thread_local! {
    /// 読み込んだスペースのショートカット（メインスレッドだけで使う）
    static CACHE: RefCell<HashMap<String, Vec<Shortcut>>> = RefCell::new(HashMap::new());
    static SESSION: RefCell<Option<Retained<NSURLSession>>> = const { RefCell::new(None) };
}

fn defaults_key(space: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{DEFAULTS_PREFIX}{space}"))
}

/// スペースのショートカット
pub(crate) fn list(space: &str) -> Vec<Shortcut> {
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry(space.to_owned())
            .or_insert_with(|| read(space))
            .clone()
    })
}

fn read(space: &str) -> Vec<Shortcut> {
    if crate::profile::is_temporary() {
        return Vec::new();
    }
    let Some(array) = NSUserDefaults::standardUserDefaults().arrayForKey(&defaults_key(space))
    else {
        return Vec::new();
    };
    array
        .iter()
        .filter_map(|entry| {
            let entry = entry.downcast::<NSDictionary>().ok()?;
            let string = |key: &str| {
                entry
                    .objectForKey(&NSString::from_str(key))
                    .and_then(|v| v.downcast::<NSString>().ok())
                    .map(|v| v.to_string())
            };
            Some(Shortcut {
                title: string("title")?,
                url: string("url")?,
                icon: entry
                    .objectForKey(&NSString::from_str("icon"))
                    .and_then(|v| v.downcast::<NSData>().ok()),
            })
        })
        .take(MAX_SHORTCUTS)
        .collect()
}

/// スペースのショートカットを置き換えて保存し、新しいタブのページに反映する
pub(crate) fn replace(space: &str, shortcuts: Vec<Shortcut>) {
    let shortcuts: Vec<Shortcut> = shortcuts.into_iter().take(MAX_SHORTCUTS).collect();
    if !crate::profile::is_temporary() {
        let entries: Vec<Retained<NSDictionary<NSString, AnyObject>>> = shortcuts
            .iter()
            .map(|shortcut| {
                let mut keys = vec![NSString::from_str("title"), NSString::from_str("url")];
                let mut values: Vec<Retained<AnyObject>> = vec![
                    Retained::into_super(Retained::into_super(NSString::from_str(&shortcut.title))),
                    Retained::into_super(Retained::into_super(NSString::from_str(&shortcut.url))),
                ];
                if let Some(icon) = &shortcut.icon {
                    keys.push(NSString::from_str("icon"));
                    values.push(Retained::into_super(Retained::into_super(icon.clone())));
                }
                let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
                NSDictionary::from_retained_objects(&keys, &values)
            })
            .collect();
        let array = NSArray::from_retained_slice(&entries);
        // SAFETY: NSString・NSData の辞書の配列はプロパティリストとして保存できる値
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&array), &defaults_key(space));
        }
    }
    CACHE.with(|cache| {
        cache.borrow_mut().insert(space.to_owned(), shortcuts);
    });
    crate::window::shortcuts_changed();
}

/// ショートカットを足す（上限なら足さない）。アイコンはあとから取ってくる
pub(crate) fn add(space: &str, title: &str, url: &str) {
    let mut shortcuts = list(space);
    if shortcuts.len() >= MAX_SHORTCUTS {
        return;
    }
    shortcuts.push(Shortcut {
        title: title.to_owned(),
        url: url.to_owned(),
        icon: None,
    });
    replace(space, shortcuts);
    fetch_icon(space, url);
}

/// `index` のショートカットの題名と URL を変える（URL が変わったらアイコンを取り直す）
pub(crate) fn update(space: &str, index: usize, title: &str, url: &str) {
    let mut shortcuts = list(space);
    let Some(shortcut) = shortcuts.get_mut(index) else {
        return;
    };
    let url_changed = shortcut.url != url;
    title.clone_into(&mut shortcut.title);
    url.clone_into(&mut shortcut.url);
    if url_changed {
        shortcut.icon = None;
    }
    replace(space, shortcuts);
    if url_changed {
        fetch_icon(space, url);
    }
}

/// `index` のショートカットを消す
pub(crate) fn remove(space: &str, index: usize) {
    let mut shortcuts = list(space);
    if index < shortcuts.len() {
        shortcuts.remove(index);
        replace(space, shortcuts);
    }
}

/// スペースを消したとき、そのスペースのショートカットも消す
pub(crate) fn remove_space(space: &str) {
    CACHE.with(|cache| {
        cache.borrow_mut().remove(space);
    });
    NSUserDefaults::standardUserDefaults().removeObjectForKey(&defaults_key(space));
}

/// サイトのアイコンを取ってきて、同じ URL のショートカットに入れる
fn fetch_icon(space: &str, url: &str) {
    let Ok(parsed) = url::Url::parse(url) else {
        return;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return;
    }
    let candidates: Vec<String> = ICON_PATHS
        .iter()
        .filter_map(|path| parsed.join(path).ok().map(|u| u.to_string()))
        .collect();
    try_icon(space.to_owned(), url.to_owned(), candidates, 0);
}

fn try_icon(space: String, url: String, candidates: Vec<String>, index: usize) {
    let Some(candidate) = candidates.get(index).cloned() else {
        return;
    };
    let Some(request_url) = NSURL::URLWithString(&NSString::from_str(&candidate)) else {
        return;
    };
    let session = SESSION.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                // SAFETY: delegate なしの、Cookie などを残さないセッション。完了ハンドラはメインキューで呼ばれる
                unsafe {
                    NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                        &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
                        None,
                        Some(&NSOperationQueue::mainQueue()),
                    )
                }
            })
            .clone()
    });
    let handler = RcBlock::new(
        move |data: *mut NSData, _response: *mut NSURLResponse, _error: *mut NSError| {
            // SAFETY: NSURLSession がメインキューで、データ（または nil）を渡して呼ぶ
            let data = unsafe { data.as_ref() }.map(objc2::Message::retain);
            let image = data
                .as_ref()
                .and_then(|data| NSImage::initWithData(NSImage::alloc(), data));
            match (data, image) {
                (Some(data), Some(image)) if image.size().width > 0.0 => {
                    set_icon(&space, &url, &data);
                }
                _ => try_icon(space.clone(), url.clone(), candidates.clone(), index + 1),
            }
        },
    );
    // SAFETY: 有効な NSURL と、型の合った完了ハンドラを渡すだけ
    let task = unsafe { session.dataTaskWithURL_completionHandler(&request_url, &handler) };
    task.resume();
}

fn set_icon(space: &str, url: &str, icon: &NSData) {
    let mut shortcuts = list(space);
    let mut changed = false;
    for shortcut in shortcuts.iter_mut().filter(|s| s.url == url) {
        shortcut.icon = Some(objc2::Message::retain(icon));
        changed = true;
    }
    if changed {
        replace(space, shortcuts);
    }
}
