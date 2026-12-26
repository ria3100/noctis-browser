// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The snapshot of the window title and the address bar's buttons for the active tab, and drawing
//! only what changed since it was last drawn.

use objc2::DefinedClass;
use objc2_foundation::NSString;

use super::WindowController;
use super::address_bar::{BlockerButton, TranslateButton};
use crate::cocoa::WebViewExt;

/// What the window title and the address bar's buttons show for the active tab.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ToolbarSnapshot {
    pub(super) title: String,
    pub(super) security: Option<crate::security::Indicator>,
    pub(super) translate: TranslateButton,
    pub(super) blocker: Option<BlockerButton>,
    pub(super) password: bool,
    pub(super) popup: bool,
    pub(super) store: bool,
    pub(super) bookmark: Option<bool>,
}

/// The last drawn snapshot and its sequence number.
pub(super) struct ToolbarShown {
    seq: u64,
    snapshot: ToolbarSnapshot,
}

impl WindowController {
    /// `None` without an active page.
    pub(super) fn toolbar_snapshot(&self) -> Option<ToolbarSnapshot> {
        let web_view = self.active_web_view()?;
        let title = web_view
            .page_title()
            .map(|t| t.to_string())
            .filter(|t| !t.is_empty());
        Some(ToolbarSnapshot {
            title: crate::ui::display_text(title.as_deref().unwrap_or(crate::app::APP_NAME))
                .into_owned(),
            security: self.security_button_state(),
            translate: self.translate_button_state(),
            blocker: self.blocker_button_state(),
            password: self.password_button_shown(),
            popup: self.popup_button_shown(),
            store: self.store_button_shown(),
            bookmark: self.bookmark_button_state(),
        })
    }

    /// Draws the parts of `snapshot` that differ from what is shown; an older snapshot is dropped.
    pub(super) fn draw_toolbar(&self, seq: u64, snapshot: ToolbarSnapshot) {
        {
            let shown = self.ivars().toolbar_shown.borrow();
            if shown.as_ref().is_some_and(|shown| shown.seq >= seq) {
                return;
            }
        }
        self.draw_swift_address_bar(&snapshot);
        *self.ivars().toolbar_shown.borrow_mut() = Some(ToolbarShown { seq, snapshot });
        self.refresh_window_title();
    }

    /// Titles the window after the settings pane while settings are open, else after the page.
    pub(super) fn refresh_window_title(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let title = self.settings_window_title().unwrap_or_else(|| {
            let shown = self.ivars().toolbar_shown.borrow();
            shown.as_ref().map_or_else(
                || crate::app::APP_NAME.to_owned(),
                |shown| shown.snapshot.title.clone(),
            )
        });
        let title = NSString::from_str(&title);
        if *window.title() != *title {
            window.setTitle(&title);
        }
    }

    /// Records a part drawn on its own (outside `draw_toolbar`), so the next diff compares with
    /// what is on screen.
    pub(super) fn note_toolbar_drawn(&self, update: impl FnOnce(&mut ToolbarSnapshot)) {
        let snapshot = {
            let mut shown = self.ivars().toolbar_shown.borrow_mut();
            shown.as_mut().map(|shown| {
                update(&mut shown.snapshot);
                shown.snapshot.clone()
            })
        };
        if let Some(snapshot) = snapshot {
            self.draw_swift_address_bar(&snapshot);
        }
    }
}
