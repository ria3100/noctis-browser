// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! History and bookmark storage (noctis-storage) and their list windows.
//!
//! Stored per profile in `library.sqlite3` in the profile's folder. With NOCTIS_TEMPORARY_PROFILE
//! the data lives in memory only.

mod swift;

use crate::space::{ProfileId, SpaceId};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use noctis_storage::Storage;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSWindow, NSWindowDidChangeOcclusionStateNotification, NSWindowOcclusionState,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSCalendar, NSDate, NSIndexSet, NSLocale, NSNotification, NSNotificationCenter, NSObject,
    NSObjectProtocol, NSSize, NSString,
};

const WINDOW_WIDTH: f64 = 680.0;
const WINDOW_HEIGHT: f64 = 460.0;
/// History entries loaded at a time; more load when scrolling near the end.
const HISTORY_PAGE: usize = 200;
/// Visits within this many seconds refresh the History window once.
const REFRESH_DELAY: f64 = 0.5;

/// In the profile's folder.
const LIBRARY_FILE: &str = "library.sqlite3";

thread_local! {
    static STORAGE: RefCell<HashMap<ProfileId, Storage>> = RefCell::new(HashMap::new());
    static HISTORY_WINDOW: OnceCell<Retained<LibraryWindow>> = const { OnceCell::new() };
    static BOOKMARKS_WINDOW: OnceCell<Retained<LibraryWindow>> = const { OnceCell::new() };
}

/// A library that fails to open is retried on the next call. `None` for a profile that is not
/// registered; a temporary profile's library is in memory.
pub fn with_storage<R>(profile: &ProfileId, f: impl FnOnce(&Storage) -> R) -> Option<R> {
    if !crate::space::has_profile(profile) {
        return None;
    }
    STORAGE.with(|cell| {
        let mut libraries = cell.borrow_mut();
        if !libraries.contains_key(profile) {
            let path = crate::profile::profile_file(profile, LIBRARY_FILE);
            match Storage::open(path.as_deref()) {
                Ok(storage) => {
                    libraries.insert(profile.clone(), storage);
                }
                Err(error) => {
                    eprintln!("noctis: could not open history: {error}");
                    return None;
                }
            }
        }
        libraries.get(profile).map(f)
    })
}

/// The library of `space`'s profile.
pub fn with_space_storage<R>(space: &SpaceId, f: impl FnOnce(&Storage) -> R) -> Option<R> {
    with_storage(&crate::space::profile_of(space)?, f)
}

/// Moves the History and Bookmarks windows of a deleted space to another space of its profile, or
/// closes them if the profile went with it.
pub fn space_removed(space: &SpaceId, profile: &ProfileId) {
    let sibling = crate::space::spaces_of(profile).into_iter().next();
    for cell in [&HISTORY_WINDOW, &BOOKMARKS_WINDOW] {
        let Some(window) = cell.with(|cell| cell.get().cloned()) else {
            continue;
        };
        if window.ivars().space.borrow().as_ref() != Some(space) {
            continue;
        }
        match &sibling {
            Some(sibling) => {
                *window.ivars().space.borrow_mut() = Some(sibling.id.clone());
                window.refresh_title();
            }
            None => {
                if let Some(panel) = window.ivars().window.get() {
                    panel.close();
                }
            }
        }
    }
}

/// Closes the profile's database before its folder is deleted.
pub fn forget_profile(profile: &ProfileId) {
    STORAGE.with(|cell| cell.borrow_mut().remove(profile));
}

/// Unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Only http(s) and file URLs are recorded (not about:blank, data:, ...).
fn is_recordable(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://")
}

pub fn record_visit(profile: &ProfileId, url: &str, title: &str) {
    if !is_recordable(url) {
        return;
    }
    with_storage(profile, |s| {
        if let Err(error) = s.record_visit(url, title, now()) {
            eprintln!("noctis: could not save history: {error}");
        }
    });
    refresh_history_window();
}

/// Records the title learned after the page loads.
pub fn update_title(profile: &ProfileId, url: &str, title: &str) {
    if !is_recordable(url) {
        return;
    }
    with_storage(profile, |s| {
        if let Err(error) = s.update_title(url, title) {
            eprintln!("noctis: could not save history: {error}");
        }
    });
    refresh_history_window();
}

pub fn show_history(mtm: MainThreadMarker, space: &SpaceId) {
    let window = HISTORY_WINDOW.with(|cell| {
        cell.get_or_init(|| LibraryWindow::new(mtm, Kind::History))
            .clone()
    });
    window.show(space);
}

pub fn show_bookmarks(mtm: MainThreadMarker, space: &SpaceId) {
    let window = BOOKMARKS_WINDOW.with(|cell| {
        cell.get_or_init(|| LibraryWindow::new(mtm, Kind::Bookmarks))
            .clone()
    });
    window.show(space);
}

pub fn spaces_changed() {
    for cell in [&HISTORY_WINDOW, &BOOKMARKS_WINDOW] {
        if let Some(window) = cell.with(|cell| cell.get().cloned()) {
            window.refresh_title();
        }
    }
}

/// Clears history visited since `since` (all of it when `None`) from `profile`, or every profile.
pub(crate) fn clear_history_in(profile: Option<&ProfileId>, since: Option<i64>) {
    for each in crate::space::profiles() {
        if profile.is_some_and(|p| *p != each) {
            continue;
        }
        if let Some(Err(error)) = with_storage(&each, |s| s.clear_history(since)) {
            eprintln!("noctis: could not clear history: {error}");
        }
    }
    refresh_history_window();
}

/// Marks the History window stale and, if it is on screen, reloads it once after a short delay,
/// so that a run of visits reloads it once; a window off screen reloads when it is seen again.
fn refresh_history_window() {
    let Some(window) = HISTORY_WINDOW.with(|cell| cell.get().cloned()) else {
        return;
    };
    window.ivars().stale.set(true);
    if !window.is_on_screen() || window.ivars().refresh_pending.replace(true) {
        return;
    }
    crate::cocoa::after(REFRESH_DELAY, move || {
        window.ivars().refresh_pending.set(false);
        if window.ivars().stale.get() && window.is_on_screen() {
            window.reload_in_place();
        }
    });
}

fn bookmarks_changed() {
    if let Some(window) = BOOKMARKS_WINDOW.with(|cell| cell.get().cloned()) {
        window.reload_in_place();
    }
    for app in crate::window::all_controllers() {
        app.refresh_bookmark_button();
        // Tab context menus show Add or Remove Bookmark.
        app.refresh_tab_list();
    }
}

/// Called after importing browser data; refreshes the lists and the address bar star.
pub fn imported() {
    refresh_history_window();
    bookmarks_changed();
}

pub fn is_bookmarkable(url: &str) -> bool {
    is_recordable(url)
}

pub fn is_bookmarked(profile: &ProfileId, url: &str) -> bool {
    with_storage(profile, |s| s.is_bookmarked(url))
        .and_then(Result::ok)
        .unwrap_or(false)
}

pub fn toggle_bookmark(profile: &ProfileId, url: &str, title: &str) {
    if !is_bookmarkable(url) {
        return;
    }
    let result = with_storage(profile, |s| -> Result<(), noctis_storage::Error> {
        if s.is_bookmarked(url)? {
            s.remove_bookmark(url)
        } else {
            s.add_bookmark(url, title, now())
        }
    });
    if let Some(Err(error)) = result {
        eprintln!("noctis: could not save the bookmark: {error}");
    }
    bookmarks_changed();
}

/// In insertion order.
pub fn bookmarks(profile: &ProfileId) -> Vec<noctis_storage::Bookmark> {
    with_storage(profile, |s| s.bookmarks(""))
        .and_then(Result::ok)
        .unwrap_or_default()
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    History,
    Bookmarks,
}

struct Row {
    url: String,
    title: String,
    /// Last visit, in Unix seconds.
    time: i64,
    /// A site heading when grouping history by site: `title` is the site and this the number of
    /// pages under it.
    group: Option<usize>,
}

/// Which history the window lists, chosen next to the search field.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Period {
    Today,
    Yesterday,
    LastWeek,
    #[default]
    All,
}

impl Period {
    /// `since..until` in Unix seconds.
    fn range(self) -> (Option<i64>, Option<i64>) {
        match self {
            Self::Today => (Some(start_of_day(0)), None),
            Self::Yesterday => (Some(start_of_day(-1)), Some(start_of_day(0))),
            Self::LastWeek => (Some(start_of_day(-6)), None),
            Self::All => (None, None),
        }
    }
}

/// The host without `www.`, which groups and deletes history by site.
fn site_of(url: &str) -> Option<String> {
    let host = url::Url::parse(url).ok()?.host_str()?.to_owned();
    Some(crate::content_blocker::site_domain(&host))
}

fn is_on_site(url: &str, site: &str) -> bool {
    site_of(url).is_some_and(|host| host == site || host.ends_with(&format!(".{site}")))
}

/// Entries under one heading per site; sites ordered by their latest visit.
fn group_by_site(entries: Vec<Row>) -> Vec<Row> {
    let mut groups: Vec<(String, Vec<Row>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for entry in entries {
        let site = site_of(&entry.url).unwrap_or_default();
        if let Some(&i) = index.get(&site) {
            groups[i].1.push(entry);
        } else {
            index.insert(site.clone(), groups.len());
            groups.push((site, vec![entry]));
        }
    }
    groups
        .into_iter()
        .flat_map(|(site, rows)| {
            let heading = Row {
                url: String::new(),
                title: site,
                time: rows.first().map_or(0, |r| r.time),
                group: Some(rows.len()),
            };
            std::iter::once(heading).chain(rows)
        })
        .collect()
}

#[derive(Default)]
pub struct Ivars {
    kind: Kind,
    space: RefCell<Option<SpaceId>>,
    window: OnceCell<Retained<NSWindow>>,
    rows: RefCell<Vec<Row>>,
    period: Cell<Period>,
    grouped: Cell<bool>,
    /// All history for the current search and period is loaded.
    complete: Cell<bool>,
    /// The library changed since the list was last loaded.
    stale: Cell<bool>,
    /// A reload after a change is scheduled.
    refresh_pending: Cell<bool>,
    /// The screen that fills the window.
    swift: OnceCell<crate::swift_ui::SwiftView>,
    /// The screen's search.
    query: RefCell<String>,
    /// See `LibrarySnapshot::generation` and `shown`.
    generation: Cell<u64>,
    shown: Cell<u64>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisLibraryWindow"]
    #[ivars = Ivars]
    pub struct LibraryWindow;

    unsafe impl NSObjectProtocol for LibraryWindow {}

    impl LibraryWindow {
        #[unsafe(method(windowOcclusionChanged:))]
        fn window_occlusion_changed(&self, _notification: &NSNotification) {
            if self.ivars().stale.get() && self.is_on_screen() {
                self.reload_in_place();
            }
        }
    }
);

impl LibraryWindow {
    fn delete_urls(&self, urls: &[String]) {
        let kind = self.ivars().kind;
        self.with_library(|s| {
            for url in urls {
                let _ = match kind {
                    Kind::History => s.delete_history(url),
                    Kind::Bookmarks => s.remove_bookmark(url),
                };
            }
        });
        match kind {
            Kind::History => self.reload_in_place(),
            Kind::Bookmarks => bookmarks_changed(),
        }
    }

    /// Asks for a new name for the bookmark of `url`.
    fn rename(&self, url: &str) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let Some(title) = self
            .ivars()
            .rows
            .borrow()
            .iter()
            .find(|r| r.url == url)
            .map(|r| r.title.clone())
        else {
            return;
        };
        let url = url.to_owned();
        let confirmation = crate::sheet::Confirmation::new(
            crate::sheet::Kind::Plain,
            tr!("library-rename-bookmark"),
            tr!("library-rename"),
            tr!("library-cancel"),
        )
        .field(tr!("library-rename-bookmark"), title, String::new());
        let this = self.retain();
        crate::sheet::present(Some(window), &confirmation, move |reply| {
            let Some(title) = reply.text() else {
                return;
            };
            this.with_library(|s| s.add_bookmark(&url, title.trim(), now()));
            bookmarks_changed();
        });
    }

    /// Opens Clear Browsing Data with History checked.
    fn open_clear_history(&self) {
        let controller = crate::window::all_controllers()
            .into_iter()
            .find(|c| !c.is_private());
        if let (Some(window), Some(controller)) = (self.ivars().window.get(), controller) {
            controller.confirm_clear_browsing_data(window, crate::site_data::Selection::HISTORY);
        }
    }
}

impl LibraryWindow {
    fn new(mtm: MainThreadMarker, kind: Kind) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            kind,
            ..Ivars::default()
        });
        // SAFETY: Initializes the freshly allocated object (ivars already set) with NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn show(&self, space: &SpaceId) {
        *self.ivars().space.borrow_mut() = Some(space.clone());
        let window = if let Some(window) = self.ivars().window.get() {
            window
        } else {
            let Some(window) = self.make_window() else {
                eprintln!("noctis: could not make the library window");
                return;
            };
            self.ivars().window.get_or_init(|| window)
        };
        self.refresh_title();
        self.ivars().shown.set(self.ivars().shown.get() + 1);
        self.reload();
        window.makeKeyAndOrderFront(None);
    }

    /// Open, not minimized and at least partly visible.
    fn is_on_screen(&self) -> bool {
        self.ivars().window.get().is_some_and(|w| {
            w.isVisible() && w.occlusionState().contains(NSWindowOcclusionState::Visible)
        })
    }

    fn with_library<R>(&self, f: impl FnOnce(&Storage) -> R) -> Option<R> {
        let space = self.ivars().space.borrow().clone()?;
        with_space_storage(&space, f)
    }

    fn refresh_title(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        // Named after the profile, whose spaces share its history and bookmarks, when there are
        // several.
        let profile = self
            .ivars()
            .space
            .borrow()
            .as_ref()
            .and_then(crate::space::profile_of)
            .filter(|_| crate::space::has_several_profiles())
            .map(|profile| crate::space::profile_name(&profile));
        let title = match (self.ivars().kind, profile) {
            (Kind::History, Some(profile)) => tr!("library-history-in-profile", profile = profile),
            (Kind::Bookmarks, Some(profile)) => {
                tr!("library-bookmarks-in-profile", profile = profile)
            }
            (Kind::History, None) => tr!("library-history"),
            (Kind::Bookmarks, None) => tr!("library-bookmarks"),
        };
        window.setTitle(&NSString::from_str(&title));
    }

    /// Reloads after a change made elsewhere (a visit, a deletion), keeping the loaded rows; the
    /// list keeps its selection and scroll position by itself.
    fn reload_in_place(&self) {
        let loaded = self.ivars().rows.borrow().len();
        self.load_rows(loaded);
    }

    /// Reloads for a new search, period or grouping: back to the top.
    fn reload(&self) {
        self.ivars()
            .generation
            .set(self.ivars().generation.get() + 1);
        self.load_rows(0);
    }

    /// Loads the rows; history loads at least `at_least` entries (whole pages).
    fn load_rows(&self, at_least: usize) {
        if self.ivars().swift.get().is_none() {
            return;
        }
        let query = self.search_query();
        let query = query.as_str();
        self.ivars().complete.set(false);
        self.ivars().stale.set(false);
        let rows = match self.ivars().kind {
            Kind::History if self.ivars().grouped.get() => {
                let entries = self.history_rows(query, usize::MAX, 0);
                self.ivars().complete.set(true);
                group_by_site(entries)
            }
            Kind::History => {
                let limit = at_least.div_ceil(HISTORY_PAGE).max(1) * HISTORY_PAGE;
                let entries = self.history_rows(query, limit, 0);
                self.ivars().complete.set(entries.len() < limit);
                entries
            }
            Kind::Bookmarks => self
                .with_library(|s| s.bookmarks(query))
                .and_then(Result::ok)
                .unwrap_or_default()
                .into_iter()
                .map(|bookmark| Row {
                    url: bookmark.url,
                    title: bookmark.title,
                    time: bookmark.created,
                    group: None,
                })
                .collect(),
        };
        *self.ivars().rows.borrow_mut() = rows;
        self.update_swift();
    }

    fn search_query(&self) -> String {
        self.ivars().query.borrow().trim().to_owned()
    }

    fn history_rows(&self, query: &str, limit: usize, offset: usize) -> Vec<Row> {
        let (since, until) = self.ivars().period.get().range();
        self.with_library(|s| s.history_page(query, since, until, limit, offset))
            .and_then(Result::ok)
            .unwrap_or_default()
            .into_iter()
            .map(|entry| Row {
                url: entry.url,
                title: entry.title,
                time: entry.last_visit,
                group: None,
            })
            .collect()
    }

    /// Asks, then deletes every history entry for `site`.
    fn confirm_delete_site(&self, site: String) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let this = self.retain();
        let confirmation = delete_site_confirmation(&site);
        crate::sheet::present(Some(window), &confirmation, move |reply| {
            if !reply.confirmed {
                return;
            }
            if let Some(Err(error)) =
                this.with_library(|s| s.delete_history_where(|url| is_on_site(url, &site)))
            {
                eprintln!("noctis: could not delete history: {error}");
            }
            this.reload();
        });
    }
}

/// Opens `urls` in new tabs of the front window and brings it forward.
fn open_urls(urls: Vec<String>) {
    let urls: Vec<String> = urls.into_iter().filter(|url| !url.is_empty()).collect();
    if urls.is_empty() {
        return;
    }
    if let Some(app) = crate::window::front_controller() {
        for url in urls {
            app.open_in_new_tab(&url);
        }
        if let Some(window) = app.window() {
            window.makeKeyAndOrderFront(None);
        }
    }
}

impl LibraryWindow {
    /// `None` if its screen could not be made.
    fn make_window(&self) -> Option<Retained<NSWindow>> {
        let (title, autosave) = match self.ivars().kind {
            Kind::History => (tr!("library-history"), "noctis.history"),
            Kind::Bookmarks => (tr!("library-bookmarks"), "noctis.bookmarks"),
        };
        let window = crate::ui::make_panel_window(
            self.mtm(),
            NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable,
            &title,
        );
        window.setMinSize(NSSize::new(360.0, 240.0));
        window.center();
        autosave_frame(&window, autosave);
        if !self.build_swift(&window) {
            return None;
        }
        self.observe_occlusion(&window);
        Some(window)
    }

    /// Reloads a list that went stale while the window was minimized or covered.
    fn observe_occlusion(&self, window: &NSWindow) {
        // SAFETY: The library window object lives until exit, so the observer never dangles;
        // windowOcclusionChanged: takes the notification.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                self,
                sel!(windowOcclusionChanged:),
                Some(NSWindowDidChangeOcclusionStateNotification),
                Some(window),
            );
        }
    }
}

/// Midnight of the day `days` from today, in Unix seconds.
/// The locale for formatting dates and numbers: the UI language with the user's region.
pub(crate) fn ui_locale() -> Retained<NSLocale> {
    let language = crate::i18n::language();
    let identifier = match NSLocale::currentLocale().regionCode() {
        Some(region) => format!("{language}_{region}"),
        None => language.to_owned(),
    };
    NSLocale::localeWithLocaleIdentifier(&NSString::from_str(&identifier))
}

pub(crate) fn start_of_day(days: i64) -> i64 {
    let calendar = NSCalendar::currentCalendar();
    let today = calendar.startOfDayForDate(&NSDate::now());
    #[expect(
        clippy::cast_possible_truncation,
        reason = "midnight has no fractional seconds"
    )]
    let today = today.timeIntervalSince1970() as i64;
    today + days * 24 * 60 * 60
}

pub(crate) fn index_set_to_vec(set: &NSIndexSet) -> Vec<usize> {
    let mut indexes = Vec::new();
    let mut index = set.firstIndex();
    // The end marker is NSNotFound (NSIntegerMax, not usize::MAX).
    while index != objc2_foundation::NSNotFound.cast_unsigned() {
        indexes.push(index);
        index = set.indexGreaterThanIndex(index);
    }
    indexes
}

/// Saves the window's frame under `name`; AppKit writes it to the app's defaults itself, which a
/// temporary profile leaves alone.
fn autosave_frame(window: &NSWindow, name: &str) {
    if !crate::profile::is_temporary() {
        window.setFrameAutosaveName(&NSString::from_str(name));
    }
}

/// Deleting every history entry of `site`.
fn delete_site_confirmation(site: &str) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("library-delete-site-title", site = site),
        tr!("library-delete-site"),
        tr!("library-cancel"),
    )
    .message(tr!("library-delete-site-message"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn deleting_a_sites_history_names_the_site() {
        let c = super::delete_site_confirmation("example.org");
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert!(c.title.contains("example.org"), "{}", c.title);
    }
}
