// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ほかのブラウザ（Safari・Chrome 系・Firefox 系）の履歴とブックマークを読む。
//!
//! 読むのはそれぞれのブラウザのプロファイルのファイル。動いているブラウザがデータベースを
//! 使っていても読めるように、一時フォルダに写してから開く。Safari のブックマーク
//! （バイナリの plist）は、ここでは読まない（呼ぶ側が Foundation で読む）。

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::{Bookmark, HistoryEntry};

/// Chrome の時刻（1601-01-01 からのマイクロ秒）と UNIX 時間の差（秒）
const CHROME_EPOCH_OFFSET: i64 = 11_644_473_600;

/// Safari の時刻（2001-01-01 からの秒）と UNIX 時間の差（秒）
const SAFARI_EPOCH_OFFSET: i64 = 978_307_200;

/// Chrome 系のブラウザ（名前と、`~/Library/Application Support` からのフォルダ）
const CHROMIUM_BROWSERS: [(&str, &str); 7] = [
    ("Google Chrome", "Google/Chrome"),
    ("Arc", "Arc/User Data"),
    ("Brave", "BraveSoftware/Brave-Browser"),
    ("Microsoft Edge", "Microsoft Edge"),
    ("Vivaldi", "Vivaldi"),
    ("Opera", "com.operasoftware.Opera"),
    ("Chromium", "Chromium"),
];

/// Firefox 系のブラウザ（名前と、`~/Library/Application Support` からのプロファイルのフォルダ）
const FIREFOX_BROWSERS: [(&str, &str); 2] =
    [("Firefox", "Firefox/Profiles"), ("Zen", "zen/Profiles")];

/// ブラウザの種類（データの形式）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Safari,
    Chromium,
    Firefox,
}

/// 取り込めるブラウザのプロファイル
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// 一覧に出す名前（プロファイルが複数あれば、その名前を添える）
    pub name: String,
    pub family: Family,
    /// プロファイルのフォルダ（Safari は `~/Library/Safari`）
    pub profile: PathBuf,
}

/// 読めなかった理由
#[derive(Debug)]
pub enum ImportError {
    /// macOS が読ませない（Safari のデータは、フルディスクアクセスが要る）
    NoPermission,
    /// ファイルがない
    NotFound,
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    /// ファイルの形式が思ったものと違う
    Format,
}

impl From<std::io::Error> for ImportError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::PermissionDenied => Self::NoPermission,
            std::io::ErrorKind::NotFound => Self::NotFound,
            _ => Self::Io(error),
        }
    }
}

impl From<rusqlite::Error> for ImportError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// `home`（ホームフォルダ）にある、取り込めるブラウザのプロファイル
pub fn detect(home: &Path) -> Vec<Source> {
    let support = home.join("Library/Application Support");
    let mut sources = Vec::new();
    let safari = home.join("Library/Safari");
    if safari.is_dir() {
        sources.push(Source {
            name: "Safari".into(),
            family: Family::Safari,
            profile: safari,
        });
    }
    for (name, folder) in CHROMIUM_BROWSERS {
        sources.extend(chromium_profiles(name, &support.join(folder)));
    }
    for (name, folder) in FIREFOX_BROWSERS {
        sources.extend(firefox_profiles(name, &support.join(folder)));
    }
    sources
}

/// Chrome 系のブラウザのプロファイル（`Default` と `Profile 1` など。履歴かブックマークがあるもの）
fn chromium_profiles(name: &str, root: &Path) -> Vec<Source> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut folders: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f == "Default" || f.starts_with("Profile "))
        .filter(|f| {
            root.join(f).join("History").is_file() || root.join(f).join("Bookmarks").is_file()
        })
        .collect();
    folders.sort();
    // プロファイルの名前は Local State の profile.info_cache にある
    let names: Value = std::fs::read(root.join("Local State"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let several = folders.len() > 1;
    folders
        .into_iter()
        .map(|folder| {
            let label = names["profile"]["info_cache"][&folder]["name"]
                .as_str()
                .unwrap_or(&folder)
                .to_owned();
            Source {
                name: if several {
                    format!("{name}（{label}）")
                } else {
                    name.to_owned()
                },
                family: Family::Chromium,
                profile: root.join(folder),
            }
        })
        .collect()
}

/// Firefox 系のブラウザのプロファイル（places.sqlite があるもの）
fn firefox_profiles(name: &str, root: &Path) -> Vec<Source> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("places.sqlite").is_file())
        .collect();
    folders.sort();
    let several = folders.len() > 1;
    folders
        .into_iter()
        .map(|profile| {
            // フォルダ名は「ランダムな文字.名前」
            let folder = profile
                .file_name()
                .map_or_default(|f| f.to_string_lossy().into_owned());
            let label = folder
                .split_once('.')
                .map_or(folder.as_str(), |(_, n)| n)
                .to_owned();
            Source {
                name: if several {
                    format!("{name}（{label}）")
                } else {
                    name.to_owned()
                },
                family: Family::Firefox,
                profile,
            }
        })
        .collect()
}

/// 履歴を読む（http・https のものだけ）
pub fn read_history(source: &Source) -> Result<Vec<HistoryEntry>, ImportError> {
    let result = read_history_file(source);
    // 履歴のファイルがないプロファイル（ブックマークだけのもの）は 0 件にする
    if matches!(result, Err(ImportError::NotFound)) && source.profile.is_dir() {
        return Ok(Vec::new());
    }
    result
}

fn read_history_file(source: &Source) -> Result<Vec<HistoryEntry>, ImportError> {
    let (file, query, to_unix): (&str, &str, fn(i64) -> i64) = match source.family {
        Family::Safari => (
            "History.db",
            "SELECT i.url, COALESCE(v.title, ''), CAST(MAX(v.visit_time) AS INTEGER), i.visit_count
             FROM history_items i JOIN history_visits v ON v.history_item = i.id
             GROUP BY i.id",
            |t| t + SAFARI_EPOCH_OFFSET,
        ),
        Family::Chromium => (
            "History",
            "SELECT url, title, last_visit_time, visit_count FROM urls WHERE last_visit_time > 0",
            |t| t / 1_000_000 - CHROME_EPOCH_OFFSET,
        ),
        Family::Firefox => (
            "places.sqlite",
            "SELECT url, COALESCE(title, ''), last_visit_date, visit_count FROM moz_places
             WHERE last_visit_date IS NOT NULL AND visit_count > 0",
            |t| t / 1_000_000,
        ),
    };
    with_copy(&source.profile.join(file), |connection| {
        let mut statement = connection.prepare(query)?;
        let rows = statement.query_map([], |row| {
            Ok(HistoryEntry {
                url: row.get(0)?,
                title: row.get(1)?,
                last_visit: to_unix(row.get(2)?),
                visit_count: row.get(3)?,
            })
        })?;
        Ok(rows
            .filter_map(Result::ok)
            .filter(|e| is_web_url(&e.url))
            .collect())
    })
}

/// ブックマークを読む（フォルダは平らにする。http・https のものだけ）。Safari は読まない
pub fn read_bookmarks(source: &Source) -> Result<Vec<Bookmark>, ImportError> {
    match source.family {
        Family::Safari => Err(ImportError::Format),
        Family::Chromium => {
            // ブックマークを作ったことがないプロファイルには、ファイルがない
            let bytes = match std::fs::read(source.profile.join("Bookmarks")) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(error) => return Err(error.into()),
            };
            let root: Value = serde_json::from_slice(&bytes).map_err(|_| ImportError::Format)?;
            Ok(chromium_bookmarks(&root))
        }
        Family::Firefox => with_copy(&source.profile.join("places.sqlite"), |connection| {
            let mut statement = connection.prepare(
                "SELECT p.url, COALESCE(b.title, p.title, ''), b.dateAdded
                 FROM moz_bookmarks b JOIN moz_places p ON p.id = b.fk
                 WHERE b.type = 1 ORDER BY b.dateAdded",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Bookmark {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    created: row.get::<_, i64>(2)? / 1_000_000,
                })
            })?;
            Ok(rows
                .filter_map(Result::ok)
                .filter(|b| is_web_url(&b.url))
                .collect())
        }),
    }
}

/// Chrome 系の Bookmarks（JSON）のブックマーク（ブックマークバー・その他・モバイルの順）
pub fn chromium_bookmarks(root: &Value) -> Vec<Bookmark> {
    fn walk(node: &Value, out: &mut Vec<Bookmark>) {
        match node["type"].as_str() {
            Some("url") => {
                let url = node["url"].as_str().unwrap_or_default();
                if is_web_url(url) {
                    let added = node["date_added"]
                        .as_str()
                        .and_then(|t| t.parse::<i64>().ok())
                        .unwrap_or(0);
                    out.push(Bookmark {
                        url: url.to_owned(),
                        title: node["name"].as_str().unwrap_or_default().to_owned(),
                        created: if added > 0 {
                            added / 1_000_000 - CHROME_EPOCH_OFFSET
                        } else {
                            0
                        },
                    });
                }
            }
            Some("folder") => {
                for child in node["children"].as_array().into_iter().flatten() {
                    walk(child, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for key in ["bookmark_bar", "other", "synced"] {
        walk(&root["roots"][key], &mut out);
    }
    out
}

/// http・https の URL か
pub fn is_web_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// データベースを一時フォルダに写して開き、`read` に渡す（動いているブラウザが使っていても読めるように。
/// 書き込み途中の WAL も写す）。写したものは後で消す
fn with_copy<T>(
    database: &Path,
    read: impl FnOnce(&Connection) -> Result<T, ImportError>,
) -> Result<T, ImportError> {
    // 先に開いてみて、読ませてもらえないか（フルディスクアクセスがないなど）を確かめる
    std::fs::File::open(database)?;
    let dir = std::env::temp_dir().join(format!("noctis-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let copy = dir.join("data.sqlite");
    let result = (|| {
        std::fs::copy(database, &copy)?;
        for suffix in ["-wal", "-journal"] {
            let mut side = database.as_os_str().to_owned();
            side.push(suffix);
            let mut target = copy.as_os_str().to_owned();
            target.push(suffix);
            if Path::new(&side).is_file() {
                std::fs::copy(&side, &target)?;
            }
        }
        let connection = Connection::open_with_flags(
            &copy,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        read(&connection)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chromium_bookmarks() {
        let root: Value = serde_json::json!({
            "roots": {
                "bookmark_bar": { "type": "folder", "children": [
                    { "type": "url", "name": "Rust", "url": "https://www.rust-lang.org/", "date_added": "13300000000000000" },
                    { "type": "folder", "children": [
                        { "type": "url", "name": "内側", "url": "https://example.com/" },
                        { "type": "url", "name": "JS", "url": "javascript:alert(1)" }
                    ]}
                ]},
                "other": { "type": "folder", "children": [] }
            }
        });
        let bookmarks = chromium_bookmarks(&root);
        assert_eq!(bookmarks.len(), 2);
        assert_eq!(bookmarks[0].title, "Rust");
        // 13300000000000000 µs（1601 年から）は 2022-06-17 ごろ
        assert_eq!(bookmarks[0].created, 13_300_000_000 - CHROME_EPOCH_OFFSET);
        assert_eq!(bookmarks[1].created, 0);
    }

    #[test]
    fn reads_firefox_history_from_a_copy() {
        let dir = std::env::temp_dir().join(format!("noctis-import-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let places = dir.join("places.sqlite");
        let connection = Connection::open(&places).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER);
                 CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, title TEXT, dateAdded INTEGER);
                 INSERT INTO moz_places VALUES (1, 'https://example.com/', 'Example', 3, 1700000000000000);
                 INSERT INTO moz_places VALUES (2, 'about:config', NULL, 1, 1700000000000000);
                 INSERT INTO moz_bookmarks VALUES (1, 1, 1, 'しおり', 1600000000000000);",
            )
            .unwrap();
        drop(connection);
        let source = Source {
            name: "Firefox".into(),
            family: Family::Firefox,
            profile: dir.clone(),
        };
        let history = read_history(&source).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].last_visit, 1_700_000_000);
        assert_eq!(history[0].visit_count, 3);
        let bookmarks = read_bookmarks(&source).unwrap();
        assert_eq!(bookmarks[0].title, "しおり");
        assert_eq!(bookmarks[0].created, 1_600_000_000);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_file_is_not_found() {
        let source = Source {
            name: "Chrome".into(),
            family: Family::Chromium,
            profile: PathBuf::from("/nonexistent-noctis"),
        };
        assert!(matches!(read_history(&source), Err(ImportError::NotFound)));
    }
}
