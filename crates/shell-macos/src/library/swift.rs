// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The History and Bookmarks windows' content drawn in Swift (`NOCTIS_SWIFT_UI=1`). The window,
//! the storage, paging, grouping and the sheets that ask stay here.

use objc2::{DefinedClass, Message};
use objc2_app_kit::NSWindow;
use objc2_foundation::NSString;

use super::{Kind, LibraryWindow, Period, Row, open_urls};
use crate::swift_ui::contract::{
    Action, HistoryPeriod, LibraryAction, LibraryKind, LibraryRow, LibrarySite, LibrarySnapshot,
};

/// Where each window's column widths and order are kept, as the Swift screen wrote them.
const COLUMNS_HISTORY: &str = "LibraryColumns.history";
const COLUMNS_BOOKMARKS: &str = "LibraryColumns.bookmarks";

impl LibraryWindow {
    /// Fills `window` with the Swift screen; false if it could not be made.
    pub(super) fn build_swift(&self, window: &NSWindow) -> bool {
        let this = self.retain();
        let Some(swift) =
            crate::swift_ui::make_library_view(&self.swift_snapshot(), move |action| {
                this.perform_swift(action);
            })
        else {
            return false;
        };
        window.setContentView(Some(&swift.view));
        let _ = self.ivars().swift.set(swift);
        true
    }

    pub(super) fn update_swift(&self) {
        if let Some(swift) = self.ivars().swift.get() {
            swift.update(&self.swift_snapshot());
        }
    }

    fn swift_snapshot(&self) -> LibrarySnapshot {
        let ivars = self.ivars();
        let rows = ivars.rows.borrow();
        let grouped = ivars.kind == Kind::History && ivars.grouped.get();
        let (rows, sites) = if grouped {
            (Vec::new(), sites(&rows))
        } else {
            (rows.iter().map(library_row).collect(), Vec::new())
        };
        LibrarySnapshot {
            kind: match ivars.kind {
                Kind::History => LibraryKind::History,
                Kind::Bookmarks => LibraryKind::Bookmarks,
            },
            rows,
            sites,
            grouped,
            period: match ivars.period.get() {
                Period::Today => HistoryPeriod::Today,
                Period::Yesterday => HistoryPeriod::Yesterday,
                Period::LastWeek => HistoryPeriod::LastWeek,
                Period::All => HistoryPeriod::All,
            },
            complete: ivars.kind == Kind::Bookmarks || ivars.complete.get(),
            generation: ivars.generation.get(),
            shown: ivars.shown.get(),
            locale: super::ui_locale().localeIdentifier().to_string(),
            columns: crate::defaults::store()
                .stringForKey(&NSString::from_str(self.columns_key()))
                .map(|columns| columns.to_string()),
        }
    }

    fn columns_key(&self) -> &'static str {
        match self.ivars().kind {
            Kind::History => COLUMNS_HISTORY,
            Kind::Bookmarks => COLUMNS_BOOKMARKS,
        }
    }

    fn perform_swift(&self, action: Action) {
        let Action::Library { action } = action else {
            return;
        };
        let ivars = self.ivars();
        match action {
            LibraryAction::Search { query } => {
                *ivars.query.borrow_mut() = query;
                self.reload();
            }
            LibraryAction::SetPeriod { period } => {
                ivars.period.set(match period {
                    HistoryPeriod::Today => Period::Today,
                    HistoryPeriod::Yesterday => Period::Yesterday,
                    HistoryPeriod::LastWeek => Period::LastWeek,
                    HistoryPeriod::All => Period::All,
                });
                self.reload();
            }
            LibraryAction::SetGroupedBySite { on } => {
                ivars.grouped.set(on);
                self.reload();
            }
            LibraryAction::LoadMore { loaded } => self.load_more_after(loaded as usize),
            LibraryAction::Open { urls } => open_urls(urls),
            LibraryAction::Delete { urls } => self.delete_urls(&urls),
            LibraryAction::DeleteSite { site } => self.confirm_delete_site(site),
            LibraryAction::DeleteSiteOfPage { url } => {
                if let Some(site) = super::site_of(&url) {
                    self.confirm_delete_site(site);
                }
            }
            LibraryAction::Rename { url } => self.rename(&url),
            LibraryAction::ClearHistory => self.open_clear_history(),
            LibraryAction::SaveColumns { columns } => {
                // SAFETY: Stores an NSString value.
                unsafe {
                    crate::defaults::store().setObject_forKey(
                        Some(&NSString::from_str(&columns)),
                        &NSString::from_str(self.columns_key()),
                    );
                }
            }
        }
    }

    /// Appends the next page of history once the Swift list shows the last of `loaded` rows,
    /// unless a newer list has replaced them.
    fn load_more_after(&self, loaded: usize) {
        let ivars = self.ivars();
        if ivars.kind != Kind::History
            || ivars.grouped.get()
            || ivars.complete.get()
            || ivars.rows.borrow().len() != loaded
        {
            return;
        }
        let more = self.history_rows(&self.search_query(), super::HISTORY_PAGE, loaded);
        ivars.complete.set(more.len() < super::HISTORY_PAGE);
        ivars.rows.borrow_mut().extend(more);
        self.update_swift();
    }
}

fn library_row(row: &Row) -> LibraryRow {
    LibraryRow {
        url: row.url.clone(),
        title: row.title.clone(),
        time: row.time,
    }
}

/// The rows `group_by_site` made, a heading followed by its pages, as sites.
fn sites(rows: &[Row]) -> Vec<LibrarySite> {
    let mut sites: Vec<LibrarySite> = Vec::new();
    for row in rows {
        if row.group.is_some() {
            sites.push(LibrarySite {
                site: row.title.clone(),
                rows: Vec::new(),
            });
        } else if let Some(site) = sites.last_mut() {
            site.rows.push(library_row(row));
        }
    }
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(url: &str, time: i64) -> Row {
        Row {
            url: url.to_owned(),
            title: String::new(),
            time,
            group: None,
        }
    }

    #[test]
    fn grouped_rows_become_sites_in_order() {
        let grouped = super::super::group_by_site(vec![
            row("https://a.example/1", 3),
            row("https://www.b.example/", 2),
            row("https://a.example/2", 1),
        ]);
        let sites = sites(&grouped);
        let names: Vec<&str> = sites.iter().map(|s| s.site.as_str()).collect();
        assert_eq!(names, ["a.example", "b.example"]);
        let urls: Vec<&str> = sites[0].rows.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(urls, ["https://a.example/1", "https://a.example/2"]);
    }
}
