// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar suggestions: open tabs, bookmarks and history, inline completion of the first
//! matching site, and optional search engine suggestions.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::NSTextView;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSRange, NSString, NSURL, NSURLResponse, NSURLSession,
};
use url::Url;

use super::WindowController;
use crate::library;
use crate::suggestions::{self, Entry, Kind};
use crate::webkit::load;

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
fn matches_words(typed: &str, haystack: &str) -> bool {
    let haystack = haystack.to_lowercase();
    typed
        .to_lowercase()
        .split_whitespace()
        .all(|word| haystack.contains(word))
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
        let active = self.ivars().active_tab.get();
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
                let title = super::sidebar_widgets::tab_title(tab);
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
        let (Some(window), Some(anchor)) =
            (self.ivars().window.get(), self.ivars().address_box.get())
        else {
            return;
        };
        let Some(editor) = self.address_editor() else {
            return;
        };
        let typed = editor.string().to_string();
        let count = typed.chars().count();
        // Complete only while typing forward, so ⌫ removes the completion instead of redoing it.
        let grew = count > self.ivars().address_typed_len.replace(count);
        let generation = self.ivars().suggestion_generation.get() + 1;
        self.ivars().suggestion_generation.set(generation);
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
            let completed = items
                .iter()
                .filter(|e| e.kind != Kind::Search)
                .find_map(|e| completion(&typed, &e.text));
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
        let popup = self
            .ivars()
            .suggestions
            .get_or_init(|| suggestions::SuggestionsPopup::new(self.mtm()));
        popup.show(window, anchor, &typed, items.clone());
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
            NSURLSession::sharedSession().dataTaskWithURL_completionHandler(&address, &handler)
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
        if self.ivars().suggestion_generation.get() != generation {
            return;
        }
        let (Some(window), Some(anchor), Some(popup)) = (
            self.ivars().window.get(),
            self.ivars().address_box.get(),
            self.ivars().suggestions.get(),
        ) else {
            return;
        };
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
        if items.len() > popup.entries().len() {
            popup.show(window, anchor, typed, items);
        }
    }

    /// ↑↓ choose a suggestion, Esc closes the list and puts back the page's address (selected),
    /// ⇥ accepts an inline completion. Returns true if handled.
    pub(crate) fn address_bar_command(&self, text_view: &NSTextView, command: Sel) -> bool {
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
            let Some(Kind::Tab(id)) = popup.selected_entry().map(|e| e.kind) else {
                return false;
            };
            text_view.setString(&NSString::from_str(&popup.typed()));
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

    pub(crate) fn hide_suggestions(&self) {
        self.ivars().address_typed_len.set(0);
        INLINE_COMPLETION.with(|inline| inline.replace(None));
        if let Some(popup) = self.ivars().suggestions.get() {
            popup.hide();
        }
    }

    pub(crate) fn suggestion_clicked(&self, index: usize) {
        let entry = self
            .ivars()
            .suggestions
            .get()
            .and_then(|p| p.entry_at(index));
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
            load(&web_view, &url);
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
    use super::completion;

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
}
