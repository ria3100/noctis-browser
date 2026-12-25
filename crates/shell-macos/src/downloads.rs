// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Downloads (WKDownload): destinations, the list kept across launches, and the actions behind the
//! downloads page and the toolbar button.
//!
//! Files are saved to the download folder from settings (numbering duplicates as "name 2.ext"),
//! or wherever the user picks when settings ask each time. One app-wide DownloadManager handles
//! all downloads. Downloads from private windows are listed but not saved.
//!
//! Pausing cancels a download and keeps WebKit's resume data (and the partial file) so it can go
//! on later, also after quitting. Downloads cut off by a network error resume on their own a few
//! times.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{NSImage, NSModalResponse, NSModalResponseOK, NSSavePanel, NSWorkspace};
use objc2_foundation::{
    NSArray, NSByteCountFormatter, NSByteCountFormatterCountStyle, NSData, NSDictionary,
    NSDistributedNotificationCenter, NSError, NSObject, NSObjectProtocol, NSProgress,
    NSPropertyListFormat, NSPropertyListSerialization, NSRunLoop, NSRunLoopCommonModes, NSString,
    NSTimer, NSURL, NSURLQuarantinePropertiesKey, NSURLRequest, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate, WKWebView, WKWebsiteDataStore};

use crate::space::ProfileId;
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
const QUARANTINE_AGENT: &str = "Noctis";

/// LSQuarantineType value for files downloaded from the web.
const QUARANTINE_TYPE: &str = "LSQuarantineTypeWebDownload";

/// Network failures resumed automatically before a download counts as failed.
const MAX_AUTO_RETRIES: u8 = 3;

/// Seconds before an automatic retry, multiplied by the attempt number.
const AUTO_RETRY_DELAY: f64 = 5.0;

/// Seconds quitting waits for running downloads to hand over their resume data.
const QUIT_PAUSE_TIMEOUT: f64 = 3.0;

/// Folder in the app's support folder holding resume data, one `<id>.data` file per download.
const RESUME_DIR: &str = "download-resume";

/// Extension of the temporary file a download writes before replacing an existing one.
const REPLACEMENT_EXTENSION: &str = "noctis-download";

/// `NSURLErrorDomain` codes for lost or missing connections (timed out, host not found, cannot
/// connect, connection lost, DNS failure, offline, roaming off, data not allowed).
const NETWORK_ERROR_CODES: [isize; 8] = [-1001, -1003, -1004, -1005, -1006, -1009, -1018, -1020];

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
    /// Stopped with resume data, by the user, by quitting or by a network error.
    Paused,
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
    /// Bytes received and expected when paused; expected is 0 when unknown.
    #[serde(default)]
    received: i64,
    #[serde(default)]
    expected: i64,
    /// Went on from resume data. Resume data taken from such a download points past the end of
    /// the partial file (it counts the earlier part twice), so it is not used.
    #[serde(default)]
    resumed: bool,
    /// Existing file the download replaces once finished; until then `path` is a temporary file
    /// next to it, so a failed download keeps the original.
    #[serde(default)]
    replaces: Option<PathBuf>,
    /// Profile whose site data the download used; missing in records from older versions.
    #[serde(default)]
    profile: Option<ProfileId>,
}

/// Whose cookies and other site data a download uses: a profile's, or the non-persistent store
/// of the private window (or the tab of a deleted space) it came from.
#[derive(Clone)]
pub(crate) enum DownloadScope {
    Profile(ProfileId),
    Store(Weak<WKWebsiteDataStore>),
}

/// Where a download goes on (resume, retry, restart).
#[derive(Debug, PartialEq, Eq)]
enum Route {
    /// A web view of its profile, a hidden one if none is open.
    Profile,
    /// A web view of its private store.
    Store,
    /// An older record without a profile: the active web view of a window of the same kind,
    /// only when the user asks.
    Legacy,
    /// Not at all: its private window closed, or an older record retried automatically.
    Skip,
}

/// What is known of a download's scope when it goes on.
#[derive(Clone, Copy)]
enum ScopeState {
    Profile,
    /// A private store, still open or not.
    Store {
        open: bool,
    },
    /// An older record without a profile.
    Unknown,
}

/// What makes a download go on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trigger {
    User,
    /// A retry after a network error.
    Automatic,
}

fn route(scope: ScopeState, trigger: Trigger) -> Route {
    let automatic = trigger == Trigger::Automatic;
    match scope {
        ScopeState::Profile => Route::Profile,
        ScopeState::Store { open: true } => Route::Store,
        ScopeState::Store { open: false } => Route::Skip,
        ScopeState::Unknown if automatic => Route::Skip,
        ScopeState::Unknown => Route::Legacy,
    }
}

/// A web view that requests with the site data of `scope` (see `Route`).
fn web_view_for(
    scope: Option<&DownloadScope>,
    private: bool,
    trigger: Trigger,
) -> Option<Retained<WKWebView>> {
    let state = match scope {
        Some(DownloadScope::Profile(_)) => ScopeState::Profile,
        Some(DownloadScope::Store(store)) => ScopeState::Store {
            open: store.load().is_some(),
        },
        None => ScopeState::Unknown,
    };
    match (route(state, trigger), scope) {
        (Route::Profile, Some(DownloadScope::Profile(profile))) => {
            crate::window::profile_download_web_view(profile)
        }
        (Route::Store, Some(DownloadScope::Store(store))) => {
            crate::window::store_download_web_view(&*store.load()?)
        }
        (Route::Legacy, _) => crate::window::download_web_view(private),
        _ => None,
    }
}

struct Item {
    record: Record,
    /// Set while running in this launch.
    download: Option<Retained<WKDownload>>,
    private: bool,
    /// `None` for older records without a profile.
    scope: Option<DownloadScope>,
    /// Page the download started from.
    referrer: Option<String>,
    /// Lets a paused or failed download go on from where it stopped; the partial file stays.
    resume_data: Option<Retained<NSData>>,
    auto_retries: u8,
    /// Paused by a network error and waiting for an automatic retry.
    retrying: bool,
    pausing: Pausing,
    /// Handed to WebKit to resume, until the download is attached again.
    resuming: bool,
}

/// A pause waiting for WebKit to hand over the resume data.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pausing {
    No,
    Yes,
    /// Resume was chosen meanwhile; it runs once the resume data arrives.
    ThenResume,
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
    Paused {
        completed: i64,
        total: i64,
        retrying: bool,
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

fn progress_text(completed: i64, total: i64) -> String {
    if total > 0 {
        tr!(
            "downloads-progress",
            completed = byte_count(completed),
            total = byte_count(total)
        )
    } else {
        byte_count(completed)
    }
}

impl Entry {
    /// Text such as "12 MB", "3 MB of 10 MB" or "Failed".
    pub(crate) fn status_text(&self) -> String {
        match self.status {
            Status::Running { completed, total } => progress_text(completed, total),
            Status::Paused {
                completed,
                total,
                retrying,
            } => {
                let progress = progress_text(completed, total);
                if retrying {
                    tr!("downloads-retrying", progress = progress)
                } else {
                    tr!("downloads-paused", progress = progress)
                }
            }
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

    pub(crate) fn is_paused(&self) -> bool {
        matches!(self.status, Status::Paused { .. })
    }

    pub(crate) fn can_retry(&self) -> bool {
        matches!(self.status, Status::Failed) && !self.url.is_empty()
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
    /// When the scheduled refresh runs that hides the toolbar button once the last ended download
    /// is no longer recent (Unix seconds; 0 when none is scheduled).
    expiry: Cell<u64>,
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
            let suggested = suggested_filename.to_string();
            if crate::window::settings::ask_where_to_save() {
                self.ask_destination(download, &suggested, completion_handler.copy());
            } else {
                let destination = self.unique_destination(&suggested);
                self.use_destination(download, &destination, None);
                let url = file_url(&destination);
                completion_handler.call((Retained::as_ptr(&url).cast_mut(),));
            }
        }

        #[unsafe(method(downloadDidFinish:))]
        fn download_did_finish(&self, download: &WKDownload) {
            let (completed, total) = progress_of(download);
            let finished = self.item_mut(download, |item| {
                if let (Some(path), Some(target)) = (&item.record.path, &item.record.replaces) {
                    match std::fs::rename(path, target) {
                        Ok(()) => {
                            item.record.path = item.record.replaces.take();
                        }
                        Err(error) => eprintln!("noctis: could not replace the file: {error}"),
                    }
                }
                item.record.state = State::Finished;
                item.record.ended = Some(now());
                item.record.bytes = completed.max(total);
                item.download = None;
                item.resume_data = None;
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
            error: &NSError,
            resume_data: Option<&NSData>,
        ) {
            let network = error.domain().to_string() == "NSURLErrorDomain"
                && NETWORK_ERROR_CODES.contains(&error.code());
            let (completed, total) = progress_of(download);
            let Some((id, retry_in, partial)) = self.item_mut(download, |item| {
                item.download = None;
                item.record.received = completed;
                item.record.expected = total;
                item.resume_data = resume_data
                    .filter(|_| !item.record.resumed)
                    .map(NSData::retain);
                let mut retry_in = None;
                if item.record.state != State::Cancelled {
                    if network && item.auto_retries < MAX_AUTO_RETRIES {
                        item.auto_retries += 1;
                        item.record.state = State::Paused;
                        item.retrying = true;
                        retry_in = Some(AUTO_RETRY_DELAY * f64::from(item.auto_retries));
                    } else {
                        item.record.state = State::Failed;
                        item.record.ended = Some(now());
                    }
                }
                // Without resume data the partial file is of no use. The path is forgotten with it,
                // so nothing deletes whatever takes the name later.
                let partial = if item.resume_data.is_none() || item.record.state == State::Cancelled
                {
                    item.resume_data = None;
                    item.record.replaces = None;
                    item.record.path.take()
                } else {
                    None
                };
                (item.record.id, retry_in, partial)
            }) else {
                return;
            };
            if let Some(path) = partial {
                let _ = std::fs::remove_file(path);
            }
            self.store_resume_data(id);
            if let Some(delay) = retry_in {
                schedule(delay, move |manager| manager.auto_retry(id));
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

    /// Reads the saved list on first use. Downloads paused when quitting stay paused (and are
    /// offered in the toolbar panel); others that were interrupted count as failed.
    fn ensure_loaded(&self) {
        if self.ivars().loaded.replace(true) {
            return;
        }
        let records = load_records();
        let next = records.iter().map(|r| r.id).max().unwrap_or(0);
        self.ivars().next_id.set(next);
        *self.ivars().items.borrow_mut() = records
            .into_iter()
            .map(|mut record| {
                let resume_data = matches!(record.state, State::Paused | State::Failed)
                    .then(|| resume_path(record.id))
                    .flatten()
                    .and_then(|path| std::fs::read(path).ok())
                    .map(|bytes| NSData::with_bytes(&bytes));
                if matches!(record.state, State::Starting | State::Running)
                    || (record.state == State::Paused && resume_data.is_none())
                {
                    record.state = State::Failed;
                }
                Item {
                    scope: record.profile.clone().map(DownloadScope::Profile),
                    record,
                    download: None,
                    private: false,
                    referrer: None,
                    resume_data,
                    auto_retries: 0,
                    retrying: false,
                    resuming: false,
                    pausing: Pausing::No,
                }
            })
            .collect();
    }

    /// A page load turned into a download: decide the destination and list it.
    pub fn start(&self, download: &WKDownload, private: bool, scope: DownloadScope) {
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
                received: 0,
                expected: 0,
                resumed: false,
                replaces: None,
                profile: match &scope {
                    DownloadScope::Profile(profile) => Some(profile.clone()),
                    DownloadScope::Store(_) => None,
                },
            },
            download: Some(download.retain()),
            private,
            scope: Some(scope),
            referrer,
            resume_data: None,
            auto_retries: 0,
            retrying: false,
            resuming: false,
            pausing: Pausing::No,
        });
        self.ensure_timer();
        self.changed(!private);
    }

    /// Every listed download, newest first. Downloads from private windows are listed only
    /// when `private` (for private windows).
    pub(crate) fn entries(&self, private: bool) -> Vec<Entry> {
        self.ensure_loaded();
        self.ivars()
            .items
            .borrow()
            .iter()
            .rev()
            .filter(|item| listed_in(item.private, private))
            .map(entry_of)
            .collect()
    }

    /// Downloads for the toolbar panel: running ones and those that ended within the last hour.
    pub(crate) fn recent_entries(&self, private: bool) -> Vec<Entry> {
        let since = now().saturating_sub(TOOLBAR_RECENT_SECONDS);
        self.entries(private)
            .into_iter()
            .filter(|e| {
                e.is_running() || e.is_paused() || e.ended.is_some_and(|ended| ended >= since)
            })
            .take(TOOLBAR_LIST_LIMIT)
            .collect()
    }

    /// `None` hides the toolbar button: nothing is running and nothing ended within the last hour.
    pub(crate) fn toolbar_state(&self, private: bool) -> Option<ToolbarState> {
        self.ensure_loaded();
        let since = now().saturating_sub(TOOLBAR_RECENT_SECONDS);
        let items = self.ivars().items.borrow();
        let listed = || items.iter().filter(|item| listed_in(item.private, private));
        let running: Vec<(i64, i64)> = listed()
            .filter_map(|item| item.download.as_deref())
            .map(progress_of)
            .collect();
        let recent = listed().any(|item| {
            item.record.state == State::Paused
                || item.record.ended.is_some_and(|ended| ended >= since)
        });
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
        self.entries(false)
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

    /// Stops a running or paused download and deletes the partial file once stopped.
    pub(crate) fn cancel(&self, id: u64) {
        let Some((download, partial)) = self
            .with_item(id, |item| {
                if !matches!(
                    item.record.state,
                    State::Starting | State::Running | State::Paused
                ) {
                    return None;
                }
                // WebKit doesn't report a failure for downloads cancelled here.
                let download = item.download.take();
                item.record.state = State::Cancelled;
                item.record.ended = Some(now());
                item.resume_data = None;
                item.retrying = false;
                Some((download, item.record.path.clone()))
            })
            .flatten()
        else {
            return;
        };
        self.store_resume_data(id);
        let Some(download) = download else {
            if let Some(path) = partial {
                let _ = std::fs::remove_file(path);
            }
            self.changed(true);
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

    /// Stops a running download, keeping what it has received so it can be resumed.
    pub(crate) fn pause(&self, id: u64) {
        let Some(download) = self
            .with_item(id, |item| {
                if item.record.state != State::Running {
                    return None;
                }
                let download = item.download.take()?;
                let (completed, total) = progress_of(&download);
                item.record.received = completed;
                item.record.expected = total;
                item.record.state = State::Paused;
                Some(download)
            })
            .flatten()
        else {
            return;
        };
        self.cancel_keeping_resume_data(id, &download, || {});
        self.changed(true);
    }

    /// Cancels `download` and stores its resume data; a download that can't be resumed fails.
    fn cancel_keeping_resume_data(
        &self,
        id: u64,
        download: &WKDownload,
        done: impl Fn() + 'static,
    ) {
        self.with_item(id, |item| item.pausing = Pausing::Yes);
        let block = RcBlock::new(move |data: *mut NSData| {
            let manager =
                manager(MainThreadMarker::new().expect("WebKit calls back on the main thread"));
            // SAFETY: WebKit passes resume data or nil.
            let data = unsafe { data.as_ref() }.map(NSData::retain);
            let resume = manager
                .with_item(id, |item| {
                    std::mem::replace(&mut item.pausing, Pausing::No) == Pausing::ThenResume
                })
                .unwrap_or(false);
            let partial = manager
                .with_item(id, |item| {
                    if item.record.state != State::Paused {
                        return None;
                    }
                    // Without usable resume data, resuming starts over; the partial file and its
                    // path are dropped.
                    item.resume_data = data.clone().filter(|_| !item.record.resumed);
                    if item.resume_data.is_some() {
                        return None;
                    }
                    item.record.replaces = None;
                    item.record.path.take()
                })
                .flatten();
            if let Some(path) = partial {
                let _ = std::fs::remove_file(path);
            }
            manager.store_resume_data(id);
            manager.changed(true);
            done();
            if resume {
                manager.resume(id);
            }
        });
        // SAFETY: `download` is a valid WKDownload; the completion handler runs on the main thread.
        unsafe { download.cancel(Some(&block)) };
    }

    /// Goes on with a paused download, or starts it over when it has no resume data.
    pub(crate) fn resume(&self, id: u64) {
        self.resume_with(id, Trigger::User);
    }

    /// `resume`; older records without a profile are not retried automatically.
    fn resume_with(&self, id: u64, trigger: Trigger) {
        let Some(resumable) = self
            .with_item(id, |item| {
                if !matches!(item.record.state, State::Paused | State::Failed) {
                    return None;
                }
                if item.pausing != Pausing::No {
                    item.pausing = Pausing::ThenResume;
                    return None;
                }
                item.retrying = false;
                item.resuming = item.resume_data.is_some();
                Some(
                    item.resume_data
                        .clone()
                        .map(|data| (data, item.private, item.scope.clone())),
                )
            })
            .flatten()
        else {
            return;
        };
        let Some((data, private, scope)) = resumable else {
            self.restart(id, trigger);
            return;
        };
        let Some(web_view) = web_view_for(scope.as_ref(), private, trigger) else {
            self.with_item(id, |item| item.resuming = false);
            return;
        };
        let block = RcBlock::new(move |download: NonNull<WKDownload>| {
            let manager =
                manager(MainThreadMarker::new().expect("WebKit calls back on the main thread"));
            // SAFETY: WebKit passes a valid download.
            manager.attach(id, unsafe { download.as_ref() });
        });
        // SAFETY: `data` is resume data WebKit handed out; the handler runs on the main thread.
        unsafe { web_view.resumeDownloadFromResumeData_completionHandler(&data, &block) };
        self.changed(false);
    }

    /// Starts a failed download again: from where it stopped when possible, else from the start.
    pub(crate) fn retry(&self, id: u64) {
        if self.with_item(id, |item| item.auto_retries = 0).is_some() {
            self.resume(id);
        }
    }

    fn restart(&self, id: u64, trigger: Trigger) {
        let Some((url, private, scope)) = self.with_item(id, |item| {
            (item.record.url.clone(), item.private, item.scope.clone())
        }) else {
            return;
        };
        let (Some(url), Some(web_view)) = (
            NSURL::URLWithString(&NSString::from_str(&url)),
            web_view_for(scope.as_ref(), private, trigger),
        ) else {
            return;
        };
        self.with_item(id, |item| {
            item.record.path = None;
            item.record.replaces = None;
            item.record.state = State::Starting;
        });
        let block = RcBlock::new(move |download: NonNull<WKDownload>| {
            let manager =
                manager(MainThreadMarker::new().expect("WebKit calls back on the main thread"));
            // SAFETY: WebKit passes a valid download.
            manager.attach(id, unsafe { download.as_ref() });
        });
        // SAFETY: Starts a download of a parsed URL; the handler runs on the main thread.
        unsafe {
            web_view.startDownloadUsingRequest_completionHandler(
                &NSURLRequest::requestWithURL(&url),
                &block,
            );
        }
        self.changed(true);
    }

    /// Ties a resumed or restarted `download` to listed download `id`.
    fn attach(&self, id: u64, download: &WKDownload) {
        // SAFETY: `self` is the shared DownloadManager, never freed before exit, so the weak delegate reference never dangles.
        unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        let attached = self.with_item(id, |item| {
            item.resuming = false;
            if !matches!(
                item.record.state,
                State::Starting | State::Paused | State::Failed
            ) {
                return false;
            }
            item.download = Some(download.retain());
            item.record.resumed = item.resume_data.take().is_some();
            item.retrying = false;
            item.record.ended = None;
            if item.record.path.is_some() {
                item.record.state = State::Running;
            }
            true
        });
        if attached != Some(true) {
            // Stopped or removed meanwhile.
            // SAFETY: `download` is a valid WKDownload.
            unsafe { download.cancel(None) };
            return;
        }
        self.store_resume_data(id);
        self.ensure_timer();
        self.changed(true);
    }

    fn auto_retry(&self, id: u64) {
        if self.with_item(id, |item| item.retrying) == Some(true) {
            self.resume_with(id, Trigger::Automatic);
        }
    }

    /// Profiles whose downloads are going on or about to (starting, running, being resumed).
    pub(crate) fn profiles_in_use(&self) -> Vec<ProfileId> {
        self.ivars()
            .items
            .borrow()
            .iter()
            .filter(|item| {
                item.download.is_some() || item.resuming || item.record.state == State::Starting
            })
            .filter_map(|item| match &item.scope {
                Some(DownloadScope::Profile(profile)) => Some(profile.clone()),
                _ => None,
            })
            .collect()
    }

    /// Running downloads from normal windows. Downloads still waiting for a destination are not
    /// counted: they have nothing to pause yet.
    fn running_normal_count(&self) -> usize {
        self.ivars()
            .items
            .borrow()
            .iter()
            .filter(|item| {
                !item.private && item.download.is_some() && item.record.state == State::Running
            })
            .count()
    }

    /// Unfinished downloads from private windows: running, waiting for a destination, or paused
    /// or failed with a partial file kept.
    pub(crate) fn unfinished_private_count(&self) -> usize {
        self.ivars()
            .items
            .borrow()
            .iter()
            .filter(|item| item.private && is_unfinished(item))
            .count()
    }

    /// Before quitting: pauses running downloads from normal windows, so the next launch can
    /// offer to resume them, and discards those from private windows ([`Self::discard_private`]).
    /// Calls `done` once WebKit has stopped them (or after a timeout). Returns false, without
    /// calling `done`, when nothing needs waiting for.
    pub(crate) fn pause_for_quit(&self, done: impl Fn() + 'static) -> bool {
        let remaining = Rc::new(Cell::new(2_u8));
        let part = move || {
            remaining.set(remaining.get().saturating_sub(1));
            if remaining.get() == 0 {
                done();
            }
        };
        let part = Rc::new(part);
        let pausing = {
            let part = Rc::clone(&part);
            self.pause_normal_for_quit(move || part())
        };
        let discarding = {
            let part = Rc::clone(&part);
            self.discard_private(move || part())
        };
        match (pausing, discarding) {
            (false, false) => false,
            (true, true) => true,
            _ => {
                part();
                true
            }
        }
    }

    /// Stops the unfinished downloads of private windows, deletes their partial files and drops
    /// every private download from the list; finished files stay. Calls `done` once WebKit has
    /// stopped them, or after a timeout (the files are deleted then anyway). Returns false,
    /// without calling `done`, when none was running.
    pub(crate) fn discard_private(&self, done: impl Fn() + 'static) -> bool {
        let removed: Vec<Item> = {
            let mut items = self.ivars().items.borrow_mut();
            let (removed, kept) = std::mem::take(&mut *items)
                .into_iter()
                .partition(|item| item.private);
            *items = kept;
            removed
        };
        if removed.is_empty() {
            return false;
        }
        let mut partials = Vec::new();
        let mut running = Vec::new();
        for item in removed {
            if !is_unfinished(&item) {
                continue;
            }
            partials.extend(item.record.path.clone());
            if let Some(download) = item.download {
                running.push(download);
            }
        }
        self.changed(false);
        let delete = {
            let partials = partials.clone();
            move || {
                for path in &partials {
                    let _ = std::fs::remove_file(path);
                }
            }
        };
        if running.is_empty() {
            delete();
            return false;
        }
        let remaining = Rc::new(Cell::new(running.len()));
        let done = Rc::new(Cell::new(Some(Box::new(done) as Box<dyn Fn()>)));
        // Runs once, when WebKit has stopped them all or at the timeout, whichever comes first:
        // a later delete could remove a new file saved under the same name.
        let finished = Cell::new(false);
        let finish = Rc::new(move || {
            if finished.replace(true) {
                return;
            }
            delete();
            if let Some(done) = done.take() {
                done();
            }
        });
        for download in running {
            let remaining = Rc::clone(&remaining);
            let finish = Rc::clone(&finish);
            let block = RcBlock::new(move |_resume_data: *mut NSData| {
                remaining.set(remaining.get().saturating_sub(1));
                if remaining.get() == 0 {
                    finish();
                }
            });
            // SAFETY: `download` is a valid WKDownload; the handler runs on the main thread.
            unsafe { download.cancel(Some(&block)) };
        }
        schedule(QUIT_PAUSE_TIMEOUT, move |_| finish());
        true
    }

    /// Pauses running downloads from normal windows; see [`Self::pause_for_quit`].
    fn pause_normal_for_quit(&self, done: impl Fn() + 'static) -> bool {
        let downloads: Vec<(u64, Retained<WKDownload>)> = self
            .ivars()
            .items
            .borrow_mut()
            .iter_mut()
            .filter(|item| !item.private && item.record.state == State::Running)
            .filter_map(|item| {
                let download = item.download.take()?;
                let (completed, total) = progress_of(&download);
                item.record.received = completed;
                item.record.expected = total;
                item.record.state = State::Paused;
                Some((item.record.id, download))
            })
            .collect();
        if downloads.is_empty() {
            return false;
        }
        self.save();
        let remaining = Rc::new(Cell::new(downloads.len()));
        let done = Rc::new(Cell::new(Some(Box::new(done) as Box<dyn Fn()>)));
        let finish = {
            let done = Rc::clone(&done);
            move || {
                if let Some(done) = done.take() {
                    done();
                }
            }
        };
        for (id, download) in downloads {
            let remaining = Rc::clone(&remaining);
            let finish = finish.clone();
            self.cancel_keeping_resume_data(id, &download, move || {
                remaining.set(remaining.get().saturating_sub(1));
                if remaining.get() == 0 {
                    finish();
                }
            });
        }
        schedule(QUIT_PAUSE_TIMEOUT, move |_| finish());
        true
    }

    /// Keeps the resume data of download `id` on disk while it has some, for the next launch.
    fn store_resume_data(&self, id: u64) {
        let Some(path) = resume_path(id) else {
            return;
        };
        let data = self
            .with_item(id, |item| {
                (!item.private).then(|| item.resume_data.clone()).flatten()
            })
            .flatten();
        match data {
            Some(data) => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(error) = std::fs::write(&path, data.to_vec()) {
                    eprintln!("noctis: could not save download resume data: {error}");
                }
            }
            None => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    /// `replaces` is the existing file a temporary `destination` replaces when finished.
    fn use_destination(
        &self,
        download: &WKDownload,
        destination: &Path,
        replaces: Option<PathBuf>,
    ) {
        self.item_mut(download, |item| {
            item.record.name = file_name(replaces.as_deref().unwrap_or(destination));
            item.record.path = Some(destination.to_path_buf());
            item.record.replaces = replaces;
            item.record.state = State::Running;
        });
        self.changed(true);
    }

    /// Asks where to save with a save panel, attached to the download's window when it has one.
    fn ask_destination(
        &self,
        download: &WKDownload,
        suggested: &str,
        completion_handler: RcBlock<dyn Fn(*mut NSURL)>,
    ) {
        let mtm = self.mtm();
        let panel = NSSavePanel::savePanel(mtm);
        let folder = crate::window::settings::download_folder();
        panel.setDirectoryURL(Some(&file_url(&folder)));
        panel.setNameFieldStringValue(&NSString::from_str(&sanitized_name(suggested)));
        // SAFETY: WKDownload's webView and NSView's window are getters without arguments.
        let window = unsafe { download.webView() }.and_then(|w| w.window());
        let this = self.retain();
        let download = download.retain();
        let chosen_panel = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let chosen = (response == NSModalResponseOK)
                .then(|| chosen_panel.URL().and_then(|u| u.path()))
                .flatten()
                .map(|p| PathBuf::from(p.to_string()));
            if let Some(destination) = chosen {
                // The panel has already asked whether to replace an existing file; it is replaced
                // only when the download finishes.
                let file = if destination.exists() {
                    let temporary = replacement_path(&destination);
                    this.use_destination(&download, &temporary, Some(destination));
                    temporary
                } else {
                    this.use_destination(&download, &destination, None);
                    destination
                };
                let url = file_url(&file);
                completion_handler.call((Retained::as_ptr(&url).cast_mut(),));
            } else {
                this.item_mut(&download, |item| {
                    item.record.state = State::Cancelled;
                    item.record.ended = Some(now());
                    item.download = None;
                });
                this.changed(true);
                completion_handler.call((std::ptr::null_mut(),));
            }
        });
        match window {
            Some(window) => panel.beginSheetModalForWindow_completionHandler(&window, &handler),
            None => panel.beginWithCompletionHandler(&handler),
        }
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

    /// Removes a download that is not running from the list; a finished file stays, a partial
    /// one is deleted.
    pub(crate) fn remove(&self, id: u64) {
        self.remove_where(|item| item.record.id == id);
    }

    /// Removes every download that is not running from the list, like `remove`.
    pub(crate) fn clear(&self) {
        self.ensure_loaded();
        self.remove_where(|_| true);
    }

    fn remove_where(&self, matches: impl Fn(&Item) -> bool) {
        let removed: Vec<Item> = {
            let mut items = self.ivars().items.borrow_mut();
            let (removed, kept) = std::mem::take(&mut *items)
                .into_iter()
                .partition(|item| item.download.is_none() && matches(item));
            *items = kept;
            removed
        };
        for item in removed {
            if item.resume_data.is_some() {
                if let Some(path) = &item.record.path {
                    let _ = std::fs::remove_file(path);
                }
                if let Some(path) = resume_path(item.record.id) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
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
        self.schedule_expiry();
    }

    /// The toolbar lists downloads that ended within the last hour; refreshes each time one stops
    /// being recent, so the list shrinks and the button hides by itself.
    fn schedule_expiry(&self) {
        let now = now();
        let since = now.saturating_sub(TOOLBAR_RECENT_SECONDS);
        let next = self
            .ivars()
            .items
            .borrow()
            .iter()
            .filter_map(|item| item.record.ended)
            .filter(|ended| *ended >= since)
            .min()
            .map(|ended| ended + TOOLBAR_RECENT_SECONDS + 1);
        let Some(next) = next else {
            return;
        };
        let scheduled = self.ivars().expiry.get();
        if scheduled > now && scheduled <= next {
            return;
        }
        self.ivars().expiry.set(next);
        #[expect(clippy::cast_precision_loss, reason = "the delay is at most an hour")]
        let delay = next.saturating_sub(now) as f64;
        crate::cocoa::after(delay, move || {
            let manager = manager(MainThreadMarker::new().expect("timers run on the main thread"));
            manager.ivars().expiry.set(0);
            manager.changed(false);
        });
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
        let dir = crate::window::settings::download_folder();
        let _ = std::fs::create_dir_all(&dir);
        let reserved: Vec<PathBuf> = self
            .ivars()
            .items
            .borrow()
            .iter()
            // Running downloads, and paused or failed ones that can go on into their partial file.
            .filter(|i| i.download.is_some() || i.resume_data.is_some())
            .filter_map(|i| i.record.path.clone())
            .collect();
        unused_path(&dir, suggested, &reserved)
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

/// A path in `dir` for `suggested` that neither exists nor is `reserved` by another download:
/// first the original name, then "name 2.ext" and so on.
fn unused_path(dir: &Path, suggested: &str, reserved: &[PathBuf]) -> PathBuf {
    let name = sanitized_name(suggested);
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => (name[..dot].to_owned(), name[dot..].to_owned()),
        _ => (name.clone(), String::new()),
    };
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

/// `suggested` with path separators and other characters that can't appear in a file name
/// replaced, and never empty or hidden.
fn sanitized_name(suggested: &str) -> String {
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
    if name.is_empty() {
        tr!("downloads-default-name")
    } else {
        name
    }
}

fn file_url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// Runs `action` on the shared manager after `delay` seconds.
fn schedule(delay: f64, action: impl Fn(&DownloadManager) + 'static) {
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        action(&manager(
            MainThreadMarker::new().expect("timer runs on the main thread"),
        ));
    });
    // SAFETY: The block only touches main-thread state; the timer runs on the main run loop, in
    // the common modes so it also fires while quitting waits.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(delay, false, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
}

/// Asks before quitting while downloads are running. Those from normal windows are paused for
/// the next launch; unfinished ones from private windows stop and their partial files go.
pub(crate) fn may_quit(mtm: MainThreadMarker) -> bool {
    let manager = manager(mtm);
    let count = manager.running_normal_count();
    let private = manager.unfinished_private_count();
    if count == 0 && private == 0 {
        return true;
    }
    crate::sheet::ask_now(mtm, &quit_confirmation(count, private)).confirmed
}

/// Quitting with `count` downloads running and `private` unfinished ones from private windows.
fn quit_confirmation(count: usize, private: usize) -> crate::sheet::Confirmation {
    let mut message = Vec::new();
    if count > 0 {
        message.push(tr!("downloads-quit-message", count = count));
    }
    if private > 0 {
        message.push(tr!("downloads-quit-private", count = private));
    }
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("downloads-quit-title"),
        tr!("downloads-quit"),
        tr!("downloads-quit-cancel"),
    )
    .message(message.join(" "))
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

/// Downloads of private windows are listed only in private windows.
#[expect(clippy::fn_params_excessive_bools, reason = "two independent facts")]
fn listed_in(private_download: bool, private_window: bool) -> bool {
    private_window || !private_download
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
        (State::Paused, _) => Status::Paused {
            completed: record.received,
            total: record.expected,
            retrying: item.retrying,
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

fn resume_path(id: u64) -> Option<PathBuf> {
    Some(
        store_path()?
            .parent()?
            .join(RESUME_DIR)
            .join(format!("{id}.data")),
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

fn is_unfinished(item: &Item) -> bool {
    item.download.is_some()
        || matches!(
            item.record.state,
            State::Starting | State::Running | State::Paused
        )
        || item.resume_data.is_some()
}

/// An unused temporary name next to `target`.
fn replacement_path(target: &Path) -> PathBuf {
    let name = file_name(target);
    let mut path = target.with_file_name(format!("{name}.{REPLACEMENT_EXTENSION}"));
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = target.with_file_name(format!("{name} {n}.{REPLACEMENT_EXTENSION}"));
    }
    path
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
    #[test]
    fn quitting_with_downloads_running_defaults_to_cancel() {
        let c = super::quit_confirmation(2, 1);
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert!(
            c.message
                .contains(&tr!("downloads-quit-private", count = 1)),
            "{}",
            c.message
        );
    }

    use super::{Record, Route, ScopeState, State, Trigger, route, sanitized_name, unused_path};

    #[test]
    fn private_downloads_are_listed_only_in_private_windows() {
        assert!(!super::listed_in(true, false));
        assert!(super::listed_in(true, true));
        assert!(super::listed_in(false, false));
        assert!(super::listed_in(false, true));
    }

    #[test]
    fn suggested_names_cannot_leave_the_folder_or_hide() {
        assert_eq!(sanitized_name("../../evil.sh"), "_.._evil.sh");
        assert_eq!(sanitized_name("a/b:c"), "a_b_c");
        assert_eq!(sanitized_name("line\nbreak\u{7}.txt"), "line_break_.txt");
        assert_eq!(sanitized_name("  .hidden"), "hidden");
        assert_eq!(sanitized_name("...profile"), "profile");
        for empty in ["", "   ", "...", "."] {
            let name = sanitized_name(empty);
            assert!(
                !name.is_empty() && !name.starts_with('.'),
                "{empty:?} gave {name:?}"
            );
        }
    }

    #[test]
    fn downloads_never_overwrite() {
        let dir =
            std::env::temp_dir().join(format!("noctis-test-downloads-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = unused_path(&dir, "report.pdf", &[]);
        assert_eq!(first, dir.join("report.pdf"));
        std::fs::write(&first, b"x").unwrap();
        let second = unused_path(&dir, "report.pdf", &[]);
        assert_eq!(second, dir.join("report 2.pdf"));
        // A running download's file may not exist yet.
        let third = unused_path(&dir, "report.pdf", std::slice::from_ref(&second));
        assert_eq!(third, dir.join("report 3.pdf"));
        assert_eq!(
            unused_path(&dir, "../report.pdf", &[]).parent(),
            Some(dir.as_path())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn downloads_go_on_only_with_their_own_site_data() {
        assert_eq!(route(ScopeState::Profile, Trigger::User), Route::Profile);
        assert_eq!(
            route(ScopeState::Profile, Trigger::Automatic),
            Route::Profile,
            "automatic retry"
        );
        assert_eq!(
            route(ScopeState::Store { open: true }, Trigger::Automatic),
            Route::Store
        );
        let closed = ScopeState::Store { open: false };
        assert_eq!(
            route(closed, Trigger::User),
            Route::Skip,
            "private window closed"
        );
        assert_eq!(
            route(ScopeState::Unknown, Trigger::User),
            Route::Legacy,
            "older record, by the user"
        );
        assert_eq!(
            route(ScopeState::Unknown, Trigger::Automatic),
            Route::Skip,
            "older record, automatic"
        );
    }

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
            received: 0,
            expected: 0,
            resumed: false,
            replaces: None,
            profile: Some(crate::space::ProfileId::new("p")),
        };
        let json = serde_json::to_string(&[record]).unwrap();
        assert!(json.contains(r#""state":"finished""#));
        let back: Vec<Record> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].id, 7);
        assert_eq!(back[0].ended, Some(1_800_000_010));
        assert!(back[0].state == State::Finished);
        assert_eq!(back[0].profile, Some(crate::space::ProfileId::new("p")));
        let old: Record = serde_json::from_str(
            r#"{"id":1,"name":"a","path":null,"url":"https://a.test/a","bytes":0,"state":"failed","started":1,"ended":null}"#,
        )
        .unwrap();
        assert_eq!(
            old.profile, None,
            "records from older versions have no profile"
        );
    }
}
