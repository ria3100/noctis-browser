// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 拡張を入れる・更新する。
//!
//! - Chrome ウェブストア: ストアのページの URL から拡張の ID を取り出し、Google の更新用の
//!   アドレスから .crx を落とす。.crx は ZIP の前に署名のヘッダーが付いたものなので、外して ZIP にする。
//! - ファイル: .crx・ZIP・フォルダ。
//! - Safari 拡張: インストール済みのアプリの中の .appex（拡張の点が com.apple.Safari.web-extension のもの）。
//!
//! どれも、いったん読み込んで名前と権限を見せ、同意を得てから一覧に加える（`Pending` → `commit`）。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{
    NSBundle, NSData, NSDictionary, NSError, NSOperationQueue, NSString, NSTimer, NSURL,
    NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};
use objc2_web_kit::WKWebExtension;

use super::{Installed, Source};

/// Chrome ウェブストアから落とすときに名乗る Chrome の版（古すぎると落とせない拡張がある）
const CHROME_VERSION: &str = "140.0";

/// 更新を確かめる間隔（秒）
const UPDATE_INTERVAL: u64 = 24 * 60 * 60;

/// 起動してから更新を確かめ始めるまでの時間（秒。起動の処理と重ねない）
const UPDATE_DELAY: f64 = 30.0;

/// Safari 拡張を探すフォルダ（ホームの下は HOME を前に付ける）
const APPLICATION_DIRECTORIES: [&str; 2] = ["/Applications", "Applications"];

/// Safari のWeb 拡張の、拡張の点の ID
const SAFARI_EXTENSION_POINT: &str = "com.apple.Safari.web-extension";

/// 読み込んで確認を待っている拡張
pub(crate) struct Pending {
    pub(crate) source: Source,
    /// 読み込んだファイル（Safari 拡張以外は、確認の後に置き場所へ移す一時ファイル）
    path: PathBuf,
    pub(crate) extension: Retained<WKWebExtension>,
}

impl Pending {
    /// 入れるのをやめる（一時ファイルを消す）
    pub(crate) fn discard(self) {
        if self.source != Source::Safari {
            remove_path(&self.path);
        }
    }
}

fn remove_path(path: &Path) {
    let _ = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Chrome ウェブストアの URL（か拡張の ID）から、拡張の ID を取り出す。
/// ID は a〜p の 32 文字
pub(crate) fn store_id(input: &str) -> Option<String> {
    let is_id = |s: &str| s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b));
    let input = input.trim();
    if is_id(input) {
        return Some(input.to_owned());
    }
    let url = url::Url::parse(input).ok()?;
    let host = url.host_str()?;
    if host != "chromewebstore.google.com" && host != "chrome.google.com" {
        return None;
    }
    url.path_segments()?.find(|s| is_id(s)).map(str::to_owned)
}

/// .crx を落とすアドレス
fn crx_url(id: &str) -> String {
    format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={CHROME_VERSION}&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    )
}

/// .crx の中の ZIP（ヘッダーを外したもの）。形式が違えば None
pub(crate) fn crx_to_zip(bytes: &[u8]) -> Option<&[u8]> {
    let word = |at: usize| -> Option<usize> {
        let slice: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(slice)).ok()
    };
    if bytes.get(..4)? != b"Cr24" {
        return None;
    }
    let start = match word(4)? {
        // 版 2: 公開鍵と署名の長さが続く
        2 => 16 + word(8)? + word(12)?,
        // 版 3: ヘッダーの長さが続く
        3 => 12 + word(8)?,
        _ => return None,
    };
    bytes.get(start..)
}

/// 一時ファイルの置き場所
fn pending_path(extension: &str) -> Option<PathBuf> {
    let directory = super::directory()?;
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory.join(format!("pending-{}{extension}", super::new_id())))
}

/// URL の中身を落とす。`done` はメインスレッドで呼ばれる
fn download(url: &str, done: impl Fn(Result<Vec<u8>, String>) + 'static) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        done(Err("アドレスが正しくありません".to_owned()));
        return;
    };
    let handler = RcBlock::new(
        move |data: *mut NSData, _response: *mut NSURLResponse, error: *mut NSError| {
            // SAFETY: メインキューで呼ばれ、data と error は nil か有効なオブジェクト
            let (data, error) = unsafe { (data.as_ref(), error.as_ref()) };
            match (data, error) {
                (Some(data), None) => done(Ok(data.to_vec())),
                (_, Some(error)) => done(Err(error.localizedDescription().to_string())),
                (None, None) => done(Err("中身が空でした".to_owned())),
            }
        },
    );
    // SAFETY: delegate なしのセッション。完了ハンドラはメインキューで呼ばれる
    unsafe {
        let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
            &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
            None,
            Some(&NSOperationQueue::mainQueue()),
        );
        session
            .dataTaskWithURL_completionHandler(&url, &handler)
            .resume();
    }
}

/// .crx の中身を一時ファイルの ZIP にする
fn write_crx(bytes: &[u8]) -> Result<PathBuf, String> {
    let zip = crx_to_zip(bytes).ok_or("Chrome の拡張（.crx）の形式ではありません")?;
    let path = pending_path(".zip").ok_or("一時ファイルを作れません")?;
    std::fs::write(&path, zip).map_err(|e| e.to_string())?;
    Ok(path)
}

/// 一時ファイルを読み込んで、確認を待つ拡張にする
fn open_pending(
    mtm: MainThreadMarker,
    source: Source,
    path: PathBuf,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    let source_for_open = source.clone();
    let path_for_open = path.clone();
    super::open_extension(
        mtm,
        &source_for_open,
        &path_for_open,
        move |result| match result {
            Ok(extension) => done(Ok(Pending {
                source: source.clone(),
                path: path.clone(),
                extension,
            })),
            Err(message) => {
                if source != Source::Safari {
                    remove_path(&path);
                }
                done(Err(message));
            }
        },
    );
}

/// Chrome ウェブストアから落として読み込む
pub(crate) fn from_store(
    mtm: MainThreadMarker,
    input: &str,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    let Some(id) = store_id(input) else {
        done(Err(
            "Chrome ウェブストアの拡張のページの URL を入れてください".to_owned(),
        ));
        return;
    };
    let done = std::rc::Rc::new(done);
    download(&crx_url(&id), move |result| {
        let done = done.clone();
        match result.and_then(|bytes| write_crx(&bytes)) {
            Ok(path) => open_pending(mtm, Source::Store(id.clone()), path, move |r| done(r)),
            Err(message) => done(Err(message)),
        }
    });
}

/// ファイル（.crx・ZIP・フォルダ）から読み込む
pub(crate) fn from_file(
    mtm: MainThreadMarker,
    file: &Path,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    let copied = if file.is_dir() {
        pending_path("")
            .ok_or_else(|| "一時フォルダを作れません".to_owned())
            .and_then(|to| {
                copy_dir(file, &to).map_err(|e| e.to_string())?;
                Ok(to)
            })
    } else {
        std::fs::read(file)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                if bytes.starts_with(b"Cr24") {
                    write_crx(&bytes)
                } else {
                    let to = pending_path(".zip").ok_or("一時ファイルを作れません")?;
                    std::fs::write(&to, bytes).map_err(|e| e.to_string())?;
                    Ok(to)
                }
            })
    };
    match copied {
        Ok(path) => open_pending(mtm, Source::File, path, done),
        Err(message) => done(Err(message)),
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Safari 拡張を読み込む
pub(crate) fn from_safari(
    mtm: MainThreadMarker,
    appex: &Path,
    done: impl Fn(Result<Pending, String>) + 'static,
) {
    open_pending(mtm, Source::Safari, appex.to_owned(), done);
}

/// インストール済みのアプリに入っている Safari 拡張（名前と .appex の場所）
pub(crate) fn safari_extensions() -> Vec<(String, PathBuf)> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut found = Vec::new();
    for directory in APPLICATION_DIRECTORIES {
        let directory = if directory.starts_with('/') {
            PathBuf::from(directory)
        } else if let Some(home) = &home {
            home.join(directory)
        } else {
            continue;
        };
        let Ok(apps) = std::fs::read_dir(directory) else {
            continue;
        };
        for app in apps.flatten() {
            let Ok(plugins) = std::fs::read_dir(app.path().join("Contents/PlugIns")) else {
                continue;
            };
            for plugin in plugins.flatten() {
                let path = plugin.path();
                if let Some(name) = safari_extension_name(&path) {
                    found.push((name, path));
                }
            }
        }
    }
    found.sort();
    found
}

/// .appex が Safari の Web 拡張なら、その名前
fn safari_extension_name(path: &Path) -> Option<String> {
    if path.extension()? != "appex" {
        return None;
    }
    let bundle = NSBundle::bundleWithPath(&NSString::from_str(&path.to_string_lossy()))?;
    let info = bundle.infoDictionary()?;
    let point = info
        .objectForKey(&NSString::from_str("NSExtension"))?
        .downcast::<NSDictionary>()
        .ok()?
        .objectForKey(&*NSString::from_str("NSExtensionPointIdentifier"))?;
    if point.downcast_ref::<NSString>()?.to_string() != SAFARI_EXTENSION_POINT {
        return None;
    }
    let name = ["CFBundleDisplayName", "CFBundleName"]
        .iter()
        .find_map(|key| {
            info.objectForKey(&NSString::from_str(key))?
                .downcast::<NSString>()
                .ok()
        })
        .map_or_else(
            || {
                path.file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
            },
            |s| s.to_string(),
        );
    Some(name)
}

/// 確認が済んだ拡張を置き場所へ移して、一覧に加える
pub(crate) fn commit(pending: &Pending) -> Result<(), String> {
    let id = match &pending.source {
        Source::Store(store) => store.clone(),
        _ => super::new_id(),
    };
    let path = if pending.source == Source::Safari {
        pending.path.clone()
    } else {
        let directory = super::directory().ok_or("置き場所がありません")?;
        let target = if pending.path.is_dir() {
            directory.join(&id)
        } else {
            directory.join(format!("{id}.zip"))
        };
        // 同じ拡張を入れ直すときは、前のファイルを消す
        remove_path(&target);
        std::fs::rename(&pending.path, &target).map_err(|e| e.to_string())?;
        target
    };
    // 置き場所を移したので、移した先から読み込み直す（WebKit は読み込んだ場所のファイルを使う）
    // SAFETY: 読み込んだ拡張の値を読むだけ
    let version =
        unsafe { pending.extension.version() }.map_or_else(String::new, |v| v.to_string());
    let entry = Installed {
        id,
        source: pending.source.clone(),
        path,
        version,
        disabled_spaces: Vec::new(),
        private: false,
        pinned: false,
        checked_at: now(),
    };
    let Some(mtm) = MainThreadMarker::new() else {
        return Err("メインスレッドで呼んでください".to_owned());
    };
    let reopened = entry.clone();
    super::open_extension(
        mtm,
        &entry.source,
        &entry.path,
        move |result| match result {
            Ok(extension) => super::add(reopened.clone(), extension),
            Err(message) => eprintln!("noctis: 拡張機能を読み込めませんでした: {message}"),
        },
    );
    Ok(())
}

/// 起動してしばらくしたら、Chrome ウェブストアの拡張の更新を確かめる（1 日 1 回）
pub(crate) fn check_updates_later(_mtm: MainThreadMarker) {
    if crate::profile::is_temporary() {
        return;
    }
    let block = RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| check_updates());
    // SAFETY: メインスレッドで、1 回だけ動くタイマーを作るだけ
    let _ = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(UPDATE_DELAY, false, &block)
    };
}

fn check_updates() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for entry in super::installed() {
        let Source::Store(store) = &entry.source else {
            continue;
        };
        if now().saturating_sub(entry.checked_at) < UPDATE_INTERVAL {
            continue;
        }
        let id = entry.id.clone();
        let current = entry.version.clone();
        let path = entry.path.clone();
        download(&crx_url(store), move |result| {
            super::set_checked_at(&id, now());
            let Ok(bytes) = result else { return };
            let Ok(pending) = write_crx(&bytes) else {
                return;
            };
            let id = id.clone();
            let current = current.clone();
            let path = path.clone();
            open_pending(mtm, Source::Store(String::new()), pending, move |result| {
                let Ok(pending) = result else { return };
                // SAFETY: 読み込んだ拡張の値を読むだけ
                let version = unsafe { pending.extension.version() }
                    .map_or_else(String::new, |v| v.to_string());
                if version == current {
                    pending.discard();
                    return;
                }
                // 新しい版に置き換えて、置いた場所から読み込み直す
                remove_path(&path);
                if std::fs::rename(&pending.path, &path).is_err() {
                    return;
                }
                let id = id.clone();
                let version = version.clone();
                super::open_extension(mtm, &Source::File, &path, move |result| {
                    if let Ok(extension) = result {
                        super::replace(&id, &version, extension);
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_id_from_url() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(store_id(id).as_deref(), Some(id));
        assert_eq!(
            store_id(&format!(
                "https://chromewebstore.google.com/detail/dark-reader/{id}"
            ))
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            store_id(&format!(
                "https://chrome.google.com/webstore/detail/dark-reader/{id}?hl=ja"
            ))
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            store_id("https://example.com/eimadpbcbfnmbkopoojfekhnkhdbieeh"),
            None
        );
        assert_eq!(store_id("not an id"), None);
    }

    #[test]
    fn crx_header_is_removed() {
        let mut crx = b"Cr24".to_vec();
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&2u32.to_le_bytes());
        crx.extend_from_slice(b"hhPK\x03\x04");
        assert_eq!(crx_to_zip(&crx), Some(&b"PK\x03\x04"[..]));
        assert_eq!(crx_to_zip(b"PK\x03\x04"), None);
    }
}
