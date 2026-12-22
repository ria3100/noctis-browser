// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! File > Import from Other Browsers: adds bookmarks and history to the chosen space.
//! Parsing lives in `noctis_storage::import`, except Safari bookmarks, which are read here.

use std::path::{Path, PathBuf};

use noctis_storage::import::{self, Family, ImportError, Source};
use noctis_storage::{Bookmark, HistoryEntry};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSButton, NSControlStateValueOn, NSModalResponse,
    NSPopUpButton, NSTextAlignment, NSTextField, NSView, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSPoint, NSPropertyListReadOptions, NSPropertyListSerialization,
    NSRect, NSSize, NSString, NSURL,
};

use super::WindowController;
use super::agent_prompt_settings::choice_popup;
use crate::space::SpaceId;

/// Sheet layout: label column width, field width, row height.
const LABEL_WIDTH: f64 = 90.0;
const FIELD_WIDTH: f64 = 280.0;
const ROW_HEIGHT: f64 = 30.0;

const FULL_DISK_ACCESS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Safari's Reading List folder, which is not imported as bookmarks.
const SAFARI_READING_LIST: &str = "com.apple.ReadingList";

#[derive(Clone, Copy)]
struct Choice {
    bookmarks: bool,
    history: bool,
}

struct Imported {
    bookmarks: usize,
    history: usize,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Bookmarks from Safari's Bookmarks.plist, flattened, excluding the Reading List.
fn safari_bookmarks(profile: &Path) -> Result<Vec<Bookmark>, ImportError> {
    let path = profile.join("Bookmarks.plist");
    // Read with Rust first to surface permission errors (e.g. no Full Disk Access).
    let bytes = std::fs::read(&path)?;
    let data = NSData::with_bytes(&bytes);
    // SAFETY: `format` may be null (not requested); `data` outlives the call.
    let root = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            &data,
            NSPropertyListReadOptions::Immutable,
            std::ptr::null_mut(),
        )
    }
    .map_err(|_| ImportError::Format)?;
    let mut out = Vec::new();
    walk_safari(&root, &mut out);
    Ok(out)
}

fn plist_string(dict: &NSDictionary, key: &str) -> Option<String> {
    dict.objectForKey(&NSString::from_str(key))
        .and_then(|v| v.downcast::<NSString>().ok())
        .map(|s| s.to_string())
}

fn walk_safari(node: &AnyObject, out: &mut Vec<Bookmark>) {
    let Some(dict) = node.downcast_ref::<NSDictionary>() else {
        return;
    };
    match plist_string(dict, "WebBookmarkType").as_deref() {
        Some("WebBookmarkTypeLeaf") => {
            let url = plist_string(dict, "URLString").unwrap_or_default();
            if import::is_web_url(&url) {
                let title = dict
                    .objectForKey(&NSString::from_str("URIDictionary"))
                    .and_then(|v| v.downcast::<NSDictionary>().ok())
                    .and_then(|d| plist_string(&d, "title"))
                    .unwrap_or_default();
                out.push(Bookmark {
                    url,
                    title,
                    created: 0,
                });
            }
        }
        Some("WebBookmarkTypeList") => {
            if plist_string(dict, "Title").as_deref() == Some(SAFARI_READING_LIST) {
                return;
            }
            if let Some(children) = dict
                .objectForKey(&NSString::from_str("Children"))
                .and_then(|v| v.downcast::<NSArray>().ok())
            {
                for child in &children {
                    walk_safari(&child, out);
                }
            }
        }
        _ => {}
    }
}

fn read_bookmarks(source: &Source) -> Result<Vec<Bookmark>, ImportError> {
    if source.family == Family::Safari {
        safari_bookmarks(&source.profile)
    } else {
        import::read_bookmarks(source)
    }
}

fn run_import(source: &Source, space: &SpaceId, choice: Choice) -> Result<Imported, ImportError> {
    let read_marks: Vec<Bookmark> = if choice.bookmarks {
        read_bookmarks(source)?
    } else {
        Vec::new()
    };
    let read_history: Vec<HistoryEntry> = if choice.history {
        import::read_history(source)?
    } else {
        Vec::new()
    };
    let now = crate::library::now();
    // Bookmarks without a creation time get the current time.
    let read_marks: Vec<Bookmark> = read_marks
        .into_iter()
        .map(|b| Bookmark {
            created: if b.created > 0 { b.created } else { now },
            ..b
        })
        .collect();
    let result = crate::library::with_space_storage(space, |storage| {
        let bookmarks = storage.import_bookmarks(&read_marks)?;
        let history = storage.import_history(&read_history)?;
        Ok::<_, noctis_storage::Error>(Imported { bookmarks, history })
    });
    match result {
        Some(Ok(imported)) => Ok(imported),
        Some(Err(error)) => Err(ImportError::Sqlite(error)),
        None => Err(ImportError::NotFound),
    }
}

fn error_message(source: &Source, error: &ImportError) -> String {
    let browser = display_name(source);
    let browser = browser.as_str();
    match error {
        ImportError::NoPermission => tr!("library-import-error-permission", browser = browser),
        ImportError::NotFound => tr!("library-import-error-not-found", browser = browser),
        ImportError::Format => tr!("library-import-error-format", browser = browser),
        ImportError::Io(e) => tr!(
            "library-import-error-read",
            browser = browser,
            error = e.to_string()
        ),
        ImportError::Sqlite(e) => tr!(
            "library-import-error-database",
            browser = browser,
            error = e.to_string()
        ),
    }
}

/// The browser name, with the profile name when the browser has several.
fn display_name(source: &Source) -> String {
    match &source.profile_name {
        Some(profile) => tr!(
            "library-import-browser-profile",
            browser = source.name.as_str(),
            profile = profile.as_str()
        ),
        None => source.name.clone(),
    }
}

fn add_label(form: &NSView, text: &str, y: f64) {
    let label = NSTextField::labelWithString(&NSString::from_str(text), form.mtm());
    label.setAlignment(NSTextAlignment::Right);
    label.setFrame(NSRect::new(
        NSPoint::new(0.0, y + 4.0),
        NSSize::new(LABEL_WIDTH, 20.0),
    ));
    form.addSubview(&label);
}

/// Checkbox, initially checked.
fn checkbox(form: &NSView, title: &str, x: f64, y: f64) -> Retained<NSButton> {
    // SAFETY: No target or action; the state is only read later.
    let button = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(title),
            None,
            None,
            form.mtm(),
        )
    };
    button.setState(NSControlStateValueOn);
    button.setFrame(NSRect::new(
        NSPoint::new(x, y + 2.0),
        NSSize::new(120.0, 22.0),
    ));
    form.addSubview(&button);
    button
}

/// Browsers with data to import (for the tour).
pub(crate) fn detect_sources() -> Vec<Source> {
    home().map_or_default(|h| import::detect(&h))
}

/// The name shown for `source`.
pub(crate) fn source_name(source: &Source) -> String {
    display_name(source)
}

/// Why an import from the tour failed.
pub(crate) struct ImportFailure {
    pub(crate) message: String,
    /// macOS refused access; Full Disk Access is needed.
    pub(crate) needs_permission: bool,
}

/// Imports bookmarks and history from `source` into `space`; returns the summary to show.
pub(crate) fn import_everything(source: &Source, space: &SpaceId) -> Result<String, ImportFailure> {
    let choice = Choice {
        bookmarks: true,
        history: true,
    };
    match run_import(source, space, choice) {
        Ok(imported) => {
            crate::library::imported();
            Ok(tr!(
                "library-import-done-both",
                bookmarks = imported.bookmarks,
                history = imported.history
            ))
        }
        Err(error) => Err(ImportFailure {
            message: error_message(source, &error),
            needs_permission: matches!(error, ImportError::NoPermission),
        }),
    }
}

/// Opens Privacy & Security > Full Disk Access in System Settings.
pub(crate) fn open_full_disk_access() {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(FULL_DISK_ACCESS_URL)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

impl WindowController {
    /// Shows the sheet for choosing the source browser, items and (with several profiles) the
    /// destination profile.
    pub(crate) fn import_from_browser(&self) {
        let mtm = self.mtm();
        let sources = home().map_or_default(|h| import::detect(&h));
        if sources.is_empty() {
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(&tr!("library-import-none")));
            alert.setInformativeText(&NSString::from_str(&tr!("library-import-none-message")));
            self.present_alert_sheet(&alert, |_| {});
            return;
        }
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&tr!("library-import-title")));
        let several = crate::space::has_several_profiles();
        let message = if several {
            tr!("library-import-message-profiles")
        } else {
            tr!("library-import-message")
        };
        alert.setInformativeText(&NSString::from_str(&message));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("library-import-confirm")));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("library-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let height = ROW_HEIGHT * if several { 4.0 } else { 3.0 };
        let form = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(LABEL_WIDTH + 8.0 + FIELD_WIDTH, height),
            ),
        );
        let x = LABEL_WIDTH + 8.0;
        let row = |n: f64| height - ROW_HEIGHT * n;
        add_label(&form, &tr!("library-import-field-browser"), row(1.0));
        add_label(&form, &tr!("library-import-field-items"), row(2.0));
        if several {
            add_label(&form, &tr!("library-import-field-profile"), row(4.0));
        }
        let popup_frame = |n: f64| {
            NSRect::new(
                NSPoint::new(x - 3.0, row(n)),
                NSSize::new(FIELD_WIDTH + 6.0, 26.0),
            )
        };
        let names: Vec<String> = sources.iter().map(display_name).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let browser: Retained<NSPopUpButton> = choice_popup(mtm, &names, 0, popup_frame(1.0));
        form.addSubview(&browser);
        let bookmarks = checkbox(&form, &tr!("library-bookmarks"), x, row(2.0));
        let history = checkbox(&form, &tr!("library-history"), x, row(3.0));
        let current = self.current_space().unwrap_or_else(crate::space::first_id);
        let targets = crate::space::profile_targets(Some(&current));
        let names: Vec<&str> = targets.iter().map(|(n, _)| n.as_str()).collect();
        let selected = targets
            .iter()
            .position(|(_, id)| *id == current)
            .unwrap_or(0);
        let space = choice_popup(mtm, &names, selected, popup_frame(4.0));
        if several {
            form.addSubview(&space);
        }
        alert.setAccessoryView(Some(&form));
        alert.layout();
        let this = objc2::Message::retain(self);
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let index =
                |popup: &NSPopUpButton| usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            let Some(source) = sources.get(index(&browser)).cloned() else {
                return;
            };
            let Some((_, space_id)) = targets.get(index(&space)).cloned() else {
                return;
            };
            let choice = Choice {
                bookmarks: bookmarks.state() == NSControlStateValueOn,
                history: history.state() == NSControlStateValueOn,
            };
            if !choice.bookmarks && !choice.history {
                return;
            }
            // Present the next sheet after this one has closed.
            let this = this.clone();
            let block = block2::RcBlock::new(move || {
                this.finish_import(&source, &space_id, choice);
            });
            // SAFETY: The main queue runs the block on the main thread, which is where we are.
            unsafe {
                objc2_foundation::NSOperationQueue::mainQueue().addOperationWithBlock(&block);
            };
        });
    }

    fn finish_import(&self, source: &Source, space: &SpaceId, choice: Choice) {
        let alert = NSAlert::new(self.mtm());
        match run_import(source, space, choice) {
            Ok(imported) => {
                crate::library::imported();
                alert.setMessageText(&NSString::from_str(&tr!(
                    "library-import-done",
                    browser = display_name(source)
                )));
                let summary = match (choice.bookmarks, choice.history) {
                    (true, true) => tr!(
                        "library-import-done-both",
                        bookmarks = imported.bookmarks,
                        history = imported.history
                    ),
                    (true, false) => {
                        tr!(
                            "library-import-done-bookmarks",
                            bookmarks = imported.bookmarks
                        )
                    }
                    (false, _) => tr!("library-import-done-history", history = imported.history),
                };
                alert.setInformativeText(&NSString::from_str(&summary));
                self.present_alert_sheet(&alert, |_| {});
            }
            Err(error) => {
                alert.setMessageText(&NSString::from_str(&tr!("library-import-failed")));
                alert.setInformativeText(&NSString::from_str(&error_message(source, &error)));
                let permission = matches!(error, ImportError::NoPermission);
                if permission {
                    alert.addButtonWithTitle(&NSString::from_str(&tr!(
                        "library-import-open-settings"
                    )));
                    alert
                        .addButtonWithTitle(&NSString::from_str(&tr!("library-import-close")))
                        .setKeyEquivalent(&NSString::from_str("\u{1b}"));
                }
                self.present_alert_sheet(&alert, move |response| {
                    if permission && response == NSAlertFirstButtonReturn {
                        open_full_disk_access();
                    }
                });
            }
        }
    }
}
