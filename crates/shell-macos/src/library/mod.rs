// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! History and bookmark storage (noctis-storage) and their list windows.
//!
//! Stored per profile in `library.sqlite3` in the profile's folder. With NOCTIS_TEMPORARY_PROFILE
//! the data lives in memory only.

mod swift;

use crate::cocoa::{TargetAction, button, menu_item};
use crate::space::{ProfileId, SpaceId};
use crate::ui::tokens::{color, spacing};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use block2::RcBlock;
use noctis_storage::Storage;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAutoresizingMaskOptions, NSBezelStyle, NSButton, NSControlStateValueOn,
    NSControlTextEditingDelegate, NSFont, NSLineBreakMode, NSMenu, NSMenuItem, NSModalResponse,
    NSPasteboard, NSPasteboardTypeString, NSPopUpButton, NSScrollView, NSSearchField,
    NSTableColumn, NSTableView, NSTableViewDataSource, NSTableViewDelegate, NSTableViewStyle,
    NSTextField, NSUserInterfaceItemIdentification, NSView, NSViewBoundsDidChangeNotification,
    NSWindow, NSWindowDidChangeOcclusionStateNotification, NSWindowOcclusionState,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSCalendar, NSDate, NSDateFormatter, NSDateFormatterStyle, NSIndexSet, NSInteger, NSLocale,
    NSMutableIndexSet, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSPoint,
    NSRect, NSSize, NSString,
};

const WINDOW_WIDTH: f64 = 680.0;
const WINDOW_HEIGHT: f64 = 460.0;
const MARGIN: f64 = spacing::MEDIUM;
const SEARCH_HEIGHT: f64 = 24.0;
const BOTTOM_BAR_HEIGHT: f64 = 44.0;
/// History entries loaded at a time; more load when scrolling near the end.
const HISTORY_PAGE: usize = 200;
/// Visits within this many seconds refresh the History window once.
const REFRESH_DELAY: f64 = 0.5;

/// Points from the end of the list at which the next page loads.
const LOAD_MORE_MARGIN: f64 = 400.0;

const PERIOD_POPUP_WIDTH: f64 = 150.0;

/// In the profile's folder.
const LIBRARY_FILE: &str = "library.sqlite3";

const COLUMN_TITLE: &str = "title";
const COLUMN_URL: &str = "url";
const COLUMN_TIME: &str = "time";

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
    const ALL: [Self; 4] = [Self::Today, Self::Yesterday, Self::LastWeek, Self::All];

    fn title(self) -> String {
        match self {
            Self::Today => tr!("library-period-today"),
            Self::Yesterday => tr!("library-period-yesterday"),
            Self::LastWeek => tr!("library-period-week"),
            Self::All => tr!("library-period-all"),
        }
    }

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
    table: OnceCell<Retained<NSTableView>>,
    search: OnceCell<Retained<NSSearchField>>,
    rows: RefCell<Vec<Row>>,
    date_formatter: OnceCell<Retained<NSDateFormatter>>,
    period: Cell<Period>,
    grouped: Cell<bool>,
    /// All history for the current search and period is loaded.
    complete: Cell<bool>,
    /// The library changed since the list was last loaded.
    stale: Cell<bool>,
    /// A reload after a change is scheduled.
    refresh_pending: Cell<bool>,
    /// The Swift screen, which then fills the window instead of the AppKit views.
    swift: OnceCell<crate::swift_ui::SwiftView>,
    /// The Swift screen's search.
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

    unsafe impl NSTableViewDataSource for LibraryWindow {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table_view: &NSTableView) -> NSInteger {
            self.ivars().rows.borrow().len().cast_signed()
        }
    }

    unsafe impl NSControlTextEditingDelegate for LibraryWindow {}

    unsafe impl NSTableViewDelegate for LibraryWindow {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for_cell(
            &self,
            table_view: &NSTableView,
            column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            self.cell_view(table_view, column, row)
        }

        #[unsafe(method(tableView:isGroupRow:))]
        fn is_group_row(&self, _table_view: &NSTableView, row: NSInteger) -> bool {
            usize::try_from(row)
                .ok()
                .and_then(|row| self.ivars().rows.borrow().get(row).map(|r| r.group.is_some()))
                .unwrap_or(false)
        }
    }

    impl LibraryWindow {
        #[unsafe(method(openClickedRow:))]
        fn open_clicked_row(&self, _sender: Option<&AnyObject>) {
            let Some(table) = self.ivars().table.get() else {
                return;
            };
            if let Ok(row) = usize::try_from(table.clickedRow()) {
                self.open_rows(&[row]);
            }
        }

        #[unsafe(method(searchChanged:))]
        fn search_changed(&self, _sender: Option<&AnyObject>) {
            self.reload();
        }

        #[unsafe(method(periodChanged:))]
        fn period_changed(&self, sender: &NSPopUpButton) {
            let period = usize::try_from(sender.indexOfSelectedItem())
                .ok()
                .and_then(|i| Period::ALL.get(i).copied())
                .unwrap_or_default();
            self.ivars().period.set(period);
            self.reload();
        }

        #[unsafe(method(groupBySiteChanged:))]
        fn group_by_site_changed(&self, sender: &NSButton) {
            self.ivars().grouped.set(sender.state() == NSControlStateValueOn);
            self.reload();
        }

        #[unsafe(method(windowOcclusionChanged:))]
        fn window_occlusion_changed(&self, _notification: &NSNotification) {
            if self.ivars().stale.get() && self.is_on_screen() {
                self.reload_in_place();
            }
        }

        /// The list scrolled: loads the next page when near the end.
        #[unsafe(method(listScrolled:))]
        fn list_scrolled(&self, _notification: &NSNotification) {
            self.load_more_if_needed();
        }

        #[unsafe(method(deleteSiteHistory:))]
        fn delete_site_history(&self, _sender: Option<&AnyObject>) {
            self.confirm_delete_site_history();
        }

        #[unsafe(method(openInNewTab:))]
        fn open_in_new_tab(&self, _sender: Option<&AnyObject>) {
            let rows = self.target_rows();
            self.open_rows(&rows);
        }

        #[unsafe(method(copyURL:))]
        fn copy_url(&self, _sender: Option<&AnyObject>) {
            let urls: Vec<String> = {
                let rows = self.ivars().rows.borrow();
                self.target_rows()
                    .into_iter()
                    .filter_map(|i| rows.get(i).map(|r| r.url.clone()))
                    .filter(|url| !url.is_empty())
                    .collect()
            };
            if urls.is_empty() {
                return;
            }
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            // SAFETY: Reads an AppKit-defined constant.
            pasteboard.setString_forType(&NSString::from_str(&urls.join("\n")), unsafe {
                NSPasteboardTypeString
            });
        }

        #[unsafe(method(deleteRows:))]
        fn delete_rows(&self, _sender: Option<&AnyObject>) {
            let urls: Vec<String> = {
                let rows = self.ivars().rows.borrow();
                self.target_rows()
                    .into_iter()
                    .filter_map(|i| rows.get(i).map(|r| r.url.clone()))
                    .collect()
            };
            self.delete_urls(&urls);
        }

        #[unsafe(method(renameRow:))]
        fn rename_row(&self, _sender: Option<&AnyObject>) {
            let url = self
                .target_rows()
                .first()
                .and_then(|&index| self.ivars().rows.borrow().get(index).map(|r| r.url.clone()));
            if let Some(url) = url {
                self.rename(&url);
            }
        }

        /// Opens Clear Browsing Data with History checked.
        #[unsafe(method(clearHistory:))]
        fn clear_history(&self, _sender: Option<&AnyObject>) {
            self.open_clear_history();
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
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr!("library-rename-bookmark")));
        let field = NSTextField::textFieldWithString(&NSString::from_str(&title), mtm);
        field.setFrameSize(NSSize::new(280.0, 22.0));
        alert.setAccessoryView(Some(&field));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("library-rename")));
        crate::ui::add_cancel_button(&alert, &tr!("library-cancel"));
        alert.window().setInitialFirstResponder(Some(&field));
        let this = self.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response != 1000 {
                return;
            }
            let title = field.stringValue().to_string();
            this.with_library(|s| s.add_bookmark(&url, title.trim(), now()));
            bookmarks_changed();
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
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
    fn cell_view(
        &self,
        table_view: &NSTableView,
        column: Option<&NSTableColumn>,
        row: NSInteger,
    ) -> Option<Retained<NSView>> {
        let rows = self.ivars().rows.borrow();
        let row = rows.get(usize::try_from(row).ok()?)?;
        if let Some(count) = row.group {
            let label = NSTextField::labelWithString(
                &NSString::from_str(&tr!(
                    "library-site-group",
                    site = row.title.clone(),
                    count = count
                )),
                self.mtm(),
            );
            label.setFont(Some(
                &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
            ));
            return Some(Retained::into_super(Retained::into_super(label)));
        }
        let column = column?;
        let identifier = column.identifier();
        let text = match identifier.to_string().as_str() {
            COLUMN_TITLE if row.title.is_empty() => row.url.clone(),
            COLUMN_TITLE => row.title.clone(),
            COLUMN_URL => row.url.clone(),
            COLUMN_TIME => self.format_time(row.time),
            _ => return None,
        };
        // SAFETY: Dequeues a reusable cell view by identifier, with no owner.
        let label = unsafe { table_view.makeViewWithIdentifier_owner(&identifier, None) }
            .and_then(|view| view.downcast::<NSTextField>().ok())
            .unwrap_or_else(|| {
                let label = NSTextField::labelWithString(&NSString::new(), self.mtm());
                label.setIdentifier(Some(&identifier));
                label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                if identifier.to_string() != COLUMN_TITLE {
                    label.setTextColor(Some(&color::secondary_text()));
                }
                label
            });
        label.setStringValue(&NSString::from_str(&text));
        Some(Retained::into_super(Retained::into_super(label)))
    }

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
        let window = self.ivars().window.get_or_init(|| self.make_window());
        self.refresh_title();
        self.ivars().shown.set(self.ivars().shown.get() + 1);
        self.reload();
        window.makeKeyAndOrderFront(None);
        if let Some(search) = self.ivars().search.get() {
            window.makeFirstResponder(Some(search));
        }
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

    /// Reloads after a change made elsewhere (a visit, a deletion), keeping the loaded rows, the
    /// selection and the scroll position.
    fn reload_in_place(&self) {
        // The Swift list keeps its selection and scroll position by itself.
        if self.ivars().swift.get().is_some() {
            let loaded = self.ivars().rows.borrow().len();
            self.load_rows(loaded);
            return;
        }
        let Some(table) = self.ivars().table.get() else {
            return;
        };
        let selected: Vec<String> = {
            let rows = self.ivars().rows.borrow();
            let indexes = table.selectedRowIndexes();
            rows.iter()
                .enumerate()
                .filter(|(index, _)| indexes.containsIndex(*index))
                .map(|(_, row)| row.url.clone())
                .collect()
        };
        let loaded = self.ivars().rows.borrow().len();
        let origin = table.visibleRect().origin;
        self.load_rows(loaded);
        let indexes = NSMutableIndexSet::new();
        for (index, row) in self.ivars().rows.borrow().iter().enumerate() {
            if selected.contains(&row.url) {
                indexes.addIndex(index);
            }
        }
        table.selectRowIndexes_byExtendingSelection(&indexes, false);
        table.scrollPoint(origin);
    }

    /// Reloads for a new search, period or grouping: back to the top.
    fn reload(&self) {
        self.ivars()
            .generation
            .set(self.ivars().generation.get() + 1);
        self.load_rows(0);
        if let Some(table) = self.ivars().table.get() {
            table.scrollRowToVisible(0);
        }
    }

    /// Loads the rows; history loads at least `at_least` entries (whole pages).
    fn load_rows(&self, at_least: usize) {
        if self.ivars().table.get().is_none() && self.ivars().swift.get().is_none() {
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
        if let Some(table) = self.ivars().table.get() {
            table.reloadData();
        }
        self.update_swift();
    }

    fn search_query(&self) -> String {
        if self.ivars().swift.get().is_some() {
            return self.ivars().query.borrow().trim().to_owned();
        }
        self.ivars()
            .search
            .get()
            .map_or_default(|s| s.stringValue().to_string().trim().to_owned())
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

    /// Appends the next page of history once the list is scrolled near its end.
    fn load_more_if_needed(&self) {
        let Some(table) = self.ivars().table.get() else {
            return;
        };
        if self.ivars().kind != Kind::History || self.ivars().complete.get() {
            return;
        }
        let visible = table.visibleRect();
        if visible.origin.y + visible.size.height < table.frame().size.height - LOAD_MORE_MARGIN {
            return;
        }
        let offset = self.ivars().rows.borrow().len();
        let more = self.history_rows(&self.search_query(), HISTORY_PAGE, offset);
        self.ivars().complete.set(more.len() < HISTORY_PAGE);
        if more.is_empty() {
            return;
        }
        let first = self.ivars().rows.borrow().len();
        self.ivars().rows.borrow_mut().extend(more);
        let count = self.ivars().rows.borrow().len() - first;
        table.insertRowsAtIndexes_withAnimation(
            &NSIndexSet::indexSetWithIndexesInRange(objc2_foundation::NSRange::new(first, count)),
            objc2_app_kit::NSTableViewAnimationOptions::empty(),
        );
    }

    /// The site of the clicked row (or else the selected one): a heading or a page.
    fn clicked_site(&self) -> Option<String> {
        let table = self.ivars().table.get()?;
        let row = usize::try_from(table.clickedRow())
            .or_else(|_| usize::try_from(table.selectedRow()))
            .ok()?;
        let rows = self.ivars().rows.borrow();
        let row = rows.get(row)?;
        if row.group.is_some() {
            Some(row.title.clone())
        } else {
            site_of(&row.url)
        }
    }

    /// Asks, then deletes every history entry for the clicked row's site.
    fn confirm_delete_site_history(&self) {
        if let Some(site) = self.clicked_site() {
            self.confirm_delete_site(site);
        }
    }

    /// Asks, then deletes every history entry for `site`.
    fn confirm_delete_site(&self, site: String) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(objc2_app_kit::NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&tr!(
            "library-delete-site-title",
            site = site.clone()
        )));
        alert.setInformativeText(&NSString::from_str(&tr!("library-delete-site-message")));
        let delete = alert.addButtonWithTitle(&NSString::from_str(&tr!("library-delete-site")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("library-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &delete, &cancel);
        let this = self.retain();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            let _ = &escape;
            if response != objc2_app_kit::NSAlertFirstButtonReturn {
                return;
            }
            if let Some(Err(error)) =
                this.with_library(|s| s.delete_history_where(|url| is_on_site(url, &site)))
            {
                eprintln!("noctis: could not delete history: {error}");
            }
            this.reload();
        });
        alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
    }

    /// The clicked row, or all selected rows if the clicked row is selected.
    fn target_rows(&self) -> Vec<usize> {
        let Some(table) = self.ivars().table.get() else {
            return Vec::new();
        };
        let clicked = table.clickedRow();
        let selected = table.selectedRowIndexes();
        match usize::try_from(clicked) {
            Ok(clicked) if !selected.containsIndex(clicked) => vec![clicked],
            _ => index_set_to_vec(&selected),
        }
    }

    fn open_rows(&self, rows: &[usize]) {
        let urls: Vec<String> = {
            let all = self.ivars().rows.borrow();
            rows.iter()
                .filter_map(|&i| all.get(i).map(|r| r.url.clone()))
                .collect()
        };
        open_urls(urls);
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
    fn format_time(&self, time: i64) -> String {
        let formatter = self.ivars().date_formatter.get_or_init(|| {
            let formatter = NSDateFormatter::new();
            formatter.setDateStyle(NSDateFormatterStyle::MediumStyle);
            formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
            formatter.setDoesRelativeDateFormatting(true);
            formatter.setLocale(Some(&ui_locale()));
            formatter
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "Unix seconds are exactly representable in f64"
        )]
        let date = NSDate::dateWithTimeIntervalSince1970(time as f64);
        formatter.stringFromDate(&date).to_string()
    }

    /// Column widths and order are saved under the `autosave` name.
    fn make_table(&self, autosave: &str) -> Retained<NSTableView> {
        let mtm = self.mtm();
        let table = NSTableView::initWithFrame(NSTableView::alloc(mtm), NSRect::ZERO);
        table.setStyle(NSTableViewStyle::FullWidth);
        table.setUsesAlternatingRowBackgroundColors(true);
        table.setAllowsMultipleSelection(true);
        table.setRowHeight(22.0);
        let columns = match self.ivars().kind {
            Kind::History => vec![
                (COLUMN_TITLE, tr!("library-column-title"), 300.0),
                (COLUMN_URL, tr!("library-column-url"), 220.0),
                (COLUMN_TIME, tr!("library-column-time"), 130.0),
            ],
            Kind::Bookmarks => vec![
                (COLUMN_TITLE, tr!("library-column-name"), 300.0),
                (COLUMN_URL, tr!("library-column-url"), 350.0),
            ],
        };
        for (identifier, title, width) in columns {
            let column = NSTableColumn::initWithIdentifier(
                NSTableColumn::alloc(mtm),
                &NSString::from_str(identifier),
            );
            column.setTitle(&NSString::from_str(&title));
            column.setWidth(width);
            column.setMinWidth(60.0);
            table.addTableColumn(&column);
        }
        // AppKit saves these in the app's defaults itself, which a temporary profile leaves alone.
        if !crate::profile::is_temporary() {
            table.setAutosaveName(Some(&NSString::from_str(&format!("{autosave}.table"))));
            table.setAutosaveTableColumns(true);
        }
        // SAFETY: self lives as long as the window; data source, delegate and target are weak references.
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(self)));
            table.setDelegate(Some(ProtocolObject::from_ref(self)));
            table.setTarget(Some(self));
            table.setDoubleAction(Some(sel!(openClickedRow:)));
        }
        // SAFETY: The menu was just created and is valid.
        unsafe { table.setMenu(Some(&self.make_context_menu())) };
        table
    }

    fn make_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let kind = self.ivars().kind;
        let (title, autosave, placeholder) = match kind {
            Kind::History => (
                tr!("library-history"),
                "noctis.history",
                tr!("library-search-history"),
            ),
            Kind::Bookmarks => (
                tr!("library-bookmarks"),
                "noctis.bookmarks",
                tr!("library-search-bookmarks"),
            ),
        };
        let bottom = match kind {
            Kind::History => BOTTOM_BAR_HEIGHT,
            Kind::Bookmarks => 0.0,
        };
        let window = crate::ui::make_panel_window(
            mtm,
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
        self.observe_occlusion(&window);
        if crate::swift_ui::enabled() && self.build_swift(&window) {
            return window;
        }
        let content = window.contentView().expect("window has a content view");
        let size = content.bounds().size;

        // History has the period menu to the right of the search field.
        let period_width = match kind {
            Kind::History => PERIOD_POPUP_WIDTH + MARGIN,
            Kind::Bookmarks => 0.0,
        };
        let search = NSSearchField::initWithFrame(
            NSSearchField::alloc(mtm),
            NSRect::new(
                NSPoint::new(MARGIN, size.height - MARGIN - SEARCH_HEIGHT),
                NSSize::new(size.width - MARGIN * 2.0 - period_width, SEARCH_HEIGHT),
            ),
        );
        search.setPlaceholderString(Some(&NSString::from_str(&placeholder)));
        search.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        search.set_target_action(self, sel!(searchChanged:));
        content.addSubview(&search);

        let table = self.make_table(autosave);

        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, bottom),
                NSSize::new(
                    size.width,
                    size.height - bottom - MARGIN * 2.0 - SEARCH_HEIGHT,
                ),
            ),
        );
        scroll.setHasVerticalScroller(true);
        scroll.setDocumentView(Some(&table));
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(&scroll);

        let _ = self.ivars().table.set(table);
        let _ = self.ivars().search.set(search);
        if kind != Kind::History {
            return window;
        }
        self.add_history_controls(&content, &scroll);

        let clear = button(
            mtm,
            &tr!("library-clear-history"),
            self,
            sel!(clearHistory:),
        );
        clear.setBezelStyle(NSBezelStyle::Push);
        clear.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        clear.sizeToFit();
        let button_size = clear.frame().size;
        clear.setFrameOrigin(NSPoint::new(
            size.width - MARGIN - button_size.width,
            (BOTTOM_BAR_HEIGHT - button_size.height) / 2.0,
        ));
        clear.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&clear);
        window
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

    /// The period menu, Group by Site and loading more history while scrolling.
    fn add_history_controls(&self, content: &NSView, scroll: &NSScrollView) {
        let mtm = self.mtm();
        let size = content.bounds().size;
        let titles: Vec<String> = Period::ALL.iter().map(|p| p.title()).collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|t| (t.as_str(), 0)).collect();
        let selected = Period::ALL
            .iter()
            .position(|p| *p == self.ivars().period.get())
            .unwrap_or_default();
        let popup = crate::ui::form::popup(
            mtm,
            &items,
            selected,
            self,
            sel!(periodChanged:),
            PERIOD_POPUP_WIDTH,
        );
        popup.setFrame(NSRect::new(
            NSPoint::new(
                size.width - MARGIN - PERIOD_POPUP_WIDTH,
                size.height - MARGIN - SEARCH_HEIGHT,
            ),
            NSSize::new(PERIOD_POPUP_WIDTH, SEARCH_HEIGHT),
        ));
        popup.setTranslatesAutoresizingMaskIntoConstraints(true);
        popup.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        content.addSubview(&popup);

        // SAFETY: The target is the library window object, which lives until exit; the action
        // takes the sender.
        let group = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(&tr!("library-group-by-site")),
                Some(self),
                Some(sel!(groupBySiteChanged:)),
                mtm,
            )
        };
        group.sizeToFit();
        let group_size = group.frame().size;
        group.setFrameOrigin(NSPoint::new(
            MARGIN,
            (BOTTOM_BAR_HEIGHT - group_size.height) / 2.0,
        ));
        group.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMaxYMargin);
        content.addSubview(&group);

        let clip = scroll.contentView();
        clip.setPostsBoundsChangedNotifications(true);
        // SAFETY: The library window object lives until exit, so the observer never dangles;
        // listScrolled: takes the notification.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                self,
                sel!(listScrolled:),
                Some(NSViewBoundsDidChangeNotification),
                Some(&clip),
            );
        }
    }

    fn make_context_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let open = vec![
            (tr!("library-open-in-new-tab"), sel!(openInNewTab:)),
            (tr!("library-copy-url"), sel!(copyURL:)),
        ];
        let groups: Vec<Vec<(String, Sel)>> = match self.ivars().kind {
            Kind::History => vec![
                open,
                vec![
                    (tr!("library-delete-from-history"), sel!(deleteRows:)),
                    (tr!("library-delete-site-history"), sel!(deleteSiteHistory:)),
                ],
            ],
            Kind::Bookmarks => vec![
                open,
                vec![(tr!("library-rename-row"), sel!(renameRow:))],
                vec![(tr!("library-delete-from-bookmarks"), sel!(deleteRows:))],
            ],
        };
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            for (title, action) in group {
                let item = menu_item(mtm, &title, None, "");
                item.set_target_action(self, action);
                menu.addItem(&item);
            }
        }
        menu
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
