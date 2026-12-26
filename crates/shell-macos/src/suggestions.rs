// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar suggestions (open tabs, bookmarks, history and search suggestions) shown below
//! the field while typing.
//!
//! Rows sit in a non-key child panel so focus stays in the field; ↑↓ select, click/Enter opens.

use crate::cocoa::keep_when_closed;
use crate::ui::tokens::{color, radius, spacing};
use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSPanel, NSView, NSVisualEffectBlendingMode, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// Maximum number of suggestions shown.
pub const LIMIT: usize = 8;
const ROW_HEIGHT: f64 = 30.0;
const PADDING: f64 = spacing::SMALL;
/// Gap between the address bar and the list.
const GAP: f64 = spacing::SMALL;
const CORNER_RADIUS: f64 = radius::PANEL;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An open tab (its raw id) in a window of the same kind.
    Tab(u64),
    Bookmark,
    History,
    /// A search engine suggestion; `text` is the query.
    Search,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    /// The URL, or the query for `Kind::Search`.
    pub text: String,
    pub title: String,
}

impl Entry {
    pub fn from_storage(suggestion: noctis_storage::Suggestion) -> Self {
        Self {
            kind: if suggestion.bookmarked {
                Kind::Bookmark
            } else {
                Kind::History
            },
            text: suggestion.url,
            title: suggestion.title,
        }
    }
}

/// What a suggestion row shows.
struct RowContent {
    symbol: &'static str,
    /// What VoiceOver reads for the symbol.
    description: String,
    title: String,
    /// Dimmed after the title.
    detail: String,
}

impl RowContent {
    fn of(suggestion: &Entry) -> Self {
        let (symbol, description) = match suggestion.kind {
            Kind::Tab(_) => ("square.on.square", tr!("sidebar-suggestion-tab")),
            Kind::Bookmark => ("star.fill", tr!("sidebar-suggestion-bookmark")),
            Kind::History => ("clock", tr!("sidebar-suggestion-history")),
            Kind::Search => ("magnifyingglass", tr!("sidebar-suggestion-search")),
        };
        // Title — URL, with the URL dimmed; open tabs say they switch to the tab.
        let title = if suggestion.kind == Kind::Search {
            suggestion.text.clone()
        } else if suggestion.title.is_empty() {
            display_url(&suggestion.text)
        } else {
            suggestion.title.clone()
        };
        let detail = match suggestion.kind {
            Kind::Tab(_) => format!(
                "— {} · {}",
                tr!("sidebar-suggestion-switch-to-tab"),
                display_url(&suggestion.text)
            ),
            Kind::Search => String::new(),
            Kind::Bookmark | Kind::History => format!("— {}", display_url(&suggestion.text)),
        };
        Self {
            symbol,
            description,
            title: crate::ui::display_text(&title).into_owned(),
            detail: crate::ui::display_text(&detail).into_owned(),
        }
    }

    fn row(self) -> crate::swift_ui::contract::SuggestionRow {
        crate::swift_ui::contract::SuggestionRow {
            symbol: self.symbol.to_owned(),
            description: self.description,
            title: self.title,
            detail: self.detail,
        }
    }
}

/// URL without scheme, `www.` and trailing slash, for display.
pub fn display_url(url: &str) -> String {
    let url = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let url = url.strip_prefix("www.").unwrap_or(url);
    url.strip_suffix('/').unwrap_or(url).to_owned()
}

pub struct SuggestionsPopup {
    panel: Retained<NSPanel>,
    items: RefCell<Vec<Entry>>,
    selected: Cell<Option<usize>>,
    /// Text typed before selecting with ↑↓, restored when the selection is cleared.
    typed: RefCell<String>,
    swift: crate::swift_ui::SwiftView,
}

impl SuggestionsPopup {
    /// `swift` draws the rows.
    pub fn new(mtm: MainThreadMarker, swift: crate::swift_ui::SwiftView) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0)),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        keep_when_closed(&panel);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setHidesOnDeactivate(true);

        let effect = NSVisualEffectView::new(mtm);
        effect.setMaterial(color::FLOATING);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        effect.setWantsLayer(true);
        if let Some(layer) = effect.layer() {
            // SAFETY: Sets CALayer's cornerRadius (CGFloat) and masksToBounds (BOOL).
            unsafe {
                let _: () = msg_send![&*layer, setCornerRadius: CORNER_RADIUS];
                let _: () = msg_send![&*layer, setMasksToBounds: true];
            }
        }
        panel.setContentView(Some(&effect));

        let view = &swift.view;
        effect.addSubview(view);
        for constraint in [
            view.topAnchor()
                .constraintEqualToAnchor(&effect.topAnchor()),
            view.bottomAnchor()
                .constraintEqualToAnchor(&effect.bottomAnchor()),
            view.leadingAnchor()
                .constraintEqualToAnchor(&effect.leadingAnchor()),
            view.trailingAnchor()
                .constraintEqualToAnchor(&effect.trailingAnchor()),
        ] {
            constraint.setActive(true);
        }

        Self {
            panel,
            items: RefCell::new(Vec::new()),
            selected: Cell::new(None),
            typed: RefCell::new(String::new()),
            swift,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// Shows `items` below `anchor`, or hides the list when empty.
    pub fn show(&self, window: &NSWindow, anchor: &NSView, typed: &str, items: Vec<Entry>) {
        if items.is_empty() {
            self.hide();
            return;
        }
        crate::ui::match_appearance(&self.panel, window);
        typed.clone_into(&mut self.typed.borrow_mut());
        self.selected.set(None);

        let in_window = anchor.convertRect_toView(anchor.bounds(), None);
        let on_screen = window.convertRectToScreen(in_window);
        let width = on_screen.size.width;
        #[expect(
            clippy::cast_precision_loss,
            reason = "at most a dozen or so suggestions"
        )]
        let height = PADDING * 2.0 + ROW_HEIGHT * items.len() as f64;

        *self.items.borrow_mut() = items;
        self.draw();

        self.panel.setFrame_display(
            NSRect::new(
                NSPoint::new(on_screen.origin.x, on_screen.origin.y - GAP - height),
                NSSize::new(width, height),
            ),
            true,
        );
        if !self.panel.isVisible() || self.panel.parentWindow().is_none() {
            // SAFETY: Both windows are valid; `SuggestionsPopup` keeps owning the child panel.
            unsafe { window.addChildWindow_ordered(&self.panel, NSWindowOrderingMode::Above) };
        }
        self.panel.orderFront(None);
    }

    /// Sends the rows and the selection to the view.
    fn draw(&self) {
        self.swift.update(&crate::swift_ui::contract::Suggestions {
            rows: self
                .items
                .borrow()
                .iter()
                .map(|item| RowContent::of(item).row())
                .collect(),
            selected: self
                .selected
                .get()
                .and_then(|index| u32::try_from(index).ok()),
        });
    }

    pub fn hide(&self) {
        if let Some(parent) = self.panel.parentWindow() {
            parent.removeChildWindow(&self.panel);
        }
        self.panel.orderOut(None);
        self.selected.set(None);
    }

    /// Moves the selection by `delta` (−1 up, +1 down). Returns the selected URL, or the typed
    /// text when the selection is cleared.
    pub fn move_selection(&self, delta: isize) -> Option<String> {
        let count = self.items.borrow().len();
        if count == 0 {
            return None;
        }
        let next = match (self.selected.get(), delta > 0) {
            (None, true) => Some(0),
            (None, false) => Some(count - 1),
            (Some(i), true) if i + 1 < count => Some(i + 1),
            (Some(i), false) if i > 0 => Some(i - 1),
            // Moving past either end clears the selection.
            _ => None,
        };
        self.select(next);
        Some(match next {
            Some(i) => self.items.borrow()[i].text.clone(),
            None => self.typed.borrow().clone(),
        })
    }

    fn select(&self, index: Option<usize>) {
        self.selected.set(index);
        self.draw();
    }

    /// The row chosen with ↑↓, if the list is shown.
    pub fn selected_index(&self) -> Option<usize> {
        self.is_visible().then(|| self.selected.get()).flatten()
    }
}
