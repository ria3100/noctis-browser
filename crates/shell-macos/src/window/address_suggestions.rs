// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar suggestions: open tabs, bookmarks and history, inline completion of the first
//! matching site, and optional search engine suggestions.

use std::cell::RefCell;

use block2::RcBlock;
use noctis_core::SearchEngine;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSEventModifierFlags, NSTextInputClient, NSTextView};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSRange, NSString, NSURL, NSURLResponse,
};
use url::Url;

use super::WindowController;
use crate::library;
use crate::suggestions::{self, Entry, Kind};

/// What ⌘Return in the address bar opens.
#[derive(Debug, PartialEq, Eq)]
enum NewTabEntry {
    Nothing,
    /// An open tab chosen in the suggestions: switched to, as with Return.
    Tab(u64),
    /// A settings address, which Return opens in place.
    Settings,
    Open(Url),
}

/// How ⌘Return with `flags` opens a new tab: behind the active one with ⌘ alone, in front with
/// ⌘⇧, as for links. `None` for other keys.
fn new_tab_activation(flags: NSEventModifierFlags) -> Option<super::Activation> {
    let held = flags
        & (NSEventModifierFlags::Command
            | NSEventModifierFlags::Shift
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option);
    if held == NSEventModifierFlags::Command {
        Some(super::Activation::Background)
    } else if held == NSEventModifierFlags::Command | NSEventModifierFlags::Shift {
        Some(super::Activation::Foreground)
    } else {
        None
    }
}

/// `text` is the field's text, which a chosen suggestion or inline completion has filled in.
fn new_tab_entry(text: &str, selected: Option<Kind>, engine: SearchEngine) -> NewTabEntry {
    if let Some(Kind::Tab(id)) = selected {
        return NewTabEntry::Tab(id);
    }
    if text.trim().is_empty() {
        return NewTabEntry::Nothing;
    }
    if super::settings_window::parse_settings_url(text).is_some() {
        return NewTabEntry::Settings;
    }
    noctis_core::resolve_location(text, engine).map_or(NewTabEntry::Nothing, NewTabEntry::Open)
}

/// Open tabs listed before bookmarks and history.
const MAX_TABS: usize = 3;
/// Search engine suggestions added after the others.
const MAX_SEARCH: usize = 4;

/// An inline completion shown in the address bar.
struct InlineCompletion {
    /// The window controller, by address.
    controller: usize,
    text: String,
    /// The selected, completed part.
    location: usize,
    length: usize,
}

thread_local! {
    /// The latest inline completion; ⇥ accepts it only while the field still shows it.
    static INLINE_COMPLETION: RefCell<Option<InlineCompletion>> = const { RefCell::new(None) };
}

/// Lowercased words of `typed` all found in `haystack` (also lowercased).
/// What the suggestion list shows, with the generation of the typing it answers as its sequence
/// number.
pub(super) struct SuggestionsSnapshot {
    seq: u64,
    typed: String,
    entries: Vec<Entry>,
}

/// Whether a snapshot (sequence number, entry count) may replace the shown one: one for newer
/// typing, or more entries for the same typing (search suggestions arriving), never an older one.
fn replaces(shown: Option<(u64, usize)>, next: (u64, usize)) -> bool {
    shown.is_none_or(|(seq, len)| next.0 > seq || (next.0 == seq && next.1 > len))
}

/// The generations of typing in the address field: suggestions are shown only for the current
/// one, and closing the list ends it, so suggestions that arrive later never reopen it.
#[derive(Default)]
pub(super) struct SuggestionRounds {
    generation: u64,
    /// The sequence number and entry count of what is shown.
    shown: Option<(u64, usize)>,
}

impl SuggestionRounds {
    /// A new generation for text just typed.
    fn start(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    fn close(&mut self) {
        self.generation += 1;
        self.shown = None;
    }

    /// Whether a snapshot may be shown (`replaces`, for the current generation); records it if so.
    fn admit(&mut self, seq: u64, len: usize) -> bool {
        if !self.is_current(seq) || !replaces(self.shown, (seq, len)) {
            return false;
        }
        self.shown = Some((seq, len));
        true
    }
}

fn matches_words(typed: &str, haystack: &str) -> bool {
    let haystack = haystack.to_lowercase();
    typed
        .to_lowercase()
        .split_whitespace()
        .all(|word| haystack.contains(word))
}

/// The inline completion of `typed` from the first of `urls` that completes it. While a host is
/// typed, none when it already is the host of one of them, so that a longer host that only starts
/// with it is never put in its place.
pub(super) fn inline_completion<'a>(
    typed: &str,
    urls: impl Iterator<Item = &'a str> + Clone,
) -> Option<String> {
    let typed_host = typed.to_lowercase();
    let typed_host = typed_host.trim_end_matches('/');
    let typed_host = typed_host
        .strip_prefix("https://")
        .or_else(|| typed_host.strip_prefix("http://"))
        .unwrap_or(typed_host);
    let is_typed_host = |url: &str| {
        let Ok(url) = Url::parse(url) else {
            return false;
        };
        url.host_str()
            .is_some_and(|host| host == typed_host || host.strip_prefix("www.") == Some(typed_host))
    };
    if !typed_host.contains('/') && urls.clone().any(is_typed_host) {
        return None;
    }
    urls.into_iter().find_map(|url| completion(typed, url))
}

/// Whether completing a typed host (`typed`, no path yet) to `host` stays on the site being
/// typed: once a dot is typed, the host's registrable domain has to start within the typed text.
fn stays_on_typed_site(typed: &str, host: &str) -> bool {
    !typed.contains('.') || super::address_bar::registrable_start(host) < typed.len()
}

/// The site, or the rest of the URL, that `typed` is the start of, for inline completion.
/// Completes to the host while `typed` has no path, else to the whole URL.
pub(super) fn completion(typed: &str, url: &str) -> Option<String> {
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return None;
    }
    let lower = typed.to_lowercase();
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let candidates = [
        without_scheme.strip_prefix("www."),
        Some(without_scheme),
        Some(url),
    ];
    candidates.into_iter().flatten().find_map(|candidate| {
        if !candidate.to_lowercase().starts_with(&lower) || candidate.len() <= typed.len() {
            return None;
        }
        let scheme = ["https://", "http://"]
            .into_iter()
            .find(|scheme| lower.starts_with(scheme))
            .map_or(0, str::len);
        let (typed_rest, candidate_rest) = (lower.get(scheme..)?, candidate.get(scheme..)?);
        if !typed_rest.contains('/') {
            let host = &candidate_rest[..candidate_rest.find('/').unwrap_or(candidate_rest.len())];
            if !stays_on_typed_site(typed_rest, host) {
                return None;
            }
        }
        let host_end = candidate
            .find('/')
            .filter(|_| !typed.contains('/') && !lower.starts_with("http"))
            .unwrap_or(candidate.len());
        let full = candidate[..host_end].trim_end_matches('/');
        (full.len() > typed.len() && full.is_char_boundary(typed.len()))
            .then(|| format!("{typed}{}", &full[typed.len()..]))
    })
}

impl WindowController {
    /// The field editor of the address bar while it is being edited.
    fn address_editor(&self) -> Option<Retained<NSTextView>> {
        self.ivars()
            .address_bar
            .get()?
            .currentEditor()?
            .downcast::<NSTextView>()
            .ok()
    }

    /// Open tabs in windows of the same kind whose title or URL contains every typed word.
    fn tab_entries(&self, typed: &str) -> Vec<Entry> {
        let active = self.active_tab();
        let private = self.is_private();
        let mut entries = Vec::new();
        for controller in super::all_controllers() {
            if controller.is_private() != private {
                continue;
            }
            for tab in controller
                .ivars()
                .tabs
                .borrow()
                .iter()
                .filter(|t| !t.hidden)
            {
                if Some(tab.id) == active || entries.len() >= MAX_TABS {
                    continue;
                }
                let url = super::site_stacks::tab_url(tab);
                let title = super::tabs::tab_title(tab);
                if url.is_empty() || !matches_words(typed, &format!("{title} {url}")) {
                    continue;
                }
                entries.push(Entry {
                    kind: Kind::Tab(tab.id.raw()),
                    text: url,
                    title,
                });
            }
        }
        entries
    }

    pub(crate) fn update_suggestions(&self) {
        if self.ivars().window.get().is_none() || self.ivars().address_box.get().is_none() {
            return;
        }
        let Some(editor) = self.address_editor() else {
            return;
        };
        let typed = editor.string().to_string();
        let count = typed.chars().count();
        // Complete only while typing forward, so ⌫ removes the completion instead of redoing it.
        let grew = count > self.ivars().address_typed_len.replace(count);
        let generation = self.ivars().suggestion_rounds.borrow_mut().start();
        let mut items = Vec::new();
        if !typed.trim().is_empty() {
            items = self.tab_entries(&typed);
            let tab_urls: Vec<String> = items.iter().map(|e| e.text.clone()).collect();
            let stored = library::with_space_storage(&self.library_space(), |s| {
                s.suggestions(&typed, suggestions::LIMIT)
            })
            .and_then(Result::ok)
            .unwrap_or_default();
            items.extend(
                stored
                    .into_iter()
                    .map(Entry::from_storage)
                    .filter(|e| !tab_urls.contains(&e.text))
                    .take(suggestions::LIMIT.saturating_sub(items.len())),
            );
        }
        if grew {
            let completed = inline_completion(
                &typed,
                items
                    .iter()
                    .filter(|e| e.kind != Kind::Search)
                    .map(|e| e.text.as_str()),
            );
            if let Some(completed) = completed {
                let start = typed.encode_utf16().count();
                let end = completed.encode_utf16().count();
                editor.setString(&NSString::from_str(&completed));
                editor.setSelectedRange(NSRange::new(start, end - start));
                INLINE_COMPLETION.with(|inline| {
                    inline.replace(Some(InlineCompletion {
                        controller: std::ptr::from_ref(self) as usize,
                        text: completed,
                        location: start,
                        length: end - start,
                    }))
                });
            }
        }
        self.draw_suggestions(SuggestionsSnapshot {
            seq: generation,
            typed: typed.clone(),
            entries: items.clone(),
        });
        if !typed.trim().is_empty() {
            self.fetch_search_suggestions(typed, generation, items);
        }
    }

    /// Adds the search engine's suggestions when enabled (never in private windows).
    fn fetch_search_suggestions(&self, typed: String, generation: u64, items: Vec<Entry>) {
        // Addresses (including pasted URLs) stay local: the search engine only gets searches.
        if self.is_private()
            || !super::settings::search_suggestions_enabled()
            || noctis_core::is_address_like(&typed)
        {
            return;
        }
        let Some(address) = super::search_engine()
            .suggest_url(typed.trim())
            .and_then(|url| NSURL::URLWithString(&NSString::from_str(url.as_str())))
        else {
            return;
        };
        // Found again on the main thread by window number, since the controller is not Send.
        let window_number = self.ivars().window.get().map_or(0, |w| w.windowNumber());
        let handler = RcBlock::new(
            move |data: *mut NSData, response: *mut NSURLResponse, _error: *mut NSError| {
                // SAFETY: NSURLSession passes data and response (or nil), valid during the block.
                let (data, response) = unsafe { (data.as_ref(), response.as_ref()) };
                let ok = response
                    .and_then(|r| r.downcast_ref::<NSHTTPURLResponse>())
                    .is_some_and(|r| r.statusCode() == 200);
                let found = data.filter(|_| ok).map_or_else(Vec::new, |d| {
                    noctis_core::parse_suggestions(&String::from_utf8_lossy(&d.to_vec()))
                });
                let typed = typed.clone();
                let items = items.clone();
                crate::agent::on_main(move || {
                    let controller = super::all_controllers().into_iter().find(|c| {
                        c.ivars()
                            .window
                            .get()
                            .is_some_and(|w| w.windowNumber() == window_number)
                    });
                    if let Some(controller) = controller {
                        controller.add_search_suggestions(&typed, generation, items, found);
                    }
                });
            },
        );
        // SAFETY: The handler hops to the main thread before touching AppKit.
        let task = unsafe {
            crate::cocoa::background_session().dataTaskWithURL_completionHandler(&address, &handler)
        };
        task.resume();
    }

    fn add_search_suggestions(
        &self,
        typed: &str,
        generation: u64,
        mut items: Vec<Entry>,
        found: Vec<String>,
    ) {
        if !self
            .ivars()
            .suggestion_rounds
            .borrow()
            .is_current(generation)
        {
            return;
        }
        if self.address_editor().is_none() {
            return;
        }
        let typed_lower = typed.trim().to_lowercase();
        items.extend(
            found
                .into_iter()
                .filter(|s| s.to_lowercase() != typed_lower)
                .take(MAX_SEARCH)
                .map(|query| Entry {
                    kind: Kind::Search,
                    text: query,
                    title: String::new(),
                }),
        );
        self.draw_suggestions(SuggestionsSnapshot {
            seq: generation,
            typed: typed.to_owned(),
            entries: items,
        });
    }

    /// Shows `snapshot` in the list unless it would replace a newer one (`replaces`).
    fn draw_suggestions(&self, snapshot: SuggestionsSnapshot) {
        let (Some(window), Some(anchor)) =
            (self.ivars().window.get(), self.ivars().address_box.get())
        else {
            return;
        };
        if !self
            .ivars()
            .suggestion_rounds
            .borrow_mut()
            .admit(snapshot.seq, snapshot.entries.len())
        {
            return;
        }
        if self.ivars().suggestions.get().is_none() {
            let Some(view) = self.swift_suggestions() else {
                eprintln!("noctis: could not make the suggestions");
                return;
            };
            let popup = suggestions::SuggestionsPopup::new(self.mtm(), view);
            let _ = self.ivars().suggestions.set(popup);
        }
        let Some(popup) = self.ivars().suggestions.get() else {
            return;
        };
        popup.show(window, anchor, &snapshot.typed, snapshot.entries.clone());
        *self.ivars().suggestions_shown.borrow_mut() = Some(snapshot);
    }

    /// The shown entry at `index`.
    fn suggestion(&self, index: usize) -> Option<Entry> {
        self.ivars()
            .suggestions_shown
            .borrow()
            .as_ref()
            .and_then(|s| s.entries.get(index).cloned())
    }

    /// The entry chosen with ↑↓, if the list is shown.
    fn selected_suggestion(&self) -> Option<Entry> {
        let index = self.ivars().suggestions.get()?.selected_index()?;
        self.suggestion(index)
    }

    /// The text typed before ↑↓ put an entry's address in the field.
    fn suggestions_typed(&self) -> Option<String> {
        self.ivars()
            .suggestions_shown
            .borrow()
            .as_ref()
            .map(|s| s.typed.clone())
    }

    /// ↑↓ choose a suggestion, Esc closes the list and puts back the page's address (selected),
    /// ⇥ accepts an inline completion. Returns true if handled.
    pub(crate) fn address_bar_command(&self, text_view: &NSTextView, command: Sel) -> bool {
        // ⌘Return and ⌘⇧Return (and Enter), which don't arrive as insertNewline:. While text is
        // being composed they belong to the input method.
        if let Some(activation) =
            crate::ui::current_return_key(self.mtm()).and_then(new_tab_activation)
            && !text_view.hasMarkedText()
        {
            self.open_address_in_new_tab(text_view, activation);
            return true;
        }
        if command == sel!(cancelOperation:) {
            self.hide_suggestions();
            self.refresh_active_tab_info(super::AddressText::Replace);
            if let Some(address_bar) = self.ivars().address_bar.get() {
                text_view.setString(&address_bar.stringValue());
            }
            text_view.setSelectedRange(NSRange::new(0, text_view.string().length()));
            return true;
        }
        if command == sel!(insertTab:) {
            let range = text_view.selectedRange();
            let text = text_view.string();
            let shown = INLINE_COMPLETION.with(|inline| {
                inline.take().is_some_and(|c| {
                    c.controller == std::ptr::from_ref(self) as usize
                        && c.location == range.location
                        && c.length == range.length
                        && c.text == text.to_string()
                })
            });
            if shown {
                text_view.setSelectedRange(NSRange::new(text.length(), 0));
            }
            return shown;
        }
        let Some(popup) = self.ivars().suggestions.get().filter(|p| p.is_visible()) else {
            return false;
        };
        // Ending the edit hides the list before the field's action runs, so handle a chosen tab here.
        if command == sel!(insertNewline:) {
            let Some(Kind::Tab(id)) = self.selected_suggestion().map(|e| e.kind) else {
                return false;
            };
            text_view.setString(&NSString::from_str(
                &self.suggestions_typed().unwrap_or_default(),
            ));
            self.hide_suggestions();
            self.refresh_active_tab_info(super::AddressText::Replace);
            switch_to_tab(id);
            return true;
        }
        let delta = if command == sel!(moveDown:) {
            1
        } else if command == sel!(moveUp:) {
            -1
        } else {
            return false;
        };
        if let Some(text) = popup.move_selection(delta) {
            text_view.setString(&NSString::from_str(&text));
        }
        true
    }

    /// ⌘Return and ⌘⇧Return: opens what Return would open in a new tab after the active one,
    /// like a link ⌘-clicked (`activation` Background) or ⌘⇧-clicked (Foreground), leaving the
    /// active tab's page as it was.
    fn open_address_in_new_tab(&self, text_view: &NSTextView, activation: super::Activation) {
        let selected = self.selected_suggestion().map(|e| e.kind);
        let text = text_view.string().to_string();
        match new_tab_entry(&text, selected, super::search_engine()) {
            NewTabEntry::Nothing => {}
            NewTabEntry::Tab(id) => {
                if let Some(typed) = self.suggestions_typed() {
                    text_view.setString(&NSString::from_str(&typed));
                }
                self.hide_suggestions();
                self.refresh_active_tab_info(super::AddressText::Replace);
                switch_to_tab(id);
            }
            NewTabEntry::Settings => {
                // As Return does.
                self.hide_suggestions();
                if let Some(location) = super::settings_window::parse_settings_url(&text) {
                    self.open_settings_location(&location);
                }
            }
            NewTabEntry::Open(url) => {
                let foreground = matches!(activation, super::Activation::Foreground);
                self.hide_suggestions();
                if foreground {
                    self.close_settings();
                }
                // The active tab keeps its page: put its address back.
                self.refresh_active_tab_info(super::AddressText::Replace);
                if let Some(address_bar) = self.ivars().address_bar.get() {
                    text_view.setString(&address_bar.stringValue());
                }
                let scope = self.current_scope();
                let configuration = self.configuration_for(&scope);
                let web_view = self.insert_tab_after_active(scope, &configuration, activation);
                crate::webkit::load_for_user(&web_view, &url);
                if foreground {
                    if let Some(address_bar) = self.ivars().address_bar.get() {
                        address_bar.setStringValue(&NSString::from_str(url.as_str()));
                    }
                    self.focus_page_after_key(&web_view);
                } else if self.new_tab_page_active() {
                    // The new tab page's place to type is the address bar: leave it empty there.
                    text_view.setString(&NSString::new());
                } else if let Some(page) = self.active_web_view() {
                    self.focus_page_after_key(&page);
                }
            }
        }
    }

    pub(crate) fn hide_suggestions(&self) {
        self.ivars().address_typed_len.set(0);
        INLINE_COMPLETION.with(|inline| inline.replace(None));
        self.ivars().suggestion_rounds.borrow_mut().close();
        self.ivars().suggestions_shown.replace(None);
        if let Some(popup) = self.ivars().suggestions.get() {
            popup.hide();
        }
    }

    pub(crate) fn suggestion_clicked(&self, index: usize) {
        let entry = self.suggestion(index);
        self.hide_suggestions();
        let Some(entry) = entry else {
            return;
        };
        let url = match entry.kind {
            Kind::Tab(id) => {
                switch_to_tab(id);
                return;
            }
            Kind::Search => super::search_engine().search_url(&entry.text),
            Kind::Bookmark | Kind::History => Url::parse(&entry.text).ok(),
        };
        let Some(url) = url else {
            return;
        };
        if self.active_web_view().is_none() {
            self.open_blank_tab();
        }
        if let Some(web_view) = self.active_web_view() {
            if let Some(address_bar) = self.ivars().address_bar.get() {
                address_bar.setStringValue(&NSString::from_str(url.as_str()));
            }
            crate::webkit::load_for_user(&web_view, &url);
            if let Some(window) = self.ivars().window.get() {
                window.makeFirstResponder(Some(&web_view));
            }
        }
    }
}

/// Brings the tab with raw id `id` forward, in whichever window has it.
pub(crate) fn switch_to_tab(id: u64) {
    for controller in super::all_controllers() {
        let found = controller
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id.raw() == id)
            .map(|t| t.id);
        if let Some(tab) = found {
            controller.activate_tab(tab);
            if let Some(window) = controller.ivars().window.get() {
                window.makeKeyAndOrderFront(None);
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn command_return_opens_behind_and_with_shift_in_front() {
        use super::super::Activation;
        use objc2_app_kit::NSEventModifierFlags as F;
        assert!(matches!(
            super::new_tab_activation(F::Command),
            Some(Activation::Background)
        ));
        assert!(matches!(
            super::new_tab_activation(F::Command | F::Shift | F::NumericPad),
            Some(Activation::Foreground)
        ));
        assert!(super::new_tab_activation(F::Command | F::Option).is_none());
        assert!(super::new_tab_activation(F::Shift).is_none());
        assert!(super::new_tab_activation(F::empty()).is_none());
    }

    use super::{
        Kind, NewTabEntry, SearchEngine, SuggestionRounds, completion, inline_completion,
        new_tab_entry, replaces,
    };

    fn open(url: &str) -> NewTabEntry {
        NewTabEntry::Open(url::Url::parse(url).unwrap())
    }

    #[test]
    fn command_return_opens_what_return_would() {
        let engine = SearchEngine::DuckDuckGo;
        assert_eq!(
            new_tab_entry("example.com", None, engine),
            open("https://example.com/")
        );
        assert_eq!(
            new_tab_entry("rust book", None, engine),
            NewTabEntry::Open(engine.search_url("rust book").unwrap())
        );
        // A chosen bookmark or history entry has put its URL in the field.
        assert_eq!(
            new_tab_entry("https://a.example/x", Some(Kind::History), engine),
            open("https://a.example/x")
        );
    }

    #[test]
    fn command_return_switches_to_a_chosen_tab_and_leaves_settings_to_return() {
        let engine = SearchEngine::DuckDuckGo;
        assert_eq!(
            new_tab_entry("a", Some(Kind::Tab(7)), engine),
            NewTabEntry::Tab(7)
        );
        assert_eq!(
            new_tab_entry("noctis://settings", None, engine),
            NewTabEntry::Settings
        );
    }

    #[test]
    fn command_return_on_an_empty_field_does_nothing() {
        let engine = SearchEngine::DuckDuckGo;
        assert_eq!(new_tab_entry("", None, engine), NewTabEntry::Nothing);
        assert_eq!(
            new_tab_entry("   ", Some(Kind::Search), engine),
            NewTabEntry::Nothing
        );
    }

    #[test]
    fn suggestions_replace_older_ones_and_grow_for_the_same_typing() {
        assert!(replaces(None, (1, 0)));
        assert!(replaces(Some((1, 5)), (2, 1)));
        assert!(replaces(Some((2, 3)), (2, 5)));
        assert!(!replaces(Some((2, 5)), (2, 5)));
        assert!(!replaces(Some((2, 5)), (2, 3)));
        assert!(!replaces(Some((3, 1)), (2, 9)));
    }

    #[test]
    fn suggestions_arriving_after_the_list_closed_do_not_reopen_it() {
        let mut rounds = SuggestionRounds::default();
        let typed = rounds.start();
        assert!(rounds.admit(typed, 3));
        rounds.close();
        assert!(!rounds.admit(typed, 3));
        assert!(!rounds.admit(typed, 5));
        let next = rounds.start();
        assert!(rounds.admit(next, 2));
        assert!(
            rounds.admit(next, 4),
            "search suggestions for the same typing"
        );
    }

    #[test]
    fn completes_hosts_then_paths() {
        assert_eq!(
            completion("exa", "https://www.example.com/a/b").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            completion("www.ex", "https://www.example.com/").as_deref(),
            Some("www.example.com")
        );
        assert_eq!(
            completion("example.com/a", "https://example.com/a/b").as_deref(),
            Some("example.com/a/b")
        );
        assert_eq!(
            completion("Exa", "https://example.com/").as_deref(),
            Some("Example.com")
        );
        assert_eq!(completion("example.com", "https://example.com/"), None);
        assert_eq!(completion("foo bar", "https://foo.com/"), None);
    }

    #[test]
    fn completes_only_within_the_typed_site() {
        assert_eq!(
            completion("github.co", "https://github.com/").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            completion("github.com", "https://github.com.evil.io/"),
            None
        );
        assert_eq!(
            completion("github.com", "https://github.com.au/").as_deref(),
            Some("github.com.au")
        );
        assert_eq!(completion("a.b", "https://a.bc.example.com/"), None);
        assert_eq!(
            completion("mail.goo", "https://mail.google.com/").as_deref(),
            Some("mail.google.com")
        );
        assert_eq!(
            completion("https://github.com", "https://github.com.evil.io/"),
            None
        );
        assert_eq!(
            completion("git", "https://github.com.evil.io/").as_deref(),
            Some("github.com.evil.io"),
            "no dot typed yet"
        );
    }

    #[test]
    fn a_typed_host_that_is_listed_is_not_completed() {
        let urls = ["https://github.company.example/", "https://github.com/"];
        assert_eq!(inline_completion("github.com", urls.into_iter()), None);
        assert_eq!(
            inline_completion("github.co", urls.into_iter()).as_deref(),
            Some("github.company.example")
        );
        let urls = ["https://example.org/", "https://www.exam.com/"];
        assert_eq!(
            inline_completion("exam.com", urls.into_iter()),
            None,
            "www."
        );
        assert_eq!(
            inline_completion("exam", urls.into_iter()).as_deref(),
            Some("example.org")
        );
        assert_eq!(
            inline_completion("github.com/a", ["https://github.com/abc"].into_iter()).as_deref(),
            Some("github.com/abc")
        );
    }
}
