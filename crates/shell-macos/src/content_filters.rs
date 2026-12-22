// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ad and tracker blocking from filter lists (EasyList etc.), plus hiding cookie consent banners.
//!
//! Lists are downloaded at launch when older than `UPDATE_INTERVAL`, then checked hourly (not
//! bundled), and settings can update them at once. They are saved, converted by
//! `noctis_core::filter_list`, and compiled into one WKContentRuleList per list; WebKit caches the
//! compiled lists across launches. Rules are shared by all profiles. Sites allowed via the address bar
//! shield (in every profile) are appended to each list as exceptions, because WebKit exceptions only
//! apply within the same list.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, Message};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSOperationQueue, NSString, NSTimer, NSURL, NSURLResponse,
    NSURLSession, NSUserDefaults,
};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};

/// (storage name, source URL)
const LISTS: [(&str, &str); 4] = [
    ("easylist", "https://easylist.to/easylist/easylist.txt"),
    (
        "easyprivacy",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
    (
        "cookie",
        "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
    ),
    (
        "japanese",
        "https://filters.adtidy.org/extension/ublock/filters/7.txt",
    ),
];

/// Names shown in settings (the lists' own names), by storage name.
const LIST_NAMES: [(&str, &str); 4] = [
    ("easylist", "EasyList"),
    ("easyprivacy", "EasyPrivacy"),
    ("cookie", "EasyList Cookie"),
    ("japanese", "AdGuard Japanese"),
];

/// Seconds (1 day).
const UPDATE_INTERVAL: i64 = 24 * 3600;

/// Seconds (1 hour).
const CHECK_SECONDS: f64 = 3600.0;

/// Bump to recompile from the saved lists.
const CONVERTER_VERSION: u32 = 3;

const IDENTIFIER_PREFIX: &str = "noctis-filter.";

/// NSUserDefaults key prefix; value is the download time in UNIX seconds.
const DEFAULTS_UPDATED: &str = "ContentFilterUpdated.";

/// NSUserDefaults key prefix; the rule version and exceptions at compile time, to skip unchanged rebuilds.
const DEFAULTS_STATE: &str = "ContentFilterState.";

thread_local! {
    static LOADED: RefCell<Vec<(&'static str, Retained<WKContentRuleList>)>> =
        const { RefCell::new(Vec::new()) };
    static PENDING: Cell<usize> = const { Cell::new(0) };
    /// Run once all lists are compiled (e.g. reload tabs of a site whose exception changed).
    static AFTER_BUILD: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
    /// Lists being downloaded, and those whose last download failed.
    static DOWNLOADING: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    static FAILED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    /// Download times in this launch (also kept when the profile saves nothing).
    static DOWNLOADED: RefCell<Vec<(&'static str, i64)>> = const { RefCell::new(Vec::new()) };
}

/// What settings show about one list.
pub(crate) struct ListStatus {
    pub(crate) name: &'static str,
    /// UNIX seconds of the last successful download.
    pub(crate) updated: Option<i64>,
    pub(crate) downloading: bool,
    pub(crate) failed: bool,
}

pub(crate) fn statuses() -> Vec<ListStatus> {
    LIST_NAMES
        .iter()
        .map(|&(key, name)| {
            let saved = NSUserDefaults::standardUserDefaults()
                .integerForKey(&NSString::from_str(&format!("{DEFAULTS_UPDATED}{key}")));
            let saved = i64::try_from(saved)
                .ok()
                .filter(|&t| t > 0 && read_saved(key).is_some());
            let recent =
                DOWNLOADED.with(|d| d.borrow().iter().find(|(n, _)| *n == key).map(|&(_, t)| t));
            ListStatus {
                name,
                updated: recent.or(saved),
                downloading: DOWNLOADING.with(|d| d.borrow().contains(&key)),
                failed: FAILED.with(|f| f.borrow().contains(&key)),
            }
        })
        .collect()
}

pub(crate) fn is_downloading() -> bool {
    DOWNLOADING.with(|d| !d.borrow().is_empty())
}

/// Downloads every list now, whatever its age.
pub(crate) fn update_now() {
    if !STARTED.with(Cell::get) {
        start();
    }
    for (name, url) in LISTS {
        download(name, url);
    }
}

pub(crate) fn rule_lists() -> Vec<Retained<WKContentRuleList>> {
    LOADED.with(|l| l.borrow().iter().map(|(_, list)| list.clone()).collect())
}

/// Called at launch and when blocking is enabled; later calls do nothing.
pub(crate) fn start() {
    if !crate::content_blocker::enabled() || STARTED.with(|s| s.replace(true)) {
        return;
    }
    for (name, url) in LISTS {
        load(name, url);
    }
    let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
        if !crate::content_blocker::enabled() {
            return;
        }
        for (name, url) in LISTS {
            if is_stale(name) {
                download(name, url);
            }
        }
    });
    // SAFETY: Adds a timer to the main run loop; the block captures only 'static values.
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CHECK_SECONDS, true, &block)
    };
    // Runs until the app exits.
    std::mem::forget(timer);
}

/// The allowed sites changed: rebuilds from the saved lists, then runs `then`.
pub(crate) fn exceptions_changed(then: impl FnOnce() + 'static) {
    if !STARTED.with(Cell::get) {
        then();
        return;
    }
    AFTER_BUILD.with(|a| a.borrow_mut().push(Box::new(then)));
    for (name, url) in LISTS {
        match read_saved(name) {
            Some(text) => build(name, text),
            None => download(name, url),
        }
    }
}

/// Looks up the cached compiled list if fresh and built under the same conditions; otherwise
/// compiles, or downloads when stale or missing.
fn load(name: &'static str, url: &'static str) {
    if is_stale(name) {
        download(name, url);
        return;
    }
    let Some(text) = read_saved(name) else {
        download(name, url);
        return;
    };
    if saved_state(name).as_deref() != Some(state(&exceptions()).as_str()) {
        build(name, text);
        return;
    }
    let Some(store) = store() else {
        return;
    };
    begin();
    let done = RcBlock::new(move |list: *mut WKContentRuleList, _error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with the cached list or nil.
        match unsafe { list.as_ref() } {
            Some(list) => loaded(name, list.retain()),
            None => build(name, text.clone()),
        }
        end();
    });
    // SAFETY: Passes a name and a completion handler of the correct type.
    unsafe {
        store.lookUpContentRuleListForIdentifier_completionHandler(
            Some(&identifier(name)),
            Some(&done),
        );
    }
}

/// Downloads, saves and compiles; on failure, falls back to the saved text.
fn download(name: &'static str, url: &'static str) {
    let Some(address) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return;
    };
    if DOWNLOADING.with(|d| d.borrow().contains(&name)) {
        return;
    }
    DOWNLOADING.with(|d| d.borrow_mut().push(name));
    crate::window::filter_lists_changed();
    begin();
    let handler = RcBlock::new(
        move |data: *mut NSData, response: *mut NSURLResponse, _error: *mut NSError| {
            // SAFETY: NSURLSession passes data and response (or nil), valid for the duration of the block.
            let (data, response) = unsafe { (data.as_ref(), response.as_ref()) };
            let ok = response
                .and_then(|r| r.downcast_ref::<NSHTTPURLResponse>())
                .is_some_and(|r| r.statusCode() == 200);
            let text = data
                .filter(|_| ok)
                .map(|d| String::from_utf8_lossy(&d.to_vec()).into_owned())
                // Must look like a filter list, so error pages aren't saved.
                .filter(|t| t.contains("[Adblock") || t.starts_with('!'));
            // Called on an NSURLSession thread; continue on the main thread.
            on_main(move || {
                DOWNLOADING.with(|d| d.borrow_mut().retain(|n| *n != name));
                FAILED.with(|f| {
                    let mut failed = f.borrow_mut();
                    failed.retain(|n| *n != name);
                    if text.is_none() {
                        failed.push(name);
                    }
                });
                crate::window::filter_lists_changed();
                if let Some(text) = text.clone() {
                    DOWNLOADED.with(|d| {
                        let mut downloaded = d.borrow_mut();
                        downloaded.retain(|(n, _)| *n != name);
                        downloaded.push((name, crate::library::now()));
                    });
                    save_text(name, &text);
                    build(name, text);
                } else {
                    eprintln!("noctis: filter list {name}: download failed");
                    if !LOADED.with(|l| l.borrow().iter().any(|(n, _)| *n == name))
                        && let Some(text) = read_saved(name)
                    {
                        build(name, text);
                    }
                }
                end();
            });
        },
    );
    // SAFETY: The handler captures only String (Send) and 'static values, so any thread may call it.
    let task = unsafe {
        NSURLSession::sharedSession().dataTaskWithURL_completionHandler(&address, &handler)
    };
    task.resume();
}

/// Conversion runs on a background thread; WebKit compiles in the background.
fn build(name: &'static str, text: String) {
    let exceptions = exceptions();
    let current = state(&exceptions);
    begin();
    std::thread::spawn(move || {
        let mut rules = noctis_core::filter_list::convert(&text).into_rules();
        for domain in &exceptions {
            rules.push(serde_json::json!({
                "trigger": { "url-filter": ".*", "if-domain": [format!("*{domain}")] },
                "action": { "type": "ignore-previous-rules" },
            }));
        }
        let json = serde_json::Value::Array(rules).to_string();
        on_main(move || {
            compile(name, &json, &current);
            end();
        });
    });
}

fn compile(name: &'static str, json: &str, current: &str) {
    let Some(store) = store() else {
        return;
    };
    begin();
    let current = current.to_owned();
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with the compiled list or nil.
        if let Some(list) = unsafe { list.as_ref() } {
            set_saved_state(name, &current);
            loaded(name, list.retain());
        }
        // SAFETY: Likewise, the error or nil.
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!(
                "noctis: filter list {name}: {}",
                error.localizedDescription()
            );
        }
        end();
    });
    // SAFETY: Passes a name, a JSON string and a completion handler of the correct type.
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&identifier(name)),
            Some(&NSString::from_str(json)),
            Some(&done),
        );
    }
}

fn loaded(name: &'static str, list: Retained<WKContentRuleList>) {
    LOADED.with(|l| {
        let mut lists = l.borrow_mut();
        lists.retain(|(n, _)| *n != name);
        lists.push((name, list));
    });
    crate::window::refresh_content_blocking();
}

fn begin() {
    PENDING.with(|p| p.set(p.get() + 1));
}

/// Runs the waiting callbacks once all pending work is done.
fn end() {
    let left = PENDING.with(|p| {
        p.set(p.get().saturating_sub(1));
        p.get()
    });
    if left == 0 {
        for then in AFTER_BUILD.with(|a| std::mem::take(&mut *a.borrow_mut())) {
            then();
        }
    }
}

/// Callable from any thread; runs `work` later on the main thread.
fn on_main(work: impl Fn() + Send + 'static) {
    let block = RcBlock::new(work);
    // SAFETY: The main queue runs the block on the main thread; it captures only Send values.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// Allowed sites from every profile (excluding private windows).
fn exceptions() -> Vec<String> {
    let mut domains: Vec<String> = crate::space::profiles()
        .iter()
        .flat_map(crate::content_blocker::exceptions_of)
        .collect();
    domains.sort();
    domains.dedup();
    domains
}

fn state(exceptions: &[String]) -> String {
    format!("{CONVERTER_VERSION}:{}", exceptions.join(","))
}

fn identifier(name: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{IDENTIFIER_PREFIX}{name}"))
}

/// Where list text and compiled rules are stored; a temp folder for the temporary profile.
fn directory() -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        return Some(std::env::temp_dir().join("noctis-filters"));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/filters"))
}

/// Where rule lists are compiled: a temp folder for the temporary profile, WebKit's default store
/// otherwise.
pub(crate) fn store() -> Option<Retained<WKContentRuleListStore>> {
    let mtm = MainThreadMarker::new()?;
    if crate::profile::is_temporary() {
        let dir = directory()?.join("compiled");
        let _ = std::fs::create_dir_all(&dir);
        let url = NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()));
        // SAFETY: On the main thread, creates a store at a writable folder URL.
        return unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) };
    }
    // SAFETY: Fetches the default store on the main thread.
    unsafe { WKContentRuleListStore::defaultStore(mtm) }
}

fn read_saved(name: &str) -> Option<String> {
    std::fs::read_to_string(directory()?.join(format!("{name}.txt"))).ok()
}

fn save_text(name: &str, text: &str) {
    let Some(dir) = directory() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::write(dir.join(format!("{name}.txt")), text).is_ok() {
        set_integer(&format!("{DEFAULTS_UPDATED}{name}"), crate::library::now());
    }
}

fn is_stale(name: &str) -> bool {
    let updated = NSUserDefaults::standardUserDefaults()
        .integerForKey(&NSString::from_str(&format!("{DEFAULTS_UPDATED}{name}")));
    let updated = i64::try_from(updated).unwrap_or(0);
    crate::library::now() - updated >= UPDATE_INTERVAL || read_saved(name).is_none()
}

fn saved_state(name: &str) -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(&format!("{DEFAULTS_STATE}{name}")))
        .map(|s| s.to_string())
}

fn set_saved_state(name: &str, state: &str) {
    if crate::profile::is_temporary() {
        return;
    }
    // SAFETY: NSString is a property list type that NSUserDefaults can store.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(state)),
            &NSString::from_str(&format!("{DEFAULTS_STATE}{name}")),
        );
    }
}

fn set_integer(key: &str, value: i64) {
    if crate::profile::is_temporary() {
        return;
    }
    NSUserDefaults::standardUserDefaults().setInteger_forKey(
        isize::try_from(value).unwrap_or(0),
        &NSString::from_str(key),
    );
}
