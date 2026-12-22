// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Per-space shortcuts on the new tab page.
//!
//! Stored in NSUserDefaults under `NewTabShortcuts.<space id>` as an array of dictionaries
//! (title, URL, icon data). Icons are fetched from the site with an ephemeral session.
//! The temporary profile keeps them in memory only.

use crate::space::SpaceId;
use std::cell::RefCell;
use std::collections::HashMap;

use block2::RcBlock;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSImage;
use objc2_foundation::{
    NSData, NSDataBase64DecodingOptions, NSDataBase64EncodingOptions, NSError, NSOperationQueue,
    NSString, NSURL, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};
use serde_json::{Value, json};

/// 5 columns × 2 rows.
pub(crate) const MAX_SHORTCUTS: usize = 10;

/// In the space's folder.
const FILE: &str = "shortcuts.json";
const FORMAT_VERSION: u32 = 1;

/// Tried in order, largest first.
const ICON_PATHS: [&str; 2] = ["/apple-touch-icon.png", "/favicon.ico"];

#[derive(Clone)]
pub(crate) struct Shortcut {
    pub(crate) title: String,
    pub(crate) url: String,
    /// `None` shows the title's initial instead.
    pub(crate) icon: Option<Retained<NSData>>,
}

thread_local! {
    /// Main thread only.
    static CACHE: RefCell<HashMap<SpaceId, Vec<Shortcut>>> = RefCell::new(HashMap::new());
    static SESSION: RefCell<Option<Retained<NSURLSession>>> = const { RefCell::new(None) };
}

pub(crate) fn list(space: &SpaceId) -> Vec<Shortcut> {
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry(space.clone())
            .or_insert_with(|| read(space))
            .clone()
    })
}

fn read(space: &SpaceId) -> Vec<Shortcut> {
    let Some(data) = crate::profile::space_file(space, FILE)
        .and_then(|path| crate::profile::read_json(&path, FORMAT_VERSION))
    else {
        return Vec::new();
    };
    data.as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some(Shortcut {
                title: entry["title"].as_str()?.to_owned(),
                url: entry["url"].as_str()?.to_owned(),
                icon: entry["icon"].as_str().and_then(|icon| {
                    NSData::initWithBase64EncodedString_options(
                        NSData::alloc(),
                        &NSString::from_str(icon),
                        NSDataBase64DecodingOptions::empty(),
                    )
                }),
            })
        })
        .take(MAX_SHORTCUTS)
        .collect()
}

/// Saves and refreshes the new tab page.
pub(crate) fn replace(space: &SpaceId, shortcuts: Vec<Shortcut>) {
    let shortcuts: Vec<Shortcut> = shortcuts.into_iter().take(MAX_SHORTCUTS).collect();
    if let Some(path) = crate::profile::space_file(space, FILE) {
        let entries: Vec<Value> = shortcuts
            .iter()
            .map(|shortcut| {
                let mut entry = json!({ "title": shortcut.title, "url": shortcut.url });
                if let Some(icon) = &shortcut.icon {
                    entry["icon"] = json!(
                        icon.base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty())
                            .to_string()
                    );
                }
                entry
            })
            .collect();
        crate::profile::write_json(&path, FORMAT_VERSION, &Value::Array(entries));
    }
    CACHE.with(|cache| {
        cache.borrow_mut().insert(space.clone(), shortcuts);
    });
    crate::window::shortcuts_changed();
}

/// Does nothing at the limit. The icon is fetched afterwards.
pub(crate) fn add(space: &SpaceId, title: &str, url: &str) {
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

/// Refetches the icon if the URL changed.
pub(crate) fn update(space: &SpaceId, index: usize, title: &str, url: &str) {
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

pub(crate) fn remove(space: &SpaceId, index: usize) {
    let mut shortcuts = list(space);
    if index < shortcuts.len() {
        shortcuts.remove(index);
        replace(space, shortcuts);
    }
}

pub(crate) fn forget_space(space: &SpaceId) {
    CACHE.with(|cache| {
        cache.borrow_mut().remove(space);
    });
}

/// Fetches the site icon and stores it in every shortcut with the same URL.
fn fetch_icon(space: &SpaceId, url: &str) {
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
    try_icon(space.clone(), url.to_owned(), candidates, 0);
}

fn try_icon(space: SpaceId, url: String, candidates: Vec<String>, index: usize) {
    let Some(candidate) = candidates.get(index).cloned() else {
        return;
    };
    let Some(request_url) = NSURL::URLWithString(&NSString::from_str(&candidate)) else {
        return;
    };
    let session = SESSION.with(|cell| {
        cell.borrow_mut()
            .get_or_insert_with(|| {
                // SAFETY: An ephemeral session without a delegate; completion handlers run on the main queue.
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
            // SAFETY: NSURLSession calls this on the main queue with data or nil.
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
    // SAFETY: Passes a valid NSURL and a completion handler of the correct type.
    let task = unsafe { session.dataTaskWithURL_completionHandler(&request_url, &handler) };
    task.resume();
}

fn set_icon(space: &SpaceId, url: &str, icon: &NSData) {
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
