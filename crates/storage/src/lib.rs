// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 履歴・ブックマーク・設定の永続化。
//!
//! SQLite（rusqlite に同梱のもの）の 1 つのファイルに保存する。
//! 保存しないプロファイル（一時プロファイル）ではメモリ上のデータベースを使う。

#![forbid(unsafe_code)]

use std::path::Path;

pub mod import;

pub use rusqlite::Error;
use rusqlite::{Connection, OptionalExtension, params};

/// スキーマの版（PRAGMA user_version）。変えたら `migrate` に移行を足す
const SCHEMA_VERSION: i32 = 1;

pub struct Storage {
    connection: Connection,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    /// 最後に訪れた時刻（UNIX 時間の秒）
    pub last_visit: i64,
    pub visit_count: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// 追加した時刻（UNIX 時間の秒）
    pub created: i64,
}

/// アドレスバーの候補
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub bookmarked: bool,
}

impl Storage {
    /// `path` のデータベースを開く（なければ作る）。`None` ならメモリ上に作る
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
        self.connection
            .pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(())
    }

    // --- 履歴 ---

    /// ページを訪れたことを記録する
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

    /// 読み込み後に分かったタイトルを記録する（訪れた回数は増やさない）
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

    /// 新しい順の履歴。`query` が空でなければ URL かタイトルに含むものだけ
    pub fn history(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>, Error> {
        let mut statement = self.connection.prepare(
            "SELECT url, title, last_visit, visit_count FROM history
             WHERE ?1 = '' OR url LIKE ?2 ESCAPE '\\' OR title LIKE ?2 ESCAPE '\\'
             ORDER BY last_visit DESC LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![query, like_pattern(query), sql_limit(limit)],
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
        Ok(())
    }

    /// `since` 以降（UNIX 時間の秒）の履歴を消す。`None` ならすべて
    pub fn clear_history(&self, since: Option<i64>) -> Result<(), Error> {
        self.connection.execute(
            "DELETE FROM history WHERE last_visit >= ?1",
            params![since.unwrap_or(i64::MIN)],
        )?;
        Ok(())
    }

    // --- ブックマーク ---

    /// ブックマークに追加する（すでにあればタイトルを更新する）
    pub fn add_bookmark(&self, url: &str, title: &str, time: i64) -> Result<(), Error> {
        self.connection.execute(
            "INSERT INTO bookmarks (url, title, created) VALUES (?1, ?2, ?3)
             ON CONFLICT (url) DO UPDATE SET title = excluded.title",
            params![url, title, time],
        )?;
        Ok(())
    }

    /// ほかのブラウザから取り込んだ履歴を足す（1 つのトランザクションで）。同じ URL があれば、
    /// 新しいほうの訪れた時刻と、多いほうの回数にする（同じものを何度取り込んでも増えない）。足した件数を返す
    pub fn import_history(&self, entries: &[HistoryEntry]) -> Result<usize, Error> {
        let transaction = self.connection.unchecked_transaction()?;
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
        transaction.commit()?;
        Ok(entries.len())
    }

    /// ほかのブラウザから取り込んだブックマークを足す（既にある URL は変えない）。新しく足した件数を返す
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

    /// 追加した順のブックマーク。`query` が空でなければ URL かタイトルに含むものだけ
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

    // --- アドレスバーの候補 ---

    /// 入力中の文字に合う候補。ブックマークを先に、履歴はよく・最近訪れたものを先に並べる。
    /// 入力が URL の先頭（スキームと www. を除く）に一致するものを優先する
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

/// LIKE の特殊文字（% _ \）をエスケープする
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

/// `text` を含むものに一致する LIKE のパターン
fn like_pattern(text: &str) -> String {
    format!("%{}%", escape_like(text))
}

/// 件数の上限を SQLite の整数にする（収まらないほど大きければ上限なしと同じ）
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
    fn import_merges_without_double_counting() {
        let s = storage();
        s.record_visit("https://a.example/", "", 100).unwrap();
        let entry = HistoryEntry {
            url: "https://a.example/".into(),
            title: "A".into(),
            last_visit: 50,
            visit_count: 4,
        };
        s.import_history(std::slice::from_ref(&entry)).unwrap();
        s.import_history(&[entry]).unwrap();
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
        // 空のタイトルでは上書きしない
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
        // ブックマークは履歴と重複しない
        s.record_visit("https://doc.rust-lang.org/", "Rust docs", 4)
            .unwrap();
        assert_eq!(s.suggestions("doc.rust", 10).unwrap().len(), 1);
    }
}
