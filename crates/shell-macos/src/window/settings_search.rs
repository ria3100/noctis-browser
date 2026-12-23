// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Settings search: the field above the pane list matches row titles, descriptions, section
//! headings and the choices of pop-up buttons, hides panes without matches and lists the matches
//! on the right. Choosing one opens its pane, scrolls to the row and highlights it.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSControl, NSPopUpButton, NSSearchField, NSTextField, NSView};
use objc2_foundation::NSString;

use super::WindowController;
use super::settings_window::{Pane, Row, Section, SettingsUi};
use crate::ui::button::{Kind as ButtonKind, button as ui_button};

#[derive(Clone)]
pub(super) struct Entry {
    pane: Pane,
    section: String,
    heading: Option<String>,
    title: String,
    /// Lowercased text the query is matched against.
    text: String,
}

#[derive(Default)]
pub(super) struct SearchState {
    /// Every row of every pane, built on the first keystroke of a search.
    index: RefCell<Option<Vec<Entry>>>,
    /// The listed matches; result buttons carry their index as the tag.
    results: RefCell<Vec<Entry>>,
}

impl SearchState {
    pub(super) fn is_active(&self) -> bool {
        self.index.borrow().is_some()
    }
}

/// Whether `text` contains every word of `query` (already lowercased).
fn matches(text: &str, query: &str) -> bool {
    query.split_whitespace().all(|word| text.contains(word))
}

/// Titles of the pop-up buttons in `view` and its subviews.
fn popup_titles(view: &NSView, titles: &mut Vec<String>) {
    if let Some(popup) = view.downcast_ref::<NSPopUpButton>() {
        titles.extend(popup.itemTitles().iter().map(|t| t.to_string()));
        return;
    }
    for subview in &view.subviews() {
        popup_titles(&subview, titles);
    }
}

fn entry(pane: Pane, section: &Section, row: &Row) -> Entry {
    let mut words = vec![pane.title(), row.title.clone()];
    words.extend(section.heading.clone());
    words.extend(row.description.clone());
    words.extend(row.help.clone());
    popup_titles(&row.control, &mut words);
    Entry {
        pane,
        section: section.id.clone(),
        heading: section.heading.clone(),
        title: row.title.clone(),
        text: words.join("\n").to_lowercase(),
    }
}

impl WindowController {
    fn settings_search_index(&self) -> Vec<Entry> {
        Pane::ALL
            .into_iter()
            .flat_map(|pane| {
                self.settings_sections(pane)
                    .iter()
                    .flat_map(|section| {
                        section
                            .lines()
                            .map(|(row, _)| entry(pane, section, row))
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub(crate) fn is_settings_search_field(&self, control: &NSControl) -> bool {
        self.ivars()
            .settings_ui
            .get()
            .is_some_and(|ui| crate::ui::is_same_object(&*ui.search, control))
    }

    /// Return in the search field (not one that confirms composed text): opens the first result
    /// of the current text.
    pub(crate) fn open_first_settings_search_result(&self, field: &NSSearchField) {
        self.settings_search_changed(field);
        let first = self
            .ivars()
            .settings_ui
            .get()
            .and_then(|ui| ui.search_state.results.borrow().first().cloned());
        if let Some(first) = first {
            self.open_settings_search_result(&first);
        }
    }

    /// The search field's text changed.
    pub(crate) fn settings_search_changed(&self, field: &NSSearchField) {
        let Some(ui) = self.ivars().settings_ui.get() else {
            return;
        };
        let query = field.stringValue().to_string().trim().to_lowercase();
        if query.is_empty() {
            if ui.search_state.is_active() {
                self.show_settings_pane(self.settings_pane());
            }
            return;
        }
        if !ui.search_state.is_active() {
            let index = self.settings_search_index();
            *ui.search_state.index.borrow_mut() = Some(index);
        }
        let results: Vec<Entry> = ui
            .search_state
            .index
            .borrow()
            .iter()
            .flatten()
            .filter(|entry| matches(&entry.text, &query))
            .cloned()
            .collect();
        for ((row, _), pane) in ui.nav.iter().zip(Pane::ALL) {
            row.setHidden(!results.iter().any(|entry| entry.pane == pane));
        }
        self.highlight_settings_nav(None);
        self.show_settings_results(ui, &field.stringValue().to_string(), &results);
        *ui.search_state.results.borrow_mut() = results;
    }

    fn show_settings_results(&self, ui: &SettingsUi, query: &str, results: &[Entry]) {
        let stack = self.settings_pane_stack(&tr!("settings-search-results", query = query.trim()));
        if results.is_empty() {
            let none = NSTextField::labelWithString(
                &NSString::from_str(&tr!("settings-search-none")),
                self.mtm(),
            );
            stack.addArrangedSubview(&crate::ui::form::text_inset(self.mtm(), &none));
        }
        for pane in Pane::ALL {
            let rows: Vec<Row> = results
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.pane == pane)
                .map(|(index, entry)| {
                    let show = ui_button(
                        self.mtm(),
                        ButtonKind::Normal,
                        &tr!("settings-search-show"),
                        self,
                        sel!(settingsSearchResultChosen:),
                    );
                    show.setTag(isize::try_from(index).unwrap_or(-1));
                    Row {
                        title: entry.title.clone(),
                        description: entry.heading.clone(),
                        help: None,
                        reveal: false,
                        control: Retained::into_super(Retained::into_super(show)),
                    }
                })
                .collect();
            if !rows.is_empty() {
                let section = Section::new(pane.slug(), Some(pane.title()), rows);
                Self::add_settings_card(&stack, &self.settings_section_view(&section));
            }
        }
        Self::show_settings_document(ui, &stack);
    }

    pub(crate) fn settings_search_result_chosen(&self, tag: isize) {
        let entry = self.ivars().settings_ui.get().and_then(|ui| {
            usize::try_from(tag)
                .ok()
                .and_then(|index| ui.search_state.results.borrow().get(index).cloned())
        });
        if let Some(entry) = entry {
            self.open_settings_search_result(&entry);
        }
    }

    fn open_settings_search_result(&self, entry: &Entry) {
        self.show_settings_pane(entry.pane);
        self.reveal_settings_item(&entry.section, Some(&entry.title));
    }

    /// Empties the search field and shows every pane again.
    pub(super) fn clear_settings_search(ui: &SettingsUi) {
        ui.search_state.index.borrow_mut().take();
        ui.search_state.results.borrow_mut().clear();
        ui.search.setStringValue(&NSString::new());
        for (row, _) in &ui.nav {
            row.setHidden(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn matches_every_word() {
        assert!(matches("ターミナル\nフォント", "フォント ターミナル"));
        assert!(matches("search engine\nduckduckgo", "duck search"));
        assert!(!matches("search engine", "search zoom"));
    }
}
