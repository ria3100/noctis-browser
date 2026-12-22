// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Site icons saved per profile and host, so tabs that are not loaded (restored at launch, asleep)
//! and bookmarks show them. Files are the downloaded bytes, in
//! `~/Library/Application Support/noctis/favicons/<profile>/<host>`; with a temporary profile they
//! stay in memory. Tabs in private windows neither save nor use them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::{AllocAnyThread, Message};
use objc2_app_kit::NSImage;
use objc2_foundation::{NSData, NSSize};

use crate::space::ProfileId;
use crate::window::FAVICON_SIZE;

/// Larger icons are shown but not saved.
const MAX_FILE_BYTES: usize = 512 * 1024;

/// Loaded icons by (profile, host); `None` records a missing file so it is not read again.
type Memory = HashMap<(ProfileId, String), Option<Retained<NSImage>>>;

/// In the profile's folder, one file per host.
const FOLDER: &str = "favicons";

thread_local! {
    static MEMORY: RefCell<Memory> = RefCell::new(HashMap::new());
}

/// The host of an http(s) page, if usable as a file name.
fn host_of(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let safe = !host.starts_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    safe.then_some(host)
}

fn folder(profile: &ProfileId) -> Option<PathBuf> {
    crate::profile::profile_file(profile, FOLDER)
}

/// The folders of `profile`, or of every profile when `None`.
fn folders(profile: Option<&ProfileId>) -> Vec<PathBuf> {
    match profile {
        Some(profile) => folder(profile).into_iter().collect(),
        None => crate::space::profiles().iter().filter_map(folder).collect(),
    }
}

fn file(profile: &ProfileId, host: &str) -> Option<PathBuf> {
    folder(profile).map(|folder| folder.join(host))
}

/// The icon in `data` at sidebar size; `None` if it is not an image or has no width.
pub(crate) fn image_from(data: &NSData) -> Option<Retained<NSImage>> {
    let image = NSImage::initWithData(NSImage::alloc(), data)?;
    if image.size().width <= 0.0 {
        return None;
    }
    image.setSize(NSSize::new(FAVICON_SIZE, FAVICON_SIZE));
    Some(image)
}

/// The saved icon for the site of `url` in `profile`.
pub(crate) fn icon(profile: &ProfileId, url: &str) -> Option<Retained<NSImage>> {
    let host = host_of(url)?;
    let key = (profile.clone(), host);
    if let Some(found) = MEMORY.with(|memory| memory.borrow().get(&key).cloned()) {
        return found;
    }
    let image = file(profile, &key.1)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| image_from(&NSData::with_bytes(&bytes)));
    MEMORY.with(|memory| memory.borrow_mut().insert(key, image.clone()));
    image
}

/// Remembers the icon downloaded for the page at `url`.
pub(crate) fn save(profile: &ProfileId, url: &str, data: &NSData, image: &NSImage) {
    let Some(host) = host_of(url) else {
        return;
    };
    let path = file(profile, &host);
    MEMORY.with(|memory| {
        memory
            .borrow_mut()
            .insert((profile.clone(), host), Some(image.retain()));
    });
    let bytes = data.to_vec();
    let Some(path) = path.filter(|_| bytes.len() <= MAX_FILE_BYTES) else {
        return;
    };
    if std::fs::read(&path).is_ok_and(|saved| saved == bytes) {
        return;
    }
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, &bytes));
    if let Err(error) = written {
        eprintln!("noctis: could not save a site icon: {error}");
    }
}

/// Forgets the icons of `profile` (every profile when `None`) saved since `since` (Unix seconds;
/// all of them when `None`).
pub(crate) fn clear_since(profile: Option<&ProfileId>, since: Option<i64>) {
    let Some(since) = since else {
        clear(profile);
        return;
    };
    let since = std::time::UNIX_EPOCH + std::time::Duration::from_secs(since.max(0).unsigned_abs());
    MEMORY.with(|memory| {
        memory
            .borrow_mut()
            .retain(|(each, _), _| profile.is_some_and(|p| p != each));
    });
    for file in folders(profile)
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .flatten()
    {
        let recent = file
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|modified| modified >= since);
        if recent {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// Drops the cached icons of a deleted profile.
pub(crate) fn forget_profile(profile: &ProfileId) {
    MEMORY.with(|memory| memory.borrow_mut().retain(|(each, _), _| each != profile));
}

/// Forgets the icons of `profile`, or of every profile when `None`.
pub(crate) fn clear(profile: Option<&ProfileId>) {
    MEMORY.with(|memory| {
        memory
            .borrow_mut()
            .retain(|(each, _), _| profile.is_some_and(|p| p != each));
    });
    for folder in folders(profile) {
        if folder.exists()
            && let Err(error) = std::fs::remove_dir_all(&folder)
        {
            eprintln!("noctis: could not remove site icons: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::host_of;

    #[test]
    fn hosts_usable_as_file_names() {
        assert_eq!(
            host_of("https://Docs.Example.com/a?b").as_deref(),
            Some("docs.example.com")
        );
        assert_eq!(
            host_of("http://127.0.0.1:8765/").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(host_of("http://[::1]/"), None);
        assert_eq!(host_of("about:blank"), None);
        assert_eq!(host_of("file:///tmp/a.html"), None);
    }
}
