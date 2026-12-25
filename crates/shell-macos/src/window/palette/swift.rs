// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The palette's content drawn in Swift (`NOCTIS_SWIFT_UI=1`). The panel, the search, the menu
//! items and running a result stay here; Swift draws the results and keeps the highlight.

use objc2::rc::Weak;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSEventModifierFlags, NSPanel, NSTextField, NSView, NSWindow, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::{Action as Entered, Palette, TOP_OFFSET, WIDTH};
use crate::swift_ui::contract::{Action, PaletteAction, PaletteRow, PaletteSnapshot};

// The heights of the Swift screen's parts (`Palette.swift`): the field, a row, the inset under
// the rows and the line of modifiers.
const FIELD_HEIGHT: f64 = 48.0;
const ROW_HEIGHT: f64 = 32.0;
const LIST_INSET: f64 = 8.0;
const HINT_HEIGHT: f64 = 24.0;

/// Which result a `Run` means: the row `row` if it is of the current list, or, for text typed
/// since the shown list was made, the first result for that text.
fn resolve_run(
    current: (u64, &str),
    rows: &[u64],
    generation: u64,
    row: Option<u64>,
    query: &str,
) -> Option<usize> {
    let (current_generation, current_query) = current;
    match row {
        Some(row) if generation == current_generation => rows.iter().position(|id| *id == row),
        Some(_) => None,
        None => (query == current_query && !rows.is_empty()).then_some(0),
    }
}

fn panel_height(rows: usize, hint: bool) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "the row count is small")]
    let list = if rows > 0 {
        rows as f64 * ROW_HEIGHT + LIST_INSET
    } else {
        0.0
    };
    FIELD_HEIGHT + list + if hint { HINT_HEIGHT } else { 0.0 }
}

impl Palette {
    /// Opens the panel with a new Swift screen, so nothing from the last time can act on it.
    pub(super) fn show_swift(&self, window: &NSWindow, panel: &NSPanel) {
        self.close_swift();
        self.ivars().swift_query.borrow_mut().clear();
        let symbol = self.find("");
        let snapshot = self.swift_snapshot(symbol);
        let palette = Weak::from_retained(&self.retain());
        let Some(swift) = crate::swift_ui::make_palette_view(&snapshot, move |action| {
            if let Some(palette) = palette.load() {
                palette.perform_swift(action);
            }
        }) else {
            return;
        };
        let height = panel_height(snapshot.rows.len(), snapshot.opens_pages);
        let frame = window.frame();
        panel.setFrame_display(
            NSRect::new(
                NSPoint::new(
                    frame.origin.x + ((frame.size.width - WIDTH) / 2.0).round(),
                    frame.origin.y + frame.size.height - TOP_OFFSET - height,
                ),
                NSSize::new(WIDTH, height),
            ),
            false,
        );
        let content = NSView::new(self.mtm());
        panel.setContentView(Some(&content));
        let view = &swift.view;
        content.addSubview(view);
        for constraint in [
            view.leadingAnchor()
                .constraintEqualToAnchor(&content.leadingAnchor()),
            view.trailingAnchor()
                .constraintEqualToAnchor(&content.trailingAnchor()),
            view.topAnchor()
                .constraintEqualToAnchor(&content.topAnchor()),
            view.bottomAnchor()
                .constraintEqualToAnchor(&content.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        self.ivars().swift.replace(Some(swift));
        // SAFETY: Only attaches the panel as a child window; it is removed on close.
        unsafe { window.addChildWindow_ordered(panel, NSWindowOrderingMode::Above) };
        panel.makeKeyAndOrderFront(None);
        // The field is made at layout; it takes the keys at once, so none are lost.
        panel.layoutIfNeeded();
        if let Some(field) = text_field(&content) {
            panel.makeFirstResponder(Some(&field));
        }
    }

    pub(super) fn close_swift(&self) {
        let swift = self.ivars().swift.take();
        if let Some(swift) = swift {
            swift.view.removeFromSuperview();
        }
    }

    fn swift_snapshot(&self, symbol: &str) -> PaletteSnapshot {
        let entries = self.ivars().entries.borrow();
        PaletteSnapshot {
            generation: self.ivars().generation.get(),
            query: self.ivars().swift_query.borrow().clone(),
            symbol: symbol.to_owned(),
            rows: entries
                .iter()
                .map(|entry| PaletteRow {
                    id: entry.id,
                    symbol: entry.symbol.to_owned(),
                    title: crate::ui::display_text(&entry.title).into_owned(),
                    detail: crate::ui::display_text(&entry.detail).into_owned(),
                })
                .collect(),
            opens_pages: entries.iter().any(|e| matches!(e.action, Entered::Open(_))),
        }
    }

    fn perform_swift(&self, action: Action) {
        let Action::Palette { action } = action else {
            return;
        };
        match action {
            PaletteAction::Query { text } => {
                self.ivars().swift_query.replace(text.clone());
                let symbol = self.find(&text);
                self.update_swift(symbol);
            }
            PaletteAction::Run {
                generation,
                row,
                query,
                shift,
                option,
                command,
            } => {
                let rows: Vec<u64> = self.ivars().entries.borrow().iter().map(|e| e.id).collect();
                let index = resolve_run(
                    (
                        self.ivars().generation.get(),
                        &self.ivars().swift_query.borrow(),
                    ),
                    &rows,
                    generation,
                    row,
                    &query,
                );
                if let Some(index) = index {
                    let mut flags = NSEventModifierFlags::empty();
                    for (held, flag) in [
                        (shift, NSEventModifierFlags::Shift),
                        (option, NSEventModifierFlags::Option),
                        (command, NSEventModifierFlags::Command),
                    ] {
                        if held {
                            flags |= flag;
                        }
                    }
                    self.run_row(index, flags);
                }
            }
            PaletteAction::Close => self.close(),
        }
    }

    /// Sends the results and then sizes the panel to them, keeping its top edge.
    fn update_swift(&self, symbol: &str) {
        let snapshot = self.swift_snapshot(symbol);
        let height = panel_height(snapshot.rows.len(), snapshot.opens_pages);
        if let Some(swift) = self.ivars().swift.borrow().as_ref() {
            swift.update(&snapshot);
        }
        let Some(panel) = self.ivars().panel.get().cloned() else {
            return;
        };
        crate::swift_ui::defer_to_swift(move || {
            let mut frame = panel.frame();
            frame.origin.y += frame.size.height - height;
            frame.size.height = height;
            panel.setFrame_display(frame, true);
        });
    }
}

/// The editable text field under `view`.
fn text_field(view: &NSView) -> Option<objc2::rc::Retained<NSTextField>> {
    view.subviews()
        .iter()
        .find_map(|child| match child.downcast::<NSTextField>() {
            Ok(field) if field.isEditable() => Some(field),
            Ok(field) => text_field(&field),
            Err(child) => text_field(&child),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_runs_only_from_the_list_it_was_shown_in() {
        let current = (7, "rust");
        let rows = [31, 32];
        assert_eq!(resolve_run(current, &rows, 7, Some(32), "rust"), Some(1));
        assert_eq!(resolve_run(current, &rows, 6, Some(32), "rus"), None);
        assert_eq!(resolve_run(current, &rows, 7, Some(12), "rust"), None);
    }

    #[test]
    fn return_after_more_typing_runs_the_first_result_for_it() {
        let current = (7, "rust");
        assert_eq!(resolve_run(current, &[31, 32], 6, None, "rust"), Some(0));
        assert_eq!(resolve_run(current, &[31, 32], 6, None, "ru"), None);
        assert_eq!(resolve_run(current, &[], 6, None, "rust"), None);
    }

    #[test]
    fn the_panel_grows_with_the_rows_and_the_hint() {
        assert!((panel_height(0, false) - 48.0).abs() < f64::EPSILON);
        assert!((panel_height(2, false) - 120.0).abs() < f64::EPSILON);
        assert!((panel_height(2, true) - 144.0).abs() < f64::EPSILON);
    }
}
