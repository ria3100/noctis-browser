// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a window shows, kept apart from the views that show it, so decisions do not read it
//! back from views and another set of views can be drawn from it.

use std::cell::{Cell, RefCell};

use objc2::DefinedClass;

use super::TabId;

#[derive(Default)]
pub(super) struct WindowState {
    find_bar_open: Cell<bool>,
    /// The shown tabs with nothing loaded, each covered by its new tab page.
    new_tab_pages: RefCell<Vec<TabId>>,
}

impl WindowState {
    pub(super) fn find_bar_open(&self) -> bool {
        self.find_bar_open.get()
    }

    pub(super) fn shows_new_tab_page(&self, tab: TabId) -> bool {
        self.new_tab_pages.borrow().contains(&tab)
    }
}

impl super::WindowController {
    pub(super) fn set_find_bar_open(&self, open: bool) {
        self.ivars().state.find_bar_open.set(open);
        if !open {
            // Searches still on their way are dropped, so they can't mark again.
            self.ivars()
                .find_generation
                .set(self.ivars().find_generation.get() + 1);
            self.ivars().find_avoids.set(None);
            self.remove_find_marks();
        }
        self.draw_find_bar();
    }

    pub(super) fn set_new_tab_pages(&self, tabs: Vec<TabId>) {
        for page in self.ivars().new_tab_pages.borrow().iter() {
            page.view().setHidden(!tabs.contains(&page.tab()));
        }
        self.ivars().state.new_tab_pages.replace(tabs);
    }
}
