// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Terminal content kept across quitting and closing: each terminal's folder and text. A restored
//! terminal starts a new shell in that folder with the old text above a separator line. Folders
//! inside the space's working folder are kept relative to it, so they survive key changes.
//!
//! At quit the text goes to files next to the session file (only when the session is saved);
//! closed terminals are kept in memory for Develop > Recently Closed Terminals.

use std::cell::{Cell, RefCell};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use objc2::MainThreadMarker;
use objc2_app_kit::NSMenu;
use objc2_foundation::NSString;

use crate::cocoa::menu_item;
use crate::session::SavedTerminal;
use crate::space::SpaceId;
use crate::terminal::TerminalView;
use noctis_core::working_folder::SavedFolder;

/// Lines of text kept per terminal.
const MAX_LINES: usize = 2000;
const MAX_RECENT: usize = 10;
const DIR_NAME: &str = "terminal-restore";
/// Widest separator line drawn.
const MAX_SEPARATOR_COLUMNS: usize = 400;
const MENU_TITLE_MAX_CHARS: usize = 60;
/// Saved text is readable by the user only.
const DIR_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;

#[derive(Clone, Default)]
pub struct Restore {
    /// Relative folders are inside `space`'s working folder.
    pub directory: Option<SavedFolder>,
    pub space: Option<SpaceId>,
    pub text: String,
}

impl Restore {
    /// The folder to start in, with the space's current keys.
    pub fn folder(&self) -> Option<PathBuf> {
        let working = self.space.as_ref().and_then(crate::space::working_folder);
        self.directory.as_ref()?.resolve(working.as_deref())
    }
}

struct Closed {
    /// Unique within this run; the menu names the terminal by it.
    id: u64,
    title: String,
    /// Space the terminal belonged to, so deleting the space drops it.
    space: Option<SpaceId>,
    restore: Restore,
}

thread_local! {
    /// Set while saving the session at quit, so terminals are captured.
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
    static SERIAL: Cell<u32> = const { Cell::new(0) };
    /// Newest first.
    static RECENT: RefCell<Vec<Closed>> = const { RefCell::new(Vec::new()) };
    /// Working folders moved by key changes in this run, oldest first. Shells keep reporting the
    /// old path of the folder they are in.
    static MOVES: RefCell<Vec<(PathBuf, PathBuf)>> = const { RefCell::new(Vec::new()) };
}

/// The folder and text of a terminal of `space` (or its restore still waiting for the shell to
/// start).
pub(crate) fn capture(view: &TerminalView, space: Option<&SpaceId>) -> Option<Restore> {
    if let Some(pending) = view.pending_restore() {
        return Some(pending);
    }
    let text = last_lines(&view.screen_text()?);
    let working = space.and_then(crate::space::working_folder);
    let directory = view.shell_directory().map(|dir| {
        MOVES.with_borrow(|moves| SavedFolder::from_shell(&dir, working.as_deref(), moves))
    });
    (!text.is_empty() || directory.is_some()).then(|| Restore {
        directory,
        space: space.cloned(),
        text,
    })
}

/// The last `MAX_LINES` lines, without trailing blank lines.
fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.trim_end().lines().map(str::trim_end).collect();
    lines[lines.len().saturating_sub(MAX_LINES)..].join("\n")
}

/// Writes `text` and a dim separator line to the terminal device at `path`, off the main thread.
pub(crate) fn write(path: &Path, text: &str, columns: usize) {
    let mut out = String::new();
    if !text.is_empty() {
        out.push_str(text);
        out.push('\n');
    }
    out.push_str("\x1b[2m");
    out.push_str(&"─".repeat(columns.clamp(1, MAX_SEPARATOR_COLUMNS)));
    out.push_str("\x1b[0m\n");
    let path = path.to_owned();
    std::thread::spawn(move || {
        if let Ok(mut device) = std::fs::OpenOptions::new().write(true).open(&path) {
            let _ = device.write_all(out.as_bytes());
        }
    });
}

fn directory() -> Option<PathBuf> {
    Some(crate::session::path()?.parent()?.join(DIR_NAME))
}

/// Call right before the session is saved at quit: removes the previous files and makes the
/// save include terminals.
pub(crate) fn begin_capture() {
    remove_saved();
    CAPTURING.with(|c| c.set(true));
}

pub(crate) fn end_capture() {
    CAPTURING.with(|c| c.set(false));
}

pub(crate) fn capturing() -> bool {
    CAPTURING.with(Cell::get)
}

/// Stores the content of `view`, a terminal of `space`, for the session being saved at quit.
pub(crate) fn save(view: &TerminalView, space: Option<&SpaceId>) -> Option<SavedTerminal> {
    Some(save_restore(&capture(view, space)?))
}

pub(crate) fn save_restore(restore: &Restore) -> SavedTerminal {
    let content = (!restore.text.is_empty() && crate::terminal_settings::restore_content())
        .then(|| {
            let dir = directory()?;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(DIR_MODE)
                .create(&dir)
                .ok()?;
            let serial = SERIAL.with(|s| {
                s.set(s.get() + 1);
                s.get()
            });
            let name = format!("{serial}.txt");
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(FILE_MODE)
                .open(dir.join(&name))
                .and_then(|mut file| file.write_all(restore.text.as_bytes()))
                .ok()?;
            Some(name)
        })
        .flatten();
    SavedTerminal {
        directory: restore.directory.as_ref().map(SavedFolder::to_saved),
        content,
    }
}

/// Reads a saved terminal of `space`.
pub(crate) fn load(saved: &SavedTerminal, space: Option<&SpaceId>) -> Restore {
    let text = saved
        .content
        .as_deref()
        .filter(|name| !name.contains('/'))
        .and_then(|name| std::fs::read_to_string(directory()?.join(name)).ok())
        .unwrap_or_default();
    Restore {
        directory: saved.directory.as_deref().and_then(SavedFolder::from_saved),
        space: space.cloned(),
        text,
    }
}

/// Deletes the text saved at the last quit.
pub(crate) fn remove_saved() {
    if let Some(dir) = directory() {
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Clear Browsing Data: deletes saved text, recently closed terminals, and text still waiting to
/// be shown in terminals that have not started.
pub(crate) fn clear() {
    remove_saved();
    RECENT.with_borrow_mut(Vec::clear);
    for controller in crate::window::all_controllers() {
        controller.forget_terminal_text();
    }
}

/// Keeps a user-closed terminal for Develop > Recently Closed Terminals.
pub(crate) fn remember_closed(view: &TerminalView, space: Option<&SpaceId>) {
    let Some(restore) = capture(view, space) else {
        return;
    };
    let title = view.shell_title().unwrap_or_default();
    let space = space.cloned();
    RECENT.with_borrow_mut(|recent| {
        recent.insert(
            0,
            Closed {
                id: next_closed_id(),
                title,
                space,
                restore,
            },
        );
        recent.truncate(MAX_RECENT);
    });
}

/// Adds a terminal saved at the last quit but not restored (a tab's, from builds with a terminal
/// per tab, or one saved while "Use terminal" is off) after the ones already listed; past
/// `MAX_RECENT` it is dropped.
pub(crate) fn remember_restored(saved: &SavedTerminal, space: Option<&SpaceId>) {
    let restore = load(saved, space);
    if restore.text.is_empty() && restore.directory.is_none() {
        return;
    }
    RECENT.with_borrow_mut(|recent| {
        if recent.len() < MAX_RECENT {
            recent.push(Closed {
                id: next_closed_id(),
                title: String::new(),
                space: space.cloned(),
                restore,
            });
        }
    });
}

/// Records that a key change moved a working folder (or a profile's folder of them).
pub(crate) fn folder_moved(from: PathBuf, to: PathBuf) {
    MOVES.with_borrow_mut(|moves| moves.push((from, to)));
}

/// Drops closed terminals of a deleted space.
pub(crate) fn forget_space(space: &SpaceId) {
    RECENT.with_borrow_mut(|recent| recent.retain(|closed| closed.space.as_ref() != Some(space)));
}

fn next_closed_id() -> u64 {
    thread_local! {
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    }
    NEXT.with(|next| next.replace(next.get() + 1))
}

pub(crate) fn take_closed(id: u64) -> Option<Restore> {
    RECENT.with_borrow_mut(|recent| {
        let index = recent.iter().position(|closed| closed.id == id)?;
        Some(recent.remove(index).restore)
    })
}

/// Rebuilds Develop > Recently Closed Terminals right before it opens.
pub(crate) fn fill_menu(menu: &NSMenu, mtm: MainThreadMarker) {
    menu.removeAllItems();
    let controller = crate::window::front_controller().filter(|c| !c.is_private());
    RECENT.with_borrow(|recent| {
        for closed in recent {
            let folder = closed.restore.folder().map(|d| d.display().to_string());
            let title = if closed.title.is_empty() {
                folder.clone().unwrap_or_default()
            } else {
                closed.title.clone()
            };
            let item = menu_item(mtm, &shorten(&title), None, "");
            if let Some(controller) = &controller {
                crate::window::command::set_item_command(
                    &item,
                    controller,
                    &crate::window::command::Command::ReopenClosedTerminal { closed: closed.id },
                );
            }
            if let Some(folder) = folder {
                item.setToolTip(Some(&NSString::from_str(&folder)));
            }
            menu.addItem(&item);
        }
        if recent.is_empty() {
            let item = menu_item(mtm, &tr!("menu-recently-closed-terminals-empty"), None, "");
            item.setEnabled(false);
            menu.addItem(&item);
        }
    });
    if controller.is_none() {
        for item in menu.itemArray() {
            item.setEnabled(false);
        }
    }
}

fn shorten(text: &str) -> String {
    if text.chars().count() > MENU_TITLE_MAX_CHARS {
        let cut: String = text.chars().take(MENU_TITLE_MAX_CHARS - 1).collect();
        format!("{cut}…")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::last_lines;

    #[test]
    fn keeps_the_last_lines() {
        assert_eq!(last_lines("a  \nb\n\n  \n"), "a\nb");
        let mut many = String::new();
        for i in 0..2100 {
            many.push_str(&i.to_string());
            many.push('\n');
        }
        let kept = last_lines(&many);
        assert_eq!(kept.lines().count(), 2000);
        assert!(kept.starts_with("100\n"));
    }
}
