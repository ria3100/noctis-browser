// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Saves and restores open tabs across launches in ~/Library/Application Support/noctis/session.plist.
//! Disabled with NOCTIS_TEMPORARY_PROFILE unless NOCTIS_SESSION_FILE is set.

use std::path::PathBuf;

use crate::space::SpaceId;
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSArray, NSData, NSDataWritingOptions, NSDictionary, NSNumber, NSPropertyListFormat,
    NSPropertyListMutabilityOptions, NSPropertyListSerialization, NSString, NSURL,
};

const VERSION: i64 = 1;

pub struct SavedTab {
    pub url: String,
    pub title: String,
    /// `None` for tabs saved without a space.
    pub space: Option<SpaceId>,
    /// Back/forward history (WKWebView `interactionState`).
    pub state: Option<Retained<NSData>>,
    pub pinned: bool,
    pub folder: Option<String>,
    /// Whether the agent column and bottom terminal were open in this tab.
    pub chat: bool,
    pub terminal: bool,
    /// Agent session ID of this tab's conversation.
    pub chat_session: Option<String>,
    /// The tab terminal's folder and text, saved at quit.
    pub terminal_restore: Option<SavedTerminal>,
}

/// A terminal's folder and the name of the file holding its text (see `terminal_restore`).
pub struct SavedTerminal {
    pub directory: Option<String>,
    pub content: Option<String>,
}

/// A space terminal of a window, in strip order.
pub struct SavedSpaceTerminal {
    pub space: SpaceId,
    pub terminal: SavedTerminal,
    /// Selected in the strip for its space.
    pub selected: bool,
}

pub struct SavedWindow {
    pub tabs: Vec<SavedTab>,
    /// Indices of each space's selected tab.
    pub selected: Vec<usize>,
    /// The window's current space; `None` for the first space.
    pub current: Option<SpaceId>,
    pub collapsed: Vec<SpaceId>,
    /// In NSWindow `stringWithSavedFrame` format.
    pub frame: Option<String>,
    /// `None` if not saved; NSUserDefaults is used instead.
    pub sidebar_hidden: Option<bool>,
    /// Chat column width and bottom terminal height; `None` falls back to NSUserDefaults.
    pub chat_width: Option<f64>,
    pub terminal_height: Option<f64>,
    /// Left and right tab indices of the Split View, if any.
    pub split: Option<(usize, usize)>,
    pub split_ratio: Option<f64>,
    /// Space terminals, saved at quit.
    pub space_terminals: Vec<SavedSpaceTerminal>,
    /// Spaces whose terminal is open in this window.
    pub open_terminals: Vec<SpaceId>,
}

/// Whether tabs were ever saved (Noctis was used before).
pub fn exists() -> bool {
    path().is_some_and(|p| p.exists())
}

pub(crate) fn path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("NOCTIS_SESSION_FILE") {
        return Some(PathBuf::from(path));
    }
    if crate::profile::is_temporary() {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/session.plist"))
}

fn key(name: &str) -> Retained<NSString> {
    NSString::from_str(name)
}

fn object<T: objc2::Message>(value: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: Every Objective-C object can be treated as AnyObject.
    unsafe { Retained::cast_unchecked(value) }
}

fn dictionary(entries: Vec<(&str, Retained<AnyObject>)>) -> Retained<AnyObject> {
    let keys: Vec<Retained<NSString>> = entries.iter().map(|(k, _)| key(k)).collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<Retained<AnyObject>> = entries.into_iter().map(|(_, v)| v).collect();
    object(NSDictionary::from_retained_objects(&key_refs, &values))
}

fn tab_dictionary(tab: &SavedTab) -> Retained<AnyObject> {
    let mut entries = vec![
        ("url", object(NSString::from_str(&tab.url))),
        ("title", object(NSString::from_str(&tab.title))),
    ];
    if let Some(state) = &tab.state {
        entries.push(("state", object(state.clone())));
    }
    if let Some(space) = &tab.space {
        entries.push(("space", object(NSString::from_str(space.as_str()))));
    }
    if tab.pinned {
        entries.push(("pinned", object(NSNumber::numberWithBool(true))));
    }
    if let Some(folder) = &tab.folder {
        entries.push(("folder", object(NSString::from_str(folder))));
    }
    if tab.chat {
        entries.push(("chat", object(NSNumber::numberWithBool(true))));
    }
    if tab.terminal {
        entries.push(("terminal", object(NSNumber::numberWithBool(true))));
    }
    if let Some(session) = &tab.chat_session {
        entries.push(("chatSession", object(NSString::from_str(session))));
    }
    if let Some(terminal) = &tab.terminal_restore {
        entries.push((
            "terminalRestore",
            terminal_dictionary(terminal, None, false),
        ));
    }
    dictionary(entries)
}

fn terminal_dictionary(
    terminal: &SavedTerminal,
    space: Option<&str>,
    selected: bool,
) -> Retained<AnyObject> {
    let mut entries = Vec::new();
    if let Some(space) = space {
        entries.push(("space", object(NSString::from_str(space))));
    }
    if selected {
        entries.push(("selected", object(NSNumber::numberWithBool(true))));
    }
    if let Some(directory) = &terminal.directory {
        entries.push(("directory", object(NSString::from_str(directory))));
    }
    if let Some(content) = &terminal.content {
        entries.push(("content", object(NSString::from_str(content))));
    }
    dictionary(entries)
}

fn read_tab(tab: &AnyObject) -> Option<SavedTab> {
    let url = get(tab, "url")?.downcast::<NSString>().ok()?.to_string();
    let title = get(tab, "title")
        .and_then(|t| t.downcast::<NSString>().ok())
        .map_or_default(|t| t.to_string());
    let state = get(tab, "state").and_then(|s| s.downcast::<NSData>().ok());
    let space = get(tab, "space")
        .and_then(|w| w.downcast::<NSString>().ok())
        .map(|w| SpaceId::new(w.to_string()));
    let pinned = get(tab, "pinned")
        .and_then(|p| p.downcast::<NSNumber>().ok())
        .is_some_and(|p| p.boolValue());
    let folder = get(tab, "folder")
        .and_then(|f| f.downcast::<NSString>().ok())
        .map(|f| f.to_string());
    let flag = |key| {
        get(tab, key)
            .and_then(|v| v.downcast::<NSNumber>().ok())
            .is_some_and(|v| v.boolValue())
    };
    let chat_session = get(tab, "chatSession")
        .and_then(|s| s.downcast::<NSString>().ok())
        .map(|s| s.to_string());
    let terminal_restore = get(tab, "terminalRestore").map(|t| read_terminal(&t));
    Some(SavedTab {
        url,
        title,
        space,
        state,
        pinned,
        folder,
        chat: flag("chat"),
        terminal: flag("terminal"),
        chat_session,
        terminal_restore,
    })
}

fn read_terminal(dictionary: &AnyObject) -> SavedTerminal {
    let string = |key| {
        get(dictionary, key)
            .and_then(|v| v.downcast::<NSString>().ok())
            .map(|v| v.to_string())
    };
    SavedTerminal {
        directory: string("directory"),
        content: string("content"),
    }
}

fn window_dictionary(window: &SavedWindow) -> Retained<AnyObject> {
    let tabs: Vec<Retained<AnyObject>> = window.tabs.iter().map(tab_dictionary).collect();
    let collapsed: Vec<Retained<NSString>> = window
        .collapsed
        .iter()
        .map(|id| NSString::from_str(id.as_str()))
        .collect();
    let selected: Vec<Retained<NSNumber>> = window
        .selected
        .iter()
        .map(|index| NSNumber::new_usize(*index))
        .collect();
    let mut entries = vec![
        ("tabs", object(NSArray::from_retained_slice(&tabs))),
        ("selected", object(NSArray::from_retained_slice(&selected))),
        (
            "collapsed",
            object(NSArray::from_retained_slice(&collapsed)),
        ),
    ];
    if let Some(current) = &window.current {
        entries.push(("current", object(NSString::from_str(current.as_str()))));
    }
    if let Some((left, right)) = window.split {
        let pair = [NSNumber::new_usize(left), NSNumber::new_usize(right)];
        entries.push(("split", object(NSArray::from_retained_slice(&pair))));
    }
    if let Some(ratio) = window.split_ratio {
        entries.push(("splitRatio", object(NSNumber::new_f64(ratio))));
    }
    if let Some(width) = window.chat_width {
        entries.push(("chatWidth", object(NSNumber::new_f64(width))));
    }
    if let Some(height) = window.terminal_height {
        entries.push(("terminalHeight", object(NSNumber::new_f64(height))));
    }
    if let Some(hidden) = window.sidebar_hidden {
        entries.push(("sidebarHidden", object(NSNumber::numberWithBool(hidden))));
    }
    if let Some(frame) = &window.frame {
        entries.push(("frame", object(NSString::from_str(frame))));
    }
    if !window.space_terminals.is_empty() {
        let terminals: Vec<Retained<AnyObject>> = window
            .space_terminals
            .iter()
            .map(|saved| {
                terminal_dictionary(&saved.terminal, Some(saved.space.as_str()), saved.selected)
            })
            .collect();
        entries.push((
            "spaceTerminals",
            object(NSArray::from_retained_slice(&terminals)),
        ));
    }
    if !window.open_terminals.is_empty() {
        let spaces: Vec<Retained<NSString>> = window
            .open_terminals
            .iter()
            .map(|id| NSString::from_str(id.as_str()))
            .collect();
        entries.push((
            "openTerminals",
            object(NSArray::from_retained_slice(&spaces)),
        ));
    }
    dictionary(entries)
}

/// The session as a binary property list.
fn to_data(windows: &[SavedWindow]) -> Option<Retained<NSData>> {
    let windows: Vec<Retained<AnyObject>> = windows.iter().map(window_dictionary).collect();
    let root = dictionary(vec![
        ("version", object(NSNumber::new_i64(VERSION))),
        ("windows", object(NSArray::from_retained_slice(&windows))),
    ]);
    // SAFETY: `root` is a property list made only of NSString, NSNumber, NSData, NSArray and NSDictionary.
    match unsafe {
        NSPropertyListSerialization::dataWithPropertyList_format_options_error(
            &root,
            NSPropertyListFormat::BinaryFormat_v1_0,
            0,
        )
    } {
        Ok(data) => Some(data),
        Err(error) => {
            eprintln!("noctis: could not save tabs: {error:?}");
            None
        }
    }
}

pub fn save(windows: &[SavedWindow]) {
    let Some(path) = path() else {
        return;
    };
    let Some(data) = to_data(windows) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    if let Err(error) = data.writeToURL_options_error(&url, NSDataWritingOptions::Atomic) {
        eprintln!("noctis: could not save tabs: {error:?}");
    }
}

pub fn load() -> Vec<SavedWindow> {
    let Some(path) = path() else {
        return Vec::new();
    };
    NSData::dataWithContentsOfFile(&NSString::from_str(&path.to_string_lossy()))
        .map_or_default(|data| from_data(&data))
}

/// The windows in a session property list.
fn from_data(data: &NSData) -> Vec<SavedWindow> {
    let Some(windows) = read_windows(data) else {
        return Vec::new();
    };
    windows
        .iter()
        .filter_map(|window| {
            let read: Vec<Option<SavedTab>> = get(&window, "tabs")?
                .downcast::<NSArray>()
                .ok()?
                .iter()
                .map(|tab| read_tab(&tab))
                .collect();
            // Saved indices count unreadable tabs too; map them to the tabs that are kept.
            let kept_index = |saved: usize| {
                read.get(saved)?.as_ref()?;
                Some(read[..saved].iter().filter(|t| t.is_some()).count())
            };
            let selected = get(&window, "selected")
                .and_then(|s| s.downcast::<NSArray>().ok())
                .map_or_default(|s| {
                    s.iter()
                        .filter_map(|n| n.downcast::<NSNumber>().ok())
                        .filter_map(|n| usize::try_from(n.integerValue()).ok())
                        .filter_map(kept_index)
                        .collect()
                });
            let current = get(&window, "current")
                .and_then(|c| c.downcast::<NSString>().ok())
                .map(|c| SpaceId::new(c.to_string()));
            let split = split_pair(&window, read.len())
                .and_then(|(left, right)| Some((kept_index(left)?, kept_index(right)?)));
            let tabs: Vec<SavedTab> = read.into_iter().flatten().collect();
            let collapsed = space_list(&window, "collapsed");
            let open_terminals = space_list(&window, "openTerminals");
            let frame = get(&window, "frame")
                .and_then(|f| f.downcast::<NSString>().ok())
                .map(|f| f.to_string());
            let number = |key| {
                get(&window, key)
                    .and_then(|v| v.downcast::<NSNumber>().ok())
                    .map(|v| v.doubleValue())
                    .filter(|v| *v > 0.0)
            };
            let chat_width = number("chatWidth");
            let terminal_height = number("terminalHeight");
            let split_ratio = number("splitRatio").filter(|r| *r < 1.0);
            let space_terminals = get(&window, "spaceTerminals")
                .and_then(|t| t.downcast::<NSArray>().ok())
                .map_or_default(|terminals| {
                    terminals
                        .iter()
                        .filter_map(|t| {
                            let space = get(&t, "space")?.downcast::<NSString>().ok()?;
                            Some(SavedSpaceTerminal {
                                space: SpaceId::new(space.to_string()),
                                terminal: read_terminal(&t),
                                selected: get(&t, "selected")
                                    .and_then(|v| v.downcast::<NSNumber>().ok())
                                    .is_some_and(|v| v.boolValue()),
                            })
                        })
                        .collect()
                });
            let sidebar_hidden = get(&window, "sidebarHidden")
                .and_then(|v| v.downcast::<NSNumber>().ok())
                .map(|v| v.boolValue());
            (!tabs.is_empty()).then(|| SavedWindow {
                tabs,
                selected,
                current,
                collapsed,
                frame,
                sidebar_hidden,
                chat_width,
                terminal_height,
                split,
                split_ratio,
                space_terminals,
                open_terminals,
            })
        })
        .collect()
}

/// The space IDs listed under `name`.
fn space_list(window: &AnyObject, name: &str) -> Vec<SpaceId> {
    get(window, name)
        .and_then(|c| c.downcast::<NSArray>().ok())
        .map_or_default(|c| {
            c.iter()
                .filter_map(|id| {
                    id.downcast::<NSString>()
                        .ok()
                        .map(|id| SpaceId::new(id.to_string()))
                })
                .collect()
        })
}

fn read_windows(data: &NSData) -> Option<Retained<NSArray>> {
    // SAFETY: Only parses the file contents as an immutable property list.
    let root = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(
            data,
            NSPropertyListMutabilityOptions::Immutable,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    get(&root, "windows").and_then(|w| w.downcast::<NSArray>().ok())
}

/// Split View tab indices; `None` if out of range for `count` tabs.
fn split_pair(window: &AnyObject, count: usize) -> Option<(usize, usize)> {
    let pair = get(window, "split")?.downcast::<NSArray>().ok()?;
    let index = |i: usize| {
        let n = pair.iter().nth(i)?.downcast::<NSNumber>().ok()?;
        usize::try_from(n.integerValue()).ok()
    };
    Some((index(0)?, index(1)?)).filter(|(l, r)| l != r && *l < count && *r < count)
}

/// Value for `name`, or `None` if `dictionary` is not an NSDictionary.
fn get(dictionary: &AnyObject, name: &str) -> Option<Retained<AnyObject>> {
    let dictionary = dictionary.retain().downcast::<NSDictionary>().ok()?;
    let key = key(name);
    dictionary.objectForKey(&object(key))
}
