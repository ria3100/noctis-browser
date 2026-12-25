// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar bookmark star and the Bookmarks menu.

use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSColor, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

use crate::library;
use crate::menu::{BOOKMARKS_MENU_FIXED_ITEMS, BOOKMARKS_MENU_LIMIT};
use crate::ui::symbol_image;
use crate::ui::tokens::color;
use crate::window::WindowController;
use crate::window::sidebar::default_favicon;

impl WindowController {
    /// Updates the address bar star for whether the current page is bookmarked.
    pub(crate) fn refresh_bookmark_button(&self) {
        let state = self.bookmark_button_state();
        self.draw_bookmark_button(state);
        self.note_toolbar_drawn(|s| s.bookmark = state);
    }

    /// Whether the page is bookmarked, if it can be.
    pub(super) fn bookmark_button_state(&self) -> Option<bool> {
        let url = self
            .current_page()
            .map(|(url, _)| url)
            .filter(|url| library::is_bookmarkable(url) && !self.settings_visible())?;
        Some(
            self.library_profile()
                .is_some_and(|profile| library::is_bookmarked(&profile, &url)),
        )
    }

    pub(super) fn draw_bookmark_button(&self, state: Option<bool>) {
        let Some(button) = self.ivars().bookmark_button.get() else {
            return;
        };
        let Some(bookmarked) = state else {
            button.setHidden(true);
            return;
        };
        let (symbol, label) = if bookmarked {
            ("star.fill", tr!("sidebar-bookmark-remove"))
        } else {
            ("star", tr!("sidebar-bookmark-add"))
        };
        button.setImage(symbol_image(symbol, &label).as_deref());
        button.setToolTip(Some(&NSString::from_str(&label)));
        let tint = if bookmarked {
            NSColor::systemYellowColor()
        } else {
            color::secondary_text()
        };
        button.setContentTintColor(Some(&tint));
        button.setHidden(false);
    }

    /// Repopulates the menu bar Bookmarks menu before it opens.
    pub(crate) fn rebuild_bookmarks_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        while menu.numberOfItems() > BOOKMARKS_MENU_FIXED_ITEMS {
            menu.removeItemAtIndex(BOOKMARKS_MENU_FIXED_ITEMS);
        }
        let Some(profile) = self.library_profile() else {
            return;
        };
        if let Some(toggle) = menu.itemAtIndex(0) {
            let bookmarked = self
                .current_page()
                .is_some_and(|(url, _)| library::is_bookmarked(&profile, &url));
            toggle.setTitle(&NSString::from_str(&if bookmarked {
                tr!("sidebar-bookmark-remove-page")
            } else {
                tr!("sidebar-bookmark-add-page")
            }));
        }
        let bookmarks = library::bookmarks(&profile);
        if bookmarks.is_empty() {
            let empty = NSMenuItem::new(mtm);
            empty.setTitle(&NSString::from_str(&tr!("sidebar-bookmarks-empty")));
            empty.setEnabled(false);
            menu.addItem(&empty);
            return;
        }
        for bookmark in bookmarks.into_iter().take(BOOKMARKS_MENU_LIMIT) {
            let title = if bookmark.title.is_empty() {
                bookmark.url.clone()
            } else {
                bookmark.title.clone()
            };
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, sel!(openBookmark:));
            set_represented_object(&item, &NSString::from_str(&bookmark.url));
            item.setToolTip(Some(&NSString::from_str(&bookmark.url)));
            let icon = crate::favicon_cache::icon(&profile, &bookmark.url);
            item.setImage(Some(&icon.unwrap_or_else(default_favicon)));
            menu.addItem(&item);
        }
    }
}
