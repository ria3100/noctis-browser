// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Saves and restores open tabs across launches in ~/Library/Application Support/noctis/session.plist.
//! Disabled with NOCTIS_TEMPORARY_PROFILE unless NOCTIS_SESSION_FILE is set.

use std::path::PathBuf;

use crate::space::SpaceId;
use noctis_core::split_pairs::{DEFAULT_RATIO, Pair};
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
    /// Whether the agent column was open in this tab.
    pub chat: bool,
    /// Agent session ID of this tab's conversation.
    pub chat_session: Option<String>,
    /// The terminal the tab had in builds with a terminal per tab; read, never written.
    pub legacy_terminal: Option<SavedTerminal>,
}

/// A terminal's folder and the name of the file holding its text (see `terminal_restore`).
pub struct SavedTerminal {
    pub directory: Option<String>,
    pub content: Option<String>,
}

/// A terminal of a window and its space, in strip order.
pub struct SavedPanelTerminal {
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
    /// Spaces that were current, most recent first.
    pub recent: Vec<SpaceId>,
    /// In NSWindow `stringWithSavedFrame` format.
    pub frame: Option<String>,
    /// `None` if not saved; NSUserDefaults is used instead.
    pub sidebar_hidden: Option<bool>,
    /// Chat column width and bottom terminal height; `None` falls back to NSUserDefaults.
    pub chat_width: Option<f64>,
    pub terminal_height: Option<f64>,
    /// Split View pairs, as tab indices.
    pub splits: Vec<Pair<usize>>,
    /// Terminals, saved at quit.
    pub terminals: Vec<SavedPanelTerminal>,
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
    if let Some(session) = &tab.chat_session {
        entries.push(("chatSession", object(NSString::from_str(session))));
    }
    dictionary(entries)
}

fn terminal_dictionary(
    terminal: &SavedTerminal,
    space: &str,
    selected: bool,
) -> Retained<AnyObject> {
    let mut entries = vec![("space", object(NSString::from_str(space)))];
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
    let legacy_terminal = get(tab, "terminalRestore").map(|t| read_terminal(&t));
    Some(SavedTab {
        url,
        title,
        space,
        state,
        pinned,
        folder,
        chat: flag("chat"),
        chat_session,
        legacy_terminal,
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
    let recent: Vec<Retained<NSString>> = window
        .recent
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
        ("recent", object(NSArray::from_retained_slice(&recent))),
    ];
    if let Some(current) = &window.current {
        entries.push(("current", object(NSString::from_str(current.as_str()))));
    }
    if let Some(pair) = legacy_split(window) {
        entries.push(("split", split_tabs(&pair)));
        entries.push(("splitRatio", object(NSNumber::new_f64(pair.ratio))));
        let splits: Vec<_> = window
            .splits
            .iter()
            .map(|pair| {
                dictionary(vec![
                    ("tabs", split_tabs(pair)),
                    ("ratio", object(NSNumber::new_f64(pair.ratio))),
                ])
            })
            .collect();
        entries.push(("splits", object(NSArray::from_retained_slice(&splits))));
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
    if !window.terminals.is_empty() {
        let terminals: Vec<Retained<AnyObject>> = window
            .terminals
            .iter()
            .map(|saved| terminal_dictionary(&saved.terminal, saved.space.as_str(), saved.selected))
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
            let splits = read_splits(&window, kept_index);
            let tabs: Vec<SavedTab> = read.into_iter().flatten().collect();
            let collapsed = space_list(&window, "collapsed");
            let recent = space_list(&window, "recent");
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
            let terminals = get(&window, "spaceTerminals")
                .and_then(|t| t.downcast::<NSArray>().ok())
                .map_or_default(|terminals| {
                    terminals
                        .iter()
                        .filter_map(|t| {
                            let space = get(&t, "space")?.downcast::<NSString>().ok()?;
                            Some(SavedPanelTerminal {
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
                recent,
                frame,
                sidebar_hidden,
                chat_width,
                terminal_height,
                splits,
                terminals,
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

/// The pair written as `split` and `splitRatio`, which versions that keep one Split View read:
/// the current space's shown one, else the first.
fn legacy_split(window: &SavedWindow) -> Option<Pair<usize>> {
    let shown = window.selected.iter().find_map(|index| {
        let space = window.tabs.get(*index)?.space.as_ref();
        let current = window.current.is_none() || space == window.current.as_ref();
        let pair = window.splits.iter().find(|pair| pair.contains(*index));
        pair.filter(|_| current)
    });
    shown.or(window.splits.first()).copied()
}

fn split_tabs(pair: &Pair<usize>) -> Retained<AnyObject> {
    let tabs = [pair.left, pair.right].map(NSNumber::new_usize);
    object(NSArray::from_retained_slice(&tabs))
}

/// The pairs under `splits`, or the one under `split` in a session without it, with their
/// indices mapped by `kept_index`. A pair that names a missing tab, a tab twice or one of an
/// earlier pair is skipped.
fn read_splits(
    window: &AnyObject,
    kept_index: impl Fn(usize) -> Option<usize>,
) -> Vec<Pair<usize>> {
    let ratio = |value: Option<Retained<AnyObject>>| {
        value
            .and_then(|v| v.downcast::<NSNumber>().ok())
            .map(|v| v.doubleValue())
            .filter(|r| *r > 0.0 && *r < 1.0)
            .unwrap_or(DEFAULT_RATIO)
    };
    let read: Vec<Pair<usize>> =
        if let Some(splits) = get(window, "splits").and_then(|s| s.downcast::<NSArray>().ok()) {
            splits
                .iter()
                .filter_map(|split| read_split(get(&split, "tabs"), ratio(get(&split, "ratio"))))
                .collect()
        } else {
            read_split(get(window, "split"), ratio(get(window, "splitRatio")))
                .into_iter()
                .collect()
        };
    let mut kept: Vec<Pair<usize>> = Vec::new();
    for pair in read {
        let (Some(left), Some(right)) = (kept_index(pair.left), kept_index(pair.right)) else {
            continue;
        };
        let pair = Pair {
            left,
            right,
            ratio: pair.ratio,
        };
        let taken = |id| kept.iter().any(|other| other.contains(id));
        if left != right && !taken(left) && !taken(right) {
            kept.push(pair);
        }
    }
    kept
}

fn read_split(tabs: Option<Retained<AnyObject>>, ratio: f64) -> Option<Pair<usize>> {
    let tabs = tabs?.downcast::<NSArray>().ok()?;
    let index = |i: usize| {
        let n = tabs.iter().nth(i)?.downcast::<NSNumber>().ok()?;
        usize::try_from(n.integerValue()).ok()
    };
    Some(Pair {
        left: index(0)?,
        right: index(1)?,
        ratio,
    })
}

/// Value for `name`, or `None` if `dictionary` is not an NSDictionary.
fn get(dictionary: &AnyObject, name: &str) -> Option<Retained<AnyObject>> {
    let dictionary = dictionary.retain().downcast::<NSDictionary>().ok()?;
    let key = key(name);
    dictionary.objectForKey(&object(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    const S1: &str = "00000000-0000-4000-8000-0000000000b1";
    const S2: &str = "00000000-0000-4000-8000-0000000000b2";

    fn string(value: &str) -> Retained<AnyObject> {
        object(NSString::from_str(value))
    }

    fn number(value: f64) -> Retained<AnyObject> {
        object(NSNumber::new_f64(value))
    }

    fn flag() -> Retained<AnyObject> {
        object(NSNumber::numberWithBool(true))
    }

    fn array(items: &[Retained<AnyObject>]) -> Retained<AnyObject> {
        object(NSArray::from_retained_slice(items))
    }

    /// A window saved by a build with a terminal per tab.
    fn legacy_session() -> Retained<NSData> {
        let terminal = |directory: &str, content: &str| {
            dictionary(vec![
                ("directory", string(directory)),
                ("content", string(content)),
            ])
        };
        let tabs = vec![
            dictionary(vec![
                ("url", string("https://example.com/")),
                ("title", string("Example")),
                ("space", string(S1)),
                ("state", object(NSData::with_bytes(&[1, 2, 3]))),
                ("pinned", flag()),
                ("folder", string("Work")),
                ("chat", flag()),
                ("terminal", flag()),
                ("chatSession", string("session-1")),
                ("terminalRestore", terminal("notes", "1.txt")),
            ]),
            dictionary(vec![
                ("url", string("https://example.org/")),
                ("title", string("Other")),
                ("space", string(S2)),
                ("terminal", flag()),
                ("terminalRestore", terminal("/tmp", "2.txt")),
            ]),
        ];
        let terminal = dictionary(vec![
            ("space", string(S1)),
            ("directory", string(".")),
            ("content", string("3.txt")),
        ]);
        let window = dictionary(vec![
            ("tabs", array(&tabs)),
            ("selected", array(&[object(NSNumber::new_usize(1))])),
            ("collapsed", array(&[string(S2)])),
            ("current", string(S2)),
            (
                "split",
                array(&[
                    object(NSNumber::new_usize(0)),
                    object(NSNumber::new_usize(1)),
                ]),
            ),
            ("splitRatio", number(0.4)),
            ("chatWidth", number(380.0)),
            ("terminalHeight", number(260.0)),
            ("sidebarHidden", flag()),
            ("frame", string("10 20 1200 800 0 0 1920 1080 ")),
            ("spaceTerminals", array(&[terminal])),
        ]);
        let root = dictionary(vec![
            ("version", object(NSNumber::new_i64(VERSION))),
            ("windows", array(&[window])),
        ]);
        // SAFETY: `root` is a property list made only of NSString, NSNumber, NSData, NSArray and NSDictionary.
        unsafe {
            NSPropertyListSerialization::dataWithPropertyList_format_options_error(
                &root,
                NSPropertyListFormat::BinaryFormat_v1_0,
                0,
            )
        }
        .unwrap()
    }

    /// Everything a saved window keeps, apart from legacy tab terminals.
    fn summary(window: &SavedWindow) -> String {
        let tabs: Vec<String> = window
            .tabs
            .iter()
            .map(|t| {
                format!(
                    "{} {} {:?} {:?} {} {:?} {} {:?}",
                    t.url,
                    t.title,
                    t.space.as_ref().map(SpaceId::as_str),
                    t.state.as_ref().map(|s| s.to_vec()),
                    t.pinned,
                    t.folder,
                    t.chat,
                    t.chat_session,
                )
            })
            .collect();
        let terminals: Vec<String> = window
            .terminals
            .iter()
            .map(|t| {
                format!(
                    "{} {:?} {:?} {}",
                    t.space.as_str(),
                    t.terminal.directory,
                    t.terminal.content,
                    t.selected
                )
            })
            .collect();
        format!(
            "{tabs:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {terminals:?}",
            window.selected,
            window.current.as_ref().map(SpaceId::as_str),
            window
                .collapsed
                .iter()
                .map(SpaceId::as_str)
                .collect::<Vec<_>>(),
            window
                .recent
                .iter()
                .map(SpaceId::as_str)
                .collect::<Vec<_>>(),
            window.frame,
            window.sidebar_hidden,
            window.chat_width,
            window.terminal_height,
            window.splits,
            window
                .open_terminals
                .iter()
                .map(SpaceId::as_str)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn recent_spaces_are_kept_and_values_that_are_not_ids_skipped() {
        let tab = dictionary(vec![
            ("url", string("https://example.com/")),
            ("space", string(S1)),
        ]);
        let window = dictionary(vec![
            ("tabs", array(&[tab])),
            (
                "recent",
                array(&[string(S2), object(NSNumber::new_usize(3)), string(S1)]),
            ),
        ]);
        let root = dictionary(vec![
            ("version", object(NSNumber::new_i64(VERSION))),
            ("windows", array(&[window])),
        ]);
        // SAFETY: `root` is a property list made only of NSString, NSNumber, NSArray and NSDictionary.
        let data = unsafe {
            NSPropertyListSerialization::dataWithPropertyList_format_options_error(
                &root,
                NSPropertyListFormat::BinaryFormat_v1_0,
                0,
            )
        }
        .unwrap();
        let windows = from_data(&data);
        let recent = |w: &SavedWindow| {
            w.recent
                .iter()
                .map(|s| s.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(recent(&windows[0]), [S2, S1]);
        let saved = from_data(&to_data(&windows).unwrap());
        assert_eq!(recent(&saved[0]), [S2, S1]);
        // Sessions saved before recent spaces were kept have none.
        assert_eq!(from_data(&legacy_session())[0].recent, []);
    }

    fn window_with(tabs: usize, entries: Vec<(&str, Retained<AnyObject>)>) -> SavedWindow {
        let tab = |n: usize| {
            dictionary(vec![
                ("url", string(&format!("https://example.com/{n}"))),
                ("space", string(S1)),
            ])
        };
        let tabs: Vec<_> = (0..tabs).map(tab).collect();
        let mut window = vec![("tabs", array(&tabs))];
        window.extend(entries);
        let root = dictionary(vec![
            ("version", object(NSNumber::new_i64(VERSION))),
            ("windows", array(&[dictionary(window)])),
        ]);
        // SAFETY: `root` is a property list made only of NSString, NSNumber, NSArray and NSDictionary.
        let data = unsafe {
            NSPropertyListSerialization::dataWithPropertyList_format_options_error(
                &root,
                NSPropertyListFormat::BinaryFormat_v1_0,
                0,
            )
        }
        .unwrap();
        from_data(&data).remove(0)
    }

    fn pair(left: usize, right: usize, ratio: f64) -> Pair<usize> {
        Pair { left, right, ratio }
    }

    #[test]
    fn every_split_pair_is_kept_and_older_versions_find_the_shown_one() {
        let mut window = window_with(6, Vec::new());
        window.splits = vec![pair(0, 3, 0.5), pair(4, 2, 0.3)];
        window.selected = vec![2];
        window.current = Some(SpaceId::new(S1));
        assert_eq!(legacy_split(&window), Some(pair(4, 2, 0.3)));
        let saved = from_data(&to_data(&[window]).unwrap());
        assert_eq!(saved[0].splits, [pair(0, 3, 0.5), pair(4, 2, 0.3)]);
    }

    #[test]
    fn a_pair_that_reuses_a_tab_or_names_a_missing_one_is_skipped() {
        let index = |n: usize| object(NSNumber::new_usize(n));
        let split = |left, right| dictionary(vec![("tabs", array(&[index(left), index(right)]))]);
        let splits = [
            split(0, 1),
            split(1, 2),
            split(2, 2),
            split(3, 9),
            string("x"),
            split(3, 2),
        ];
        let window = window_with(4, vec![("splits", array(&splits))]);
        assert_eq!(window.splits, [pair(0, 1, 0.5), pair(3, 2, 0.5)]);
    }

    #[test]
    fn tab_terminals_of_an_old_session_are_read_once_and_the_rest_is_kept() {
        let windows = from_data(&legacy_session());
        assert_eq!(windows.len(), 1);
        let legacy: Vec<_> = windows[0]
            .tabs
            .iter()
            .map(|t| {
                t.legacy_terminal
                    .as_ref()
                    .map(|l| (l.directory.clone(), l.content.clone()))
            })
            .collect();
        assert_eq!(
            legacy,
            [
                Some((Some("notes".into()), Some("1.txt".into()))),
                Some((Some("/tmp".into()), Some("2.txt".into()))),
            ]
        );
        let before = summary(&windows[0]);
        assert!(before.contains("https://example.com/ Example"));
        assert!(before.contains("[1, 2, 3]"));
        assert!(before.contains("session-1"));
        assert!(before.contains("[Pair { left: 0, right: 1, ratio: 0.4 }]"));
        assert!(before.contains("3.txt"));

        let saved = from_data(&to_data(&windows).unwrap());
        assert_eq!(saved.len(), 1);
        assert_eq!(summary(&saved[0]), before);
        assert!(saved[0].tabs.iter().all(|t| t.legacy_terminal.is_none()));
    }
}
