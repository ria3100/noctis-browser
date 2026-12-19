// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Downloads (WKDownload): destinations, the list kept across launches, and the actions behind the
//! downloads page and the toolbar button.
//!
//! Everything is saved to ~/Downloads, numbering duplicates as "name 2.ext". One app-wide
//! DownloadManager handles all downloads. Downloads from private windows are listed but not saved.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::time::{SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSImage, NSWorkspace};
use objc2_foundation::{
    NSArray, NSByteCountFormatter, NSByteCountFormatterCountStyle, NSData, NSDictionary,
    NSDistributedNotificationCenter, NSError, NSObject, NSObjectProtocol, NSProgress,
    NSPropertyListFormat, NSPropertyListSerialization, NSString, NSTimer, NSURL,
    NSURLQuarantinePropertiesKey, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate};
use serde::{Deserialize, Serialize};

/// Seconds between progress updates while downloads are running.
const REFRESH_INTERVAL: f64 = 0.5;

/// Seconds a finished download stays in the sidebar widget.
const RECENT_FINISHED_SECONDS: u64 = 300;

/// Seconds a finished download keeps the toolbar button shown.
const TOOLBAR_RECENT_SECONDS: u64 = 60 * 60;

/// Downloads listed in the toolbar button's panel.
const TOOLBAR_LIST_LIMIT: usize = 5;

/// Oldest records are dropped beyond this.
const MAX_RECORDS: usize = 1000;

/// File in the app's support folder holding the list.
const STORE_FILE: &str = "downloads.json";

/// Application name recorded in the quarantine attribute of downloaded files.
const QUARANTINE_AGENT: &str = "noctis";

/// LSQuarantineType value for files downloaded from the web.
const QUARANTINE_TYPE: &str = "LSQuarantineTypeWebDownload";

/// Extended attribute holding the "Where from" list.
const WHERE_FROMS_ATTRIBUTE: &str = "com.apple.metadata:kMDItemWhereFroms";

thread_local! {
    static MANAGER: OnceCell<Retained<DownloadManager>> = const { OnceCell::new() };
}

pub fn manager(mtm: MainThreadMarker) -> Retained<DownloadManager> {
    MANAGER.with(|cell| cell.get_or_init(|| DownloadManager::new(mtm)).clone())
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum State {
    /// Before the destination is decided.
    Starting,
    Running,
    Finished,
    Failed,
    Cancelled,
}

/// A download as saved to disk.
#[derive(Clone, Serialize, Deserialize)]
struct Record {
    id: u64,
    /// Suggested file name until the destination is decided, then the saved file's name.
    name: String,
    path: Option<PathBuf>,
    /// Where the file came from.
    url: String,
    /// Size once finished.
    bytes: i64,
    state: State,
    /// Unix seconds.
    started: u64,
    /// Unix seconds when it finished, failed or was stopped.
    ended: Option<u64>,
}

struct Item {
    record: Record,
    /// Set while running in this launch.
    download: Option<Retained<WKDownload>>,
    private: bool,
    /// Page the download started from.
    referrer: Option<String>,
}

/// What a listed download is doing, for the downloads page and the toolbar panel.
pub(crate) enum Status {
    /// `total` is 0 when the size is unknown.
    Running {
        completed: i64,
        total: i64,
    },
    Finished {
        bytes: i64,
        exists: bool,
    },
    Failed,
    Cancelled,
}

/// One listed download.
pub(crate) struct Entry {
    pub(crate) id: u64,
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) path: Option<PathBuf>,
    pub(crate) status: Status,
    /// Unix seconds.
    pub(crate) started: u64,
    /// Unix seconds when it finished, failed or was stopped.
    pub(crate) ended: Option<u64>,
}

impl Entry {
    /// Text such as "12 MB", "3 MB of 10 MB" or "Failed".
    pub(crate) fn status_text(&self) -> String {
        match self.status {
            Status::Running { completed, total } if total > 0 => tr!(
                "downloads-progress",
                completed = byte_count(completed),
                total = byte_count(total)
            ),
            Status::Running { completed, .. } => byte_count(completed),
            Status::Finished { exists: false, .. } => tr!("downloads-deleted"),
            Status::Finished { bytes, .. } => byte_count(bytes),
            Status::Failed => tr!("downloads-failed"),
            Status::Cancelled => tr!("downloads-cancelled"),
        }
    }

    /// 0–1 while running with a known size.
    pub(crate) fn fraction(&self) -> Option<f64> {
        match self.status {
            #[expect(clippy::cast_precision_loss, reason = "a progress ratio")]
            Status::Running { completed, total } if total > 0 => {
                Some((completed as f64 / total as f64).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }

    pub(crate) fn is_running(&self) -> bool {
        matches!(self.status, Status::Running { .. })
    }

    /// The saved file, if it is still there.
    pub(crate) fn existing_file(&self) -> Option<&Path> {
        match self.status {
            Status::Finished { exists: true, .. } => self.path.as_deref(),
            _ => None,
        }
    }

    /// The file's icon (or its type's icon while running or once gone).
    pub(crate) fn icon(&self) -> Retained<NSImage> {
        let workspace = NSWorkspace::sharedWorkspace();
        if let Some(path) = self.existing_file() {
            return workspace.iconForFile(&NSString::from_str(&path.to_string_lossy()));
        }
        let extension = Path::new(&self.name)
            .extension()
            .map_or_default(|e| e.to_string_lossy().into_owned());
        #[expect(
            deprecated,
            reason = "the replacement, iconForContentType, needs a UTType"
        )]
        workspace.iconForFileType(&NSString::from_str(&extension))
    }
}

/// One download as shown in the sidebar widget.
pub(crate) struct DownloadSummary {
    pub(crate) name: String,
    /// 0–1; `None` when the total size is unknown or the download has finished.
    pub(crate) fraction: Option<f64>,
    pub(crate) finished: Option<PathBuf>,
}

/// State of the toolbar button.
pub(crate) struct ToolbarState {
    /// Overall progress (0–1) while downloads with a known size are running.
    pub(crate) fraction: Option<f64>,
    pub(crate) running: bool,
}

#[derive(Default)]
pub struct Ivars {
    items: RefCell<Vec<Item>>,
    next_id: Cell<u64>,
    loaded: Cell<bool>,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDownloadManager"]
    #[ivars = Ivars]
    pub struct DownloadManager;

    unsafe impl NSObjectProtocol for DownloadManager {}

    unsafe impl WKDownloadDelegate for DownloadManager {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide_destination(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested_filename: &NSString,
            completion_handler: &block2::DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let destination = self.unique_destination(&suggested_filename.to_string());
            let url = NSURL::fileURLWithPath(&NSString::from_str(&destination.to_string_lossy()));
            self.item_mut(download, |item| {
                item.record.name = file_name(&destination);
                item.record.path = Some(destination.clone());
                item.record.state = State::Running;
            });
            self.changed(true);
            completion_handler.call((Retained::as_ptr(&url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn download_did_finish(&self, download: &WKDownload) {
            let (completed, total) = progress_of(download);
            let finished = self.item_mut(download, |item| {
                item.record.state = State::Finished;
                item.record.ended = Some(now());
                item.record.bytes = completed.max(total);
                item.download = None;
                (
                    item.record.path.clone(),
                    item.record.url.clone(),
                    item.referrer.clone(),
                    item.private,
                )
            });
            self.changed(true);
            let destination = finished.and_then(|(path, url, referrer, private)| {
                let path = path?;
                mark_downloaded(&path, &url, referrer.as_deref(), private);
                Some(path)
            });
            // Bounce the Dock's Downloads stack.
            if let Some(path) = destination {
                // SAFETY: The notification name, object (path string) and userInfo (nil) are all valid.
                unsafe {
                    NSDistributedNotificationCenter::defaultCenter()
                        .postNotificationName_object_userInfo_deliverImmediately(
                            &NSString::from_str("com.apple.DownloadFileFinished"),
                            Some(&NSString::from_str(&path.to_string_lossy())),
                            None,
                            true,
                        );
                }
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn download_did_fail(
            &self,
            download: &WKDownload,
            _error: &NSError,
            _resume_data: Option<&NSData>,
        ) {
            let partial = self
                .item_mut(download, |item| {
                    if item.record.state != State::Cancelled {
                        item.record.state = State::Failed;
                    }
                    item.record.ended.get_or_insert_with(now);
                    item.download = None;
                    item.record.path.clone()
                })
                .flatten();
            // Don't leave partially saved files behind.
            if let Some(path) = partial {
                let _ = std::fs::remove_file(path);
            }
            self.changed(true);
        }
    }
);

impl DownloadManager {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: Initializes a freshly allocated object with ivars set via NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    /// Reads the saved list on first use; downloads interrupted by quitting count as failed.
    fn ensure_loaded(&self) {
        if self.ivars().loaded.replace(true) {
            return;
        }
        let mut records = load_records();
        for record in &mut records {
            if matches!(record.state, State::Starting | State::Running) {
                record.state = State::Failed;
            }
        }
        let next = records.iter().map(|r| r.id).max().unwrap_or(0);
        self.ivars().next_id.set(next);
        *self.ivars().items.borrow_mut() = records
            .into_iter()
            .map(|record| Item {
                record,
                download: None,
                private: false,
                referrer: None,
            })
            .collect();
    }

    /// A page load turned into a download: decide the destination and list it.
    pub fn start(&self, download: &WKDownload, private: bool) {
        self.ensure_loaded();
        // SAFETY: `self` is the shared DownloadManager, never freed before exit, so the weak delegate reference never dangles.
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        // SAFETY: WKDownload's originalRequest is a getter without arguments.
        let url = unsafe { download.originalRequest() }.and_then(|r| r.URL());
        let name = url
            .as_ref()
            .and_then(|u| u.lastPathComponent())
            .map(|n| n.to_string())
            .filter(|n| !n.is_empty() && n != "/")
            .unwrap_or_else(|| tr!("downloads-default-name"));
        let source = url
            .and_then(|u| u.absoluteString())
            .map_or_default(|u| u.to_string());
        // SAFETY: WKDownload's webView and WKWebView's URL are getters without arguments.
        let referrer = unsafe { download.webView().and_then(|w| w.URL()) }
            .and_then(|u| u.absoluteString())
            .map(|u| u.to_string());
        let id = self.ivars().next_id.get() + 1;
        self.ivars().next_id.set(id);
        self.ivars().items.borrow_mut().push(Item {
            record: Record {
                id,
                name,
                path: None,
                url: source,
                bytes: 0,
                state: State::Starting,
                started: now(),
                ended: None,
            },
            download: Some(download.retain()),
            private,
            referrer,
        });
        self.ensure_timer();
        self.changed(!private);
    }

    /// Every listed download, newest first.
    pub(crate) fn entries(&self) -> Vec<Entry> {
        self.ensure_loaded();
        self.ivars()
            .items
            .borrow()
            .iter()
            .rev()
            .map(entry_of)
            .collect()
    }

    /// Downloads for the toolbar panel: running ones and those that ended within the last hour.
    pub(crate) fn recent_entries(&self) -> Vec<Entry> {
        let since = now().saturating_sub(TOOLBAR_RECENT_SECONDS);
        self.entries()
            .into_iter()
            .filter(|e| e.is_running() || e.ended.is_some_and(|ended| ended >= since))
            .take(TOOLBAR_LIST_LIMIT)
            .collect()
    }

    /// `None` hides the toolbar button: nothing is running and nothing ended within the last hour.
    pub(crate) fn toolbar_state(&self) -> Option<ToolbarState> {
        self.ensure_loaded();
        let since = now().saturating_sub(TOOLBAR_RECENT_SECONDS);
        let items = self.ivars().items.borrow();
        let running: Vec<(i64, i64)> = items
            .iter()
            .filter_map(|item| item.download.as_deref())
            .map(progress_of)
            .collect();
        let recent = items
            .iter()
            .any(|item| item.record.ended.is_some_and(|ended| ended >= since));
        if running.is_empty() && !recent {
            return None;
        }
        let (completed, total) = running.iter().fold((0, 0), |(c, t), (completed, total)| {
            (c + completed, t + total)
        });
        let known = running.iter().all(|(_, total)| *total > 0);
        #[expect(clippy::cast_precision_loss, reason = "a progress ratio")]
        let fraction =
            (known && total > 0).then(|| (completed as f64 / total as f64).clamp(0.0, 1.0));
        Some(ToolbarState {
            fraction,
            running: !running.is_empty(),
        })
    }

    /// Running downloads plus recently finished ones, newest first.
    pub(crate) fn summaries(&self) -> Vec<DownloadSummary> {
        let since = now().saturating_sub(RECENT_FINISHED_SECONDS);
        self.entries()
            .into_iter()
            .filter_map(|entry| {
                let fraction = entry.fraction();
                match entry.status {
                    Status::Running { .. } => Some(DownloadSummary {
                        name: entry.name,
                        fraction,
                        finished: None,
                    }),
                    Status::Finished { exists: true, .. } => {
                        (entry.ended? >= since).then_some(DownloadSummary {
                            name: entry.name,
                            fraction: None,
                            finished: entry.path,
                        })
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// Stops a running download and deletes the partial file once stopped.
    pub(crate) fn cancel(&self, id: u64) {
        let Some((download, partial)) = self
            .with_item(id, |item| {
                // WebKit doesn't report a failure for downloads cancelled here.
                let download = item.download.take()?;
                item.record.state = State::Cancelled;
                item.record.ended = Some(now());
                Some((download, item.record.path.clone()))
            })
            .flatten()
        else {
            return;
        };
        let done = RcBlock::new(move |_resume_data: *mut NSData| {
            if let Some(path) = &partial {
                let _ = std::fs::remove_file(path);
            }
        });
        // SAFETY: `download` is a valid WKDownload from WebKit; the completion handler runs on the main thread.
        unsafe { download.cancel(Some(&done)) };
        self.changed(true);
    }

    /// Opens the finished file with its default app.
    pub(crate) fn open(&self, id: u64) {
        if let Some(path) = self.existing_file(id) {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            NSWorkspace::sharedWorkspace().openURL(&url);
        }
    }

    pub(crate) fn reveal(&self, id: u64) {
        if let Some(path) = self.existing_file(id) {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            NSWorkspace::sharedWorkspace()
                .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
        }
    }

    /// Removes a download that is not running from the list; the file stays.
    pub(crate) fn remove(&self, id: u64) {
        self.ivars()
            .items
            .borrow_mut()
            .retain(|item| item.record.id != id || item.download.is_some());
        self.changed(true);
    }

    /// Removes every download that is not running from the list; the files stay.
    pub(crate) fn clear(&self) {
        self.ensure_loaded();
        self.ivars()
            .items
            .borrow_mut()
            .retain(|item| item.download.is_some());
        self.changed(true);
    }

    pub(crate) fn source_url(&self, id: u64) -> Option<String> {
        self.with_item(id, |item| item.record.url.clone())
            .filter(|url| !url.is_empty())
    }

    fn existing_file(&self, id: u64) -> Option<PathBuf> {
        let items = self.ivars().items.borrow();
        let item = items.iter().find(|i| i.record.id == id)?;
        entry_of(item).existing_file().map(Path::to_path_buf)
    }

    fn with_item<R>(&self, id: u64, f: impl FnOnce(&mut Item) -> R) -> Option<R> {
        let mut items = self.ivars().items.borrow_mut();
        items.iter_mut().find(|i| i.record.id == id).map(f)
    }

    fn item_mut<R>(&self, download: &WKDownload, f: impl FnOnce(&mut Item) -> R) -> Option<R> {
        let mut items = self.ivars().items.borrow_mut();
        let item = items.iter_mut().find(|i| {
            i.download
                .as_deref()
                .is_some_and(|d| std::ptr::eq(d, download))
        })?;
        Some(f(item))
    }

    /// Saves the list if asked, then updates the downloads pages, toolbar buttons and widgets.
    fn changed(&self, save: bool) {
        if save {
            self.save();
        }
        crate::window::downloads_changed();
    }

    fn save(&self) {
        let Some(path) = store_path() else {
            return;
        };
        let records: Vec<Record> = {
            let items = self.ivars().items.borrow();
            let kept: Vec<&Record> = items
                .iter()
                .filter(|i| !i.private)
                .map(|i| &i.record)
                .collect();
            let skip = kept.len().saturating_sub(MAX_RECORDS);
            kept.into_iter().skip(skip).cloned().collect()
        };
        let Ok(json) = serde_json::to_vec(&records) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(error) = std::fs::write(&path, json) {
            eprintln!("noctis: could not save downloads: {error}");
        }
    }

    fn unique_destination(&self, suggested: &str) -> PathBuf {
        let dir = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned()))
            .join("Downloads");
        // Replace path separators and other characters that can't appear in a file name.
        let name: String = suggested
            .chars()
            .map(|c| {
                if c == '/' || c == ':' || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let name = name.trim().trim_start_matches('.').to_owned();
        let name = if name.is_empty() {
            tr!("downloads-default-name")
        } else {
            name
        };
        let (stem, extension) = match name.rfind('.') {
            Some(dot) if dot > 0 => (name[..dot].to_owned(), name[dot..].to_owned()),
            _ => (name.clone(), String::new()),
        };
        let reserved: Vec<PathBuf> = self
            .ivars()
            .items
            .borrow()
            .iter()
            .filter(|i| i.download.is_some())
            .filter_map(|i| i.record.path.clone())
            .collect();
        // First the original name, then "name 2.ext" and so on.
        for n in 1.. {
            let path = if n == 1 {
                dir.join(&name)
            } else {
                dir.join(format!("{stem} {n}{extension}"))
            };
            if !path.exists() && !reserved.contains(&path) {
                return path;
            }
        }
        unreachable!("an unused name is always found eventually")
    }

    /// Refreshes progress periodically, only while downloads are running.
    fn ensure_timer(&self) {
        if self.ivars().timer.borrow().is_some() {
            return;
        }
        let block = RcBlock::new(|_timer: NonNull<NSTimer>| {
            let manager = manager(MainThreadMarker::new().expect("timer runs on the main thread"));
            manager.tick();
        });
        // SAFETY: The block only touches main-thread state; the timer runs on the main run loop.
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(REFRESH_INTERVAL, true, &block)
        };
        *self.ivars().timer.borrow_mut() = Some(timer);
    }

    fn tick(&self) {
        let running = self
            .ivars()
            .items
            .borrow()
            .iter()
            .any(|i| i.download.is_some());
        if !running && let Some(timer) = self.ivars().timer.borrow_mut().take() {
            timer.invalidate();
        }
        self.changed(false);
    }
}

/// Marks a finished download as coming from the web, so Gatekeeper checks it when it is first opened,
/// and records where it came from. Downloads from private windows keep no URLs.
fn mark_downloaded(path: &Path, url: &str, referrer: Option<&str>, private: bool) {
    let file = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut keys = vec![
        NSString::from_str("LSQuarantineAgentName"),
        NSString::from_str("LSQuarantineType"),
    ];
    let mut values: Vec<Retained<AnyObject>> = vec![
        NSString::from_str(QUARANTINE_AGENT).into(),
        NSString::from_str(QUARANTINE_TYPE).into(),
    ];
    let urls: Vec<&str> = if private {
        Vec::new()
    } else {
        std::iter::once(url).chain(referrer).collect()
    };
    for (key, value) in ["LSQuarantineDataURL", "LSQuarantineOriginURL"]
        .into_iter()
        .zip(&urls)
    {
        if let Some(value) = NSURL::URLWithString(&NSString::from_str(value)) {
            keys.push(NSString::from_str(key));
            values.push(value.into());
        }
    }
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let properties = NSDictionary::<NSString, AnyObject>::from_retained_objects(&key_refs, &values);
    // SAFETY: The quarantine properties key takes a dictionary of the LSQuarantine keys above.
    if let Err(error) = unsafe {
        file.setResourceValue_forKey_error(Some(&properties), NSURLQuarantinePropertiesKey)
    } {
        eprintln!("noctis: could not mark a download as quarantined: {error:?}");
    }
    if !urls.is_empty() {
        set_where_froms(path, &urls);
    }
}

/// Writes the "Where from" list Finder and Spotlight show.
fn set_where_froms(path: &Path, urls: &[&str]) {
    let list: Vec<Retained<NSString>> = urls.iter().map(|u| NSString::from_str(u)).collect();
    let list = NSArray::from_retained_slice(&list);
    // SAFETY: `list` is a property list made only of NSString.
    let Ok(data) = (unsafe {
        NSPropertyListSerialization::dataWithPropertyList_format_options_error(
            &list,
            NSPropertyListFormat::BinaryFormat_v1_0,
            0,
        )
    }) else {
        return;
    };
    let (Ok(file), Ok(name)) = (
        CString::new(path.as_os_str().as_bytes()),
        CString::new(WHERE_FROMS_ATTRIBUTE),
    ) else {
        return;
    };
    let bytes = data.to_vec();
    // SAFETY: Both strings are NUL-terminated and `bytes` is valid for its length.
    let result = unsafe {
        setxattr(
            file.as_ptr(),
            name.as_ptr(),
            bytes.as_ptr().cast(),
            bytes.len(),
            0,
            0,
        )
    };
    if result != 0 {
        eprintln!(
            "noctis: could not record where a download came from: {}",
            std::io::Error::last_os_error()
        );
    }
}

unsafe extern "C" {
    fn setxattr(
        path: *const c_char,
        name: *const c_char,
        value: *const c_void,
        size: usize,
        position: u32,
        options: i32,
    ) -> i32;
}

fn entry_of(item: &Item) -> Entry {
    let record = &item.record;
    let status = match (record.state, item.download.as_deref()) {
        (State::Starting | State::Running, Some(download)) => {
            let (completed, total) = progress_of(download);
            Status::Running { completed, total }
        }
        (State::Finished, _) => Status::Finished {
            bytes: record.bytes,
            exists: record.path.as_deref().is_some_and(Path::exists),
        },
        (State::Cancelled, _) => Status::Cancelled,
        _ => Status::Failed,
    };
    Entry {
        id: record.id,
        name: record.name.clone(),
        url: record.url.clone(),
        path: record.path.clone(),
        status,
        started: record.started,
        ended: record.ended,
    }
}

/// (completed, total) bytes; total is 0 when unknown.
fn progress_of(download: &WKDownload) -> (i64, i64) {
    // SAFETY: WKDownload conforms to NSProgressReporting; `progress` returns an NSProgress.
    let progress: Retained<NSProgress> = unsafe { msg_send![download, progress] };
    (
        progress.completedUnitCount().max(0),
        progress.totalUnitCount().max(0),
    )
}

fn store_path() -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join("Library/Application Support/noctis")
            .join(STORE_FILE),
    )
}

fn load_records() -> Vec<Record> {
    store_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

pub(crate) fn byte_count(bytes: i64) -> String {
    NSByteCountFormatter::stringFromByteCount_countStyle(
        bytes.max(0),
        NSByteCountFormatterCountStyle::File,
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::{Record, State};

    #[test]
    fn records_round_trip_through_json() {
        let record = Record {
            id: 7,
            name: "report.pdf".to_owned(),
            path: Some("/Users/me/Downloads/report.pdf".into()),
            url: "https://example.com/report.pdf".to_owned(),
            bytes: 1234,
            state: State::Finished,
            started: 1_800_000_000,
            ended: Some(1_800_000_010),
        };
        let json = serde_json::to_string(&[record]).unwrap();
        assert!(json.contains(r#""state":"finished""#));
        let back: Vec<Record> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, 7);
        assert_eq!(back[0].ended, Some(1_800_000_010));
        assert!(back[0].state == State::Finished);
    }
}
