// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Persistence for history, bookmarks and settings.
//!
//! Stored in a single SQLite file (bundled rusqlite); temporary profiles use an in-memory database.

#![forbid(unsafe_code)]

use std::path::Path;

pub mod data_dir;
pub mod folder_move;
pub mod import;

pub use rusqlite::Error;
use rusqlite::{Connection, OptionalExtension, params};

/// `PRAGMA user_version`. When bumping, add a migration to `migrate`.
const SCHEMA_VERSION: i32 = 1;

pub struct Storage {
    connection: Connection,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    /// UNIX seconds.
    pub last_visit: i64,
    pub visit_count: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// UNIX seconds.
    pub created: i64,
}

/// Address bar suggestion.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub bookmarked: bool,
}

impl Storage {
    /// Opens or creates the database at `path`; `None` uses an in-memory database.
    pub fn open(path: Option<&Path>) -> Result<Self, Error> {
        let connection = match path {
            Some(path) => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                Connection::open(path)?
            }
            None => Connection::open_in_memory()?,
        };
        connection.pragma_update(None, "journal_mode", "WAL")?;
        // Deleted rows are overwritten, so cleared history does not stay in free pages.
        connection.pragma_update(None, "secure_delete", "ON")?;
        let storage = Self { connection };
        storage.migrate()?;
        Ok(storage)
    }

    fn migrate(&self) -> Result<(), Error> {
        let version: i32 = self
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version < 1 {
            self.connection.execute_batch(
                "CREATE TABLE IF NOT EXISTS history (
                     url TEXT PRIMARY KEY NOT NULL,
                     title TEXT NOT NULL DEFAULT '',
                     last_visit INTEGER NOT NULL,
                     visit_count INTEGER NOT NULL DEFAULT 1
                 );
                 CREATE INDEX IF NOT EXISTS history_last_visit ON history (last_visit);
                 CREATE TABLE IF NOT EXISTS bookmarks (
                     url TEXT PRIMARY KEY NOT NULL,
                     title TEXT NOT NULL DEFAULT '',
                     created INTEGER NOT NULL
                 );",
            )?;
        }
        // A database from a newer build keeps its version, so that build does not migrate it again.
        if version < SCHEMA_VERSION {
            self.connection
                .pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        Ok(())
    }

    pub fn record_visit(&self, url: &str, title: &str, time: i64) -> Result<(), Error> {
        self.connection.execute(
            "INSERT INTO history (url, title, last_visit, visit_count) VALUES (?1, ?2, ?3, 1)
             ON CONFLICT (url) DO UPDATE SET
                 title = CASE WHEN excluded.title = '' THEN title ELSE excluded.title END,
                 last_visit = excluded.last_visit,
                 visit_count = visit_count + 1",
            params![url, title, time],
        )?;
        Ok(())
    }

    /// Sets the title learned after loading without incrementing the visit count.
    pub fn update_title(&self, url: &str, title: &str) -> Result<(), Error> {
        if title.is_empty() {
            return Ok(());
        }
        self.connection.execute(
            "UPDATE history SET title = ?2 WHERE url = ?1",
            params![url, title],
        )?;
        self.connection.execute(
            "UPDATE bookmarks SET title = ?2 WHERE url = ?1 AND title = ''",
            params![url, title],
        )?;
        Ok(())
    }

    /// Newest first. A non-empty `query` filters by URL or title.
    pub fn history(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>, Error> {
        self.history_page(query, None, None, limit, 0)
    }

    /// History matching `query` last visited in `since..until` (UNIX seconds; an open end when
    /// `None`), newest first: `limit` entries after skipping `offset`.
    pub fn history_page(
        &self,
        query: &str,
        since: Option<i64>,
        until: Option<i64>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<HistoryEntry>, Error> {
        let mut statement = self.connection.prepare(
            "SELECT url, title, last_visit, visit_count FROM history
             WHERE (?1 = '' OR url LIKE ?2 ESCAPE '\\' OR title LIKE ?2 ESCAPE '\\')
               AND last_visit >= ?3 AND last_visit < ?4
             ORDER BY last_visit DESC LIMIT ?5 OFFSET ?6",
        )?;
        let rows = statement.query_map(
            params![
                query,
                like_pattern(query),
                since.unwrap_or(i64::MIN),
                until.unwrap_or(i64::MAX),
                sql_limit(limit),
                sql_limit(offset)
            ],
            |row| {
                Ok(HistoryEntry {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    last_visit: row.get(2)?,
                    visit_count: row.get(3)?,
                })
            },
        )?;
        rows.collect()
    }

    pub fn delete_history(&self, url: &str) -> Result<(), Error> {
        self.connection
            .execute("DELETE FROM history WHERE url = ?1", params![url])?;
        self.checkpoint();
        Ok(())
    }

    /// Writes the WAL into the database and empties it, so deleted history does not stay in
    /// older frames. A checkpoint blocked by a reader leaves it for the next one.
    fn checkpoint(&self) {
        let _ = self
            .connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    }

    /// Deletes the history entries whose URL `matches`; returns how many.
    pub fn delete_history_where(&self, matches: impl Fn(&str) -> bool) -> Result<usize, Error> {
        let urls: Vec<String> = {
            let mut statement = self.connection.prepare("SELECT url FROM history")?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect::<Result<Vec<String>, _>>()?
        };
        let transaction = self.connection.unchecked_transaction()?;
        let mut deleted = 0;
        for url in urls.iter().filter(|url| matches(url)) {
            deleted += transaction.execute("DELETE FROM history WHERE url = ?1", params![url])?;
        }
        transaction.commit()?;
        self.checkpoint();
        Ok(deleted)
    }

    /// Deletes history since `since` (UNIX seconds); `None` deletes all.
    pub fn clear_history(&self, since: Option<i64>) -> Result<(), Error> {
        self.connection.execute(
            "DELETE FROM history WHERE last_visit >= ?1",
            params![since.unwrap_or(i64::MIN)],
        )?;
        self.checkpoint();
        Ok(())
    }

    /// Adds a bookmark, or updates its title if it exists.
    pub fn add_bookmark(&self, url: &str, title: &str, time: i64) -> Result<(), Error> {
        self.connection.execute(
            "INSERT INTO bookmarks (url, title, created) VALUES (?1, ?2, ?3)
             ON CONFLICT (url) DO UPDATE SET title = excluded.title",
            params![url, title, time],
        )?;
        Ok(())
    }

    /// Merges imported history in one transaction. For an existing URL, keeps the later visit time and
    /// the larger count, so re-importing is idempotent. Returns the number of entries added.
    pub fn import_history(&self, entries: &[HistoryEntry]) -> Result<usize, Error> {
        let transaction = self.connection.unchecked_transaction()?;
        let count = || {
            transaction.query_row("SELECT COUNT(*) FROM history", [], |row| {
                row.get::<_, i64>(0)
            })
        };
        let before = count()?;
        {
            let mut statement = transaction.prepare(
                "INSERT INTO history (url, title, last_visit, visit_count) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (url) DO UPDATE SET
                     title = CASE WHEN title = '' THEN excluded.title ELSE title END,
                     last_visit = MAX(last_visit, excluded.last_visit),
                     visit_count = MAX(visit_count, excluded.visit_count)",
            )?;
            for entry in entries {
                statement.execute(params![
                    entry.url,
                    entry.title,
                    entry.last_visit,
                    entry.visit_count.max(1)
                ])?;
            }
        }
        let added = usize::try_from(count()? - before).unwrap_or(0);
        transaction.commit()?;
        Ok(added)
    }

    /// Adds imported bookmarks, leaving existing URLs unchanged. Returns the number added.
    pub fn import_bookmarks(&self, bookmarks: &[Bookmark]) -> Result<usize, Error> {
        let transaction = self.connection.unchecked_transaction()?;
        let mut added = 0;
        {
            let mut statement = transaction.prepare(
                "INSERT OR IGNORE INTO bookmarks (url, title, created) VALUES (?1, ?2, ?3)",
            )?;
            for bookmark in bookmarks {
                added +=
                    statement.execute(params![bookmark.url, bookmark.title, bookmark.created])?;
            }
        }
        transaction.commit()?;
        Ok(added)
    }

    pub fn remove_bookmark(&self, url: &str) -> Result<(), Error> {
        self.connection
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
        Ok(())
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool, Error> {
        Ok(self
            .connection
            .query_row(
                "SELECT 1 FROM bookmarks WHERE url = ?1",
                params![url],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// In insertion order. A non-empty `query` filters by URL or title.
    pub fn bookmarks(&self, query: &str) -> Result<Vec<Bookmark>, Error> {
        let mut statement = self.connection.prepare(
            "SELECT url, title, created FROM bookmarks
             WHERE ?1 = '' OR url LIKE ?2 ESCAPE '\\' OR title LIKE ?2 ESCAPE '\\'
             ORDER BY created, rowid",
        )?;
        let rows = statement.query_map(params![query, like_pattern(query)], |row| {
            Ok(Bookmark {
                url: row.get(0)?,
                title: row.get(1)?,
                created: row.get(2)?,
            })
        })?;
        rows.collect()
    }

    /// Bookmarks first, then history by frequency and recency; matches at the start of the URL
    /// (ignoring scheme and `www.`) rank higher.
    pub fn suggestions(&self, query: &str, limit: usize) -> Result<Vec<Suggestion>, Error> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(
            "SELECT url, title, bookmarked FROM (
                 SELECT url, title, 1 AS bookmarked, 0 AS visit_count, created AS last_visit
                 FROM bookmarks
                 WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\'
                 UNION ALL
                 SELECT url, title, 0, visit_count, last_visit FROM history
                 WHERE (url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\')
                   AND url NOT IN (SELECT url FROM bookmarks)
             )
             ORDER BY
                 (url LIKE ?2 ESCAPE '\\' OR url LIKE ?3 ESCAPE '\\'
                  OR url LIKE ?4 ESCAPE '\\' OR url LIKE ?5 ESCAPE '\\') DESC,
                 bookmarked DESC, visit_count DESC, last_visit DESC
             LIMIT ?6",
        )?;
        let prefix = escape_like(query);
        let rows = statement.query_map(
            params![
                like_pattern(query),
                format!("http://{prefix}%"),
                format!("https://{prefix}%"),
                format!("http://www.{prefix}%"),
                format!("https://www.{prefix}%"),
                sql_limit(limit)
            ],
            |row| {
                Ok(Suggestion {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    bookmarked: row.get::<_, i64>(2)? != 0,
                })
            },
        )?;
        rows.collect()
    }
}

/// Escapes LIKE wildcards (`%`, `_`, `\`).
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn like_pattern(text: &str) -> String {
    format!("%{}%", escape_like(text))
}

/// Converts to an SQLite integer; values too large mean no limit.
fn sql_limit(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage() -> Storage {
        Storage::open(None).expect("in-memory database")
    }

    #[test]
    fn cleared_history_leaves_no_wal_frames_and_is_overwritten() {
        let folder = std::env::temp_dir().join(format!("noctis-storage-{}", std::process::id()));
        let path = folder.join("library.sqlite3");
        let s = Storage::open(Some(&path)).expect("database");
        let secure: i64 = s
            .connection
            .pragma_query_value(None, "secure_delete", |row| row.get(0))
            .expect("pragma");
        assert_eq!(secure, 1);
        s.record_visit("https://secret.example/?q=token", "Secret", 100)
            .unwrap();
        s.clear_history(None).unwrap();
        let wal = std::fs::metadata(folder.join("library.sqlite3-wal")).map_or(0, |m| m.len());
        assert_eq!(wal, 0, "the WAL is truncated");
        drop(s);
        let bytes = std::fs::read(&path).expect("read");
        assert!(
            !bytes.windows(6).any(|w| w == b"secret"),
            "the deleted row is overwritten"
        );
        std::fs::remove_dir_all(&folder).expect("cleanup");
    }

    #[test]
    fn import_merges_without_double_counting() {
        let s = storage();
        s.record_visit("https://a.example/", "", 100).unwrap();
        let entry = HistoryEntry {
            url: "https://a.example/".into(),
            title: "A".into(),
            last_visit: 50,
            visit_count: 4,
        };
        assert_eq!(s.import_history(std::slice::from_ref(&entry)).unwrap(), 0);
        let new = HistoryEntry {
            url: "https://b.example/".into(),
            ..entry.clone()
        };
        assert_eq!(s.import_history(&[entry, new.clone(), new]).unwrap(), 1);
        let history = s.history("", 10).unwrap();
        assert_eq!(history[0].title, "A");
        assert_eq!(history[0].last_visit, 100);
        assert_eq!(history[0].visit_count, 4);
        let bookmark = Bookmark {
            url: "https://a.example/".into(),
            title: "A".into(),
            created: 1,
        };
        assert_eq!(
            s.import_bookmarks(std::slice::from_ref(&bookmark)).unwrap(),
            1
        );
        assert_eq!(s.import_bookmarks(&[bookmark]).unwrap(), 0);
    }

    #[test]
    fn keeps_a_newer_schema_version() {
        let s = storage();
        s.connection
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        s.migrate().unwrap();
        let version: i32 = s
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION + 1);
    }

    #[test]
    fn records_visits() {
        let s = storage();
        s.record_visit("https://example.com/", "Example", 10)
            .unwrap();
        s.record_visit("https://example.com/", "", 20).unwrap();
        s.record_visit("https://rust-lang.org/", "Rust", 15)
            .unwrap();
        let history = s.history("", 10).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].url, "https://example.com/");
        // An empty title does not overwrite.
        assert_eq!(history[0].title, "Example");
        assert_eq!(history[0].visit_count, 2);
        assert_eq!(history[0].last_visit, 20);
        assert_eq!(s.history("rust", 10).unwrap().len(), 1);
        assert_eq!(s.history("RUST", 10).unwrap().len(), 1);
    }

    #[test]
    fn escapes_like_patterns() {
        let s = storage();
        s.record_visit("https://example.com/a", "100% sure", 1)
            .unwrap();
        s.record_visit("https://example.com/b", "1000 sure", 2)
            .unwrap();
        assert_eq!(s.history("0%", 10).unwrap().len(), 1);
        assert_eq!(s.history("_", 10).unwrap().len(), 0);
    }

    #[test]
    fn clears_history() {
        let s = storage();
        s.record_visit("https://a.example/", "", 10).unwrap();
        s.record_visit("https://b.example/", "", 20).unwrap();
        s.clear_history(Some(15)).unwrap();
        assert_eq!(s.history("", 10).unwrap().len(), 1);
        s.delete_history("https://a.example/").unwrap();
        assert_eq!(s.history("", 10).unwrap(), [] as [HistoryEntry; 0]);
        s.record_visit("https://c.example/", "", 30).unwrap();
        s.clear_history(None).unwrap();
        assert_eq!(s.history("", 10).unwrap(), [] as [HistoryEntry; 0]);
    }

    #[test]
    fn manages_bookmarks() {
        let s = storage();
        s.add_bookmark("https://a.example/", "A", 1).unwrap();
        s.add_bookmark("https://b.example/", "B", 2).unwrap();
        s.add_bookmark("https://a.example/", "A2", 3).unwrap();
        assert!(s.is_bookmarked("https://a.example/").unwrap());
        let bookmarks = s.bookmarks("").unwrap();
        assert_eq!(bookmarks.len(), 2);
        assert_eq!(bookmarks[0].title, "A2");
        assert_eq!(bookmarks[0].created, 1);
        s.remove_bookmark("https://a.example/").unwrap();
        assert!(!s.is_bookmarked("https://a.example/").unwrap());
    }

    #[test]
    fn suggests_bookmarks_and_prefix_matches_first() {
        let s = storage();
        s.record_visit("https://docs.rs/", "Docs.rs", 1).unwrap();
        for t in 0..5 {
            s.record_visit("https://example.com/rust", "Rust example", t)
                .unwrap();
        }
        s.record_visit("https://www.rust-lang.org/", "Rust", 2)
            .unwrap();
        s.add_bookmark("https://doc.rust-lang.org/", "Rust docs", 3)
            .unwrap();
        let urls: Vec<String> = s
            .suggestions("rust", 10)
            .unwrap()
            .into_iter()
            .map(|s| s.url)
            .collect();
        assert_eq!(
            urls,
            [
                "https://www.rust-lang.org/",
                "https://doc.rust-lang.org/",
                "https://example.com/rust",
            ]
        );
        assert_eq!(s.suggestions("  ", 10).unwrap(), [] as [Suggestion; 0]);
        // Bookmarked URLs are not repeated from history.
        s.record_visit("https://doc.rust-lang.org/", "Rust docs", 4)
            .unwrap();
        assert_eq!(s.suggestions("doc.rust", 10).unwrap().len(), 1);
    }

    #[test]
    fn pages_history_by_period_and_deletes_by_url() {
        let s = Storage::open(None).unwrap();
        for (i, url) in [
            "https://a.example/1",
            "https://a.example/2",
            "https://b.example/",
        ]
        .iter()
        .enumerate()
        {
            s.record_visit(url, "", 10 * (i64::try_from(i).unwrap() + 1))
                .unwrap();
        }
        let urls = |entries: Vec<HistoryEntry>| -> Vec<String> {
            entries.into_iter().map(|e| e.url).collect()
        };
        assert_eq!(
            urls(s.history_page("", None, None, 1, 1).unwrap()),
            ["https://a.example/2"]
        );
        assert_eq!(
            urls(s.history_page("", Some(15), Some(30), 10, 0).unwrap()),
            ["https://a.example/2"]
        );
        assert_eq!(
            s.delete_history_where(|url| url.starts_with("https://a.example/"))
                .unwrap(),
            2
        );
        assert_eq!(urls(s.history("", 10).unwrap()), ["https://b.example/"]);
    }
}
