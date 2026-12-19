// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! History and bookmark storage (noctis-storage) and their list windows.
//!
//! Stored per space in ~/Library/Application Support/noctis/: Personal uses library.sqlite3,
//! other spaces library-<ID>.sqlite3. With NOCTIS_TEMPORARY_PROFILE the data lives in memory only.

use crate::cocoa::{TargetAction, button, menu_item};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use block2::RcBlock;
use noctis_storage::Storage;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertStyle, NSAutoresizingMaskOptions, NSBezelStyle, NSColor,
    NSControlTextEditingDelegate, NSFont, NSLineBreakMode, NSMenu, NSModalResponse, NSPasteboard,
    NSPasteboardTypeString, NSPopUpButton, NSScrollView, NSSearchField, NSTableColumn, NSTableView,
    NSTableViewDataSource, NSTableViewDelegate, NSTableViewStyle, NSTextField,
    NSUserInterfaceItemIdentification, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{
    NSCalendar, NSDate, NSDateFormatter, NSDateFormatterStyle, NSIndexSet, NSInteger, NSLocale,
    NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

const WINDOW_WIDTH: f64 = 680.0;
const WINDOW_HEIGHT: f64 = 460.0;
const MARGIN: f64 = 12.0;
const SEARCH_HEIGHT: f64 = 24.0;
const BOTTOM_BAR_HEIGHT: f64 = 44.0;
/// Maximum history rows shown in the list.
const HISTORY_LIMIT: usize = 2000;

const COLUMN_TITLE: &str = "title";
const COLUMN_URL: &str = "url";
const COLUMN_TIME: &str = "time";

thread_local! {
    static STORAGE: RefCell<HashMap<String, Option<Storage>>> = RefCell::new(HashMap::new());
    static HISTORY_WINDOW: OnceCell<Retained<LibraryWindow>> = const { OnceCell::new() };
    static BOOKMARKS_WINDOW: OnceCell<Retained<LibraryWindow>> = const { OnceCell::new() };
}

/// `None` means in-memory.
fn path(space: &str) -> Option<PathBuf> {
    if crate::profile::is_temporary() {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    let name = if space == crate::space::PERSONAL_ID {
        "library.sqlite3".to_owned()
    } else {
        format!("library-{space}.sqlite3")
    };
    Some(
        PathBuf::from(home)
            .join("Library/Application Support/noctis")
            .join(name),
    )
}

pub fn with_storage<R>(space: &str, f: impl FnOnce(&Storage) -> R) -> Option<R> {
    STORAGE.with(|cell| {
        cell.borrow_mut()
            .entry(space.to_owned())
            .or_insert_with(|| match Storage::open(path(space).as_deref()) {
                Ok(storage) => Some(storage),
                Err(error) => {
                    eprintln!("noctis: could not open history: {error}");
                    None
                }
            })
            .as_ref()
            .map(f)
    })
}

pub fn remove_space(space: &str) {
    STORAGE.with(|cell| cell.borrow_mut().remove(space));
    if let Some(path) = path(space) {
        // Also remove SQLite's WAL and shared-memory files.
        for suffix in ["", "-wal", "-shm"] {
            let mut file = path.clone().into_os_string();
            file.push(suffix);
            let _ = std::fs::remove_file(file);
        }
    }
    for cell in [&HISTORY_WINDOW, &BOOKMARKS_WINDOW] {
        if let Some(window) = cell.with(|cell| cell.get().cloned())
            && *window.ivars().space.borrow() == space
            && let Some(panel) = window.ivars().window.get()
        {
            panel.close();
        }
    }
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

pub fn record_visit(space: &str, url: &str, title: &str) {
    if !is_recordable(url) {
        return;
    }
    with_storage(space, |s| {
        if let Err(error) = s.record_visit(url, title, now()) {
            eprintln!("noctis: could not save history: {error}");
        }
    });
    refresh_history_window();
}

/// Records the title learned after the page loads.
pub fn update_title(space: &str, url: &str, title: &str) {
    if !is_recordable(url) {
        return;
    }
    with_storage(space, |s| {
        if let Err(error) = s.update_title(url, title) {
            eprintln!("noctis: could not save history: {error}");
        }
    });
    refresh_history_window();
}

pub fn show_history(mtm: MainThreadMarker, space: &str) {
    let window = HISTORY_WINDOW.with(|cell| {
        cell.get_or_init(|| LibraryWindow::new(mtm, Kind::History))
            .clone()
    });
    window.show(space);
}

pub fn show_bookmarks(mtm: MainThreadMarker, space: &str) {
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

fn refresh_history_window() {
    if let Some(window) = HISTORY_WINDOW.with(|cell| cell.get().cloned()) {
        window.reload();
    }
}

fn bookmarks_changed() {
    if let Some(window) = BOOKMARKS_WINDOW.with(|cell| cell.get().cloned()) {
        window.reload();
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

pub fn is_bookmarked(space: &str, url: &str) -> bool {
    with_storage(space, |s| s.is_bookmarked(url))
        .and_then(Result::ok)
        .unwrap_or(false)
}

pub fn toggle_bookmark(space: &str, url: &str, title: &str) {
    if !is_bookmarkable(url) {
        return;
    }
    let result = with_storage(space, |s| -> Result<(), noctis_storage::Error> {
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
pub fn bookmarks(space: &str) -> Vec<noctis_storage::Bookmark> {
    with_storage(space, |s| s.bookmarks(""))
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
}

#[derive(Default)]
pub struct Ivars {
    kind: Kind,
    space: RefCell<String>,
    window: OnceCell<Retained<NSWindow>>,
    table: OnceCell<Retained<NSTableView>>,
    search: OnceCell<Retained<NSSearchField>>,
    rows: RefCell<Vec<Row>>,
    date_formatter: OnceCell<Retained<NSDateFormatter>>,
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
            let kind = self.ivars().kind;
            self.with_library(|s| {
                for url in &urls {
                    let _ = match kind {
                        Kind::History => s.delete_history(url),
                        Kind::Bookmarks => s.remove_bookmark(url),
                    };
                }
            });
            match kind {
                Kind::History => self.reload(),
                Kind::Bookmarks => bookmarks_changed(),
            }
        }

        #[unsafe(method(renameRow:))]
        fn rename_row(&self, _sender: Option<&AnyObject>) {
            let (Some(window), Some(&index)) =
                (self.ivars().window.get(), self.target_rows().first())
            else {
                return;
            };
            let Some((url, title)) = self
                .ivars()
                .rows
                .borrow()
                .get(index)
                .map(|r| (r.url.clone(), r.title.clone()))
            else {
                return;
            };
            let mtm = self.mtm();
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(&tr!("library-rename-bookmark")));
            let field = NSTextField::textFieldWithString(&NSString::from_str(&title), mtm);
            field.setFrameSize(NSSize::new(280.0, 22.0));
            alert.setAccessoryView(Some(&field));
            alert.addButtonWithTitle(&NSString::from_str(&tr!("library-rename")));
            alert
                .addButtonWithTitle(&NSString::from_str(&tr!("library-cancel")))
                .setKeyEquivalent(&NSString::from_str("\u{1b}"));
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

        #[unsafe(method(clearHistory:))]
        fn clear_history(&self, _sender: Option<&AnyObject>) {
            let Some(window) = self.ivars().window.get() else {
                return;
            };
            let mtm = self.mtm();
            let alert = NSAlert::new(mtm);
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.setMessageText(&NSString::from_str(&tr!("library-clear-history-title")));
            alert.setInformativeText(&NSString::from_str(&tr!(
                "library-clear-history-message"
            )));
            let periods = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(200.0, 26.0)),
                false,
            );
            for title in [
                tr!("library-clear-last-hour"),
                tr!("library-clear-today"),
                tr!("library-clear-today-yesterday"),
                tr!("library-clear-all"),
            ] {
                periods.addItemWithTitle(&NSString::from_str(&title));
            }
            periods.selectItemAtIndex(1);
            alert.setAccessoryView(Some(&periods));
            let clear = alert.addButtonWithTitle(&NSString::from_str(&tr!("library-clear")));
            let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("library-cancel")));
            let escape = crate::ui::cancel_by_default(&alert, &clear, &cancel);
            let this = self.retain();
            let handler = RcBlock::new(move |response: NSModalResponse| {
                let _ = &escape;
                // 1000 is NSAlertFirstButtonReturn (the Clear button).
                if response != 1000 {
                    return;
                }
                let since = match periods.indexOfSelectedItem() {
                    0 => Some(now() - 60 * 60),
                    1 => Some(start_of_day(0)),
                    2 => Some(start_of_day(-1)),
                    _ => None,
                };
                this.with_library(|s| {
                    if let Err(error) = s.clear_history(since) {
                        eprintln!("noctis: could not clear history: {error}");
                    }
                });
                this.reload();
            });
            alert.beginSheetModalForWindow_completionHandler(window, Some(&handler));
        }
    }
);

impl LibraryWindow {
    fn cell_view(
        &self,
        table_view: &NSTableView,
        column: Option<&NSTableColumn>,
        row: NSInteger,
    ) -> Option<Retained<NSView>> {
        let column = column?;
        let identifier = column.identifier();
        let rows = self.ivars().rows.borrow();
        let row = rows.get(usize::try_from(row).ok()?)?;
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
                    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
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

    fn show(&self, space: &str) {
        space.clone_into(&mut self.ivars().space.borrow_mut());
        let window = self.ivars().window.get_or_init(|| self.make_window());
        self.refresh_title();
        self.reload();
        window.makeKeyAndOrderFront(None);
        if let Some(search) = self.ivars().search.get() {
            window.makeFirstResponder(Some(search));
        }
    }

    fn with_library<R>(&self, f: impl FnOnce(&Storage) -> R) -> Option<R> {
        with_storage(&self.ivars().space.borrow(), f)
    }

    fn refresh_title(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let space = crate::space::get(&self.ivars().space.borrow());
        let title = match (self.ivars().kind, space) {
            (Kind::History, Some(space)) => tr!("library-history-in-space", space = space.name),
            (Kind::Bookmarks, Some(space)) => {
                tr!("library-bookmarks-in-space", space = space.name)
            }
            (Kind::History, None) => tr!("library-history"),
            (Kind::Bookmarks, None) => tr!("library-bookmarks"),
        };
        window.setTitle(&NSString::from_str(&title));
    }

    fn reload(&self) {
        let Some(table) = self.ivars().table.get() else {
            return;
        };
        let query = self
            .ivars()
            .search
            .get()
            .map_or_default(|s| s.stringValue().to_string());
        let query = query.trim();
        let rows = match self.ivars().kind {
            Kind::History => self
                .with_library(|s| s.history(query, HISTORY_LIMIT))
                .and_then(Result::ok)
                .unwrap_or_default()
                .into_iter()
                .map(|entry| Row {
                    url: entry.url,
                    title: entry.title,
                    time: entry.last_visit,
                })
                .collect(),
            Kind::Bookmarks => self
                .with_library(|s| s.bookmarks(query))
                .and_then(Result::ok)
                .unwrap_or_default()
                .into_iter()
                .map(|bookmark| Row {
                    url: bookmark.url,
                    title: bookmark.title,
                    time: bookmark.created,
                })
                .collect(),
        };
        *self.ivars().rows.borrow_mut() = rows;
        table.reloadData();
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
        table.setAutosaveName(Some(&NSString::from_str(&format!("{autosave}.table"))));
        table.setAutosaveTableColumns(true);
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
        window.setFrameAutosaveName(&NSString::from_str(autosave));
        let content = window.contentView().expect("window has a content view");
        let size = content.bounds().size;

        let search = NSSearchField::initWithFrame(
            NSSearchField::alloc(mtm),
            NSRect::new(
                NSPoint::new(MARGIN, size.height - MARGIN - SEARCH_HEIGHT),
                NSSize::new(size.width - MARGIN * 2.0, SEARCH_HEIGHT),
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

    fn make_context_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let items: Vec<(String, Sel)> = match self.ivars().kind {
            Kind::History => vec![
                (tr!("library-open-in-new-tab"), sel!(openInNewTab:)),
                (tr!("library-copy-url"), sel!(copyURL:)),
                (tr!("library-delete-from-history"), sel!(deleteRows:)),
            ],
            Kind::Bookmarks => vec![
                (tr!("library-open-in-new-tab"), sel!(openInNewTab:)),
                (tr!("library-copy-url"), sel!(copyURL:)),
                (tr!("library-rename-row"), sel!(renameRow:)),
                (tr!("library-delete-from-bookmarks"), sel!(deleteRows:)),
            ],
        };
        for (title, action) in items {
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, action);
            menu.addItem(&item);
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

fn start_of_day(days: i64) -> i64 {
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
