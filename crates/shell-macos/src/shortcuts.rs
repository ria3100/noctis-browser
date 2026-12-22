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
use objc2::runtime::AnyObject;
use objc2_app_kit::NSImage;
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSError, NSOperationQueue, NSString, NSURL, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration, NSUserDefaults,
};

/// 5 columns × 2 rows.
pub(crate) const MAX_SHORTCUTS: usize = 10;

const DEFAULTS_PREFIX: &str = "NewTabShortcuts.";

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

fn defaults_key(space: &SpaceId) -> Retained<NSString> {
    NSString::from_str(&format!("{DEFAULTS_PREFIX}{space}"))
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

/// Saves and refreshes the new tab page.
pub(crate) fn replace(space: &SpaceId, shortcuts: Vec<Shortcut>) {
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
        // SAFETY: An array of NSString/NSData dictionaries is a valid property list.
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&array), &defaults_key(space));
        }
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

pub(crate) fn remove_space(space: &SpaceId) {
    CACHE.with(|cache| {
        cache.borrow_mut().remove(space);
    });
    NSUserDefaults::standardUserDefaults().removeObjectForKey(&defaults_key(space));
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
