// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which buttons a narrow window's toolbar has room for, and the address bar's width beside them.
//!
//! The address bar gives way first, down to its smallest width. Then buttons go into the menu of
//! the last button, which becomes "»"; the sidebar button, back and the address bar always show.
//! Nothing is left to the toolbar's own overflow, whose menu cannot run what is in it.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSMenu, NSMenuItem};

use super::WindowController;
use super::address_bar::{ADDRESS_BAR_MAX_WIDTH, ADDRESS_BAR_MIN_WIDTH};
use super::toolbar::{ITEM_FORWARD, ITEM_RELOAD};
use super::toolbar_button::TOOLBAR_BUTTON_SIZE;
use crate::cocoa::{TargetAction, menu_item};
use crate::ui::symbol_image;

/// From the window's edge to the first item, past the window's buttons.
const LEADING: f64 = 89.0;
/// From the last item to the window's edge.
const TRAILING: f64 = 11.0;
/// The most the toolbar leaves between items.
const ITEM_GAP: f64 = 16.0;
/// Room for the toolbar rounding a little differently.
const SLACK: f64 = 4.0;
/// Marks the items of the "…" menu that stand for buttons without room.
const OVERFLOW_TAG: isize = 1;

/// The buttons that can go, in the order they do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Dropped {
    Nothing,
    Extensions,
    Downloads,
    Chat,
    Reload,
    Forward,
}

impl Dropped {
    const ALL: [Self; 6] = [
        Self::Nothing,
        Self::Extensions,
        Self::Downloads,
        Self::Chat,
        Self::Reload,
        Self::Forward,
    ];

    /// Whether `button` went when everything up to `self` did.
    pub(super) fn includes(self, button: Self) -> bool {
        self as usize >= button as usize
    }
}

/// The widths of what the toolbar holds; `None` for what does not apply.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Items {
    /// The sidebar button and back.
    pub(super) navigation: f64,
    /// Forward and reload each, with the space before them.
    pub(super) page_button: f64,
    pub(super) extensions: Option<f64>,
    pub(super) downloads: bool,
    pub(super) chat: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct ToolbarFit {
    pub(super) dropped: Dropped,
    pub(super) address: f64,
}

impl Default for ToolbarFit {
    fn default() -> Self {
        Self {
            dropped: Dropped::Nothing,
            address: ADDRESS_BAR_MAX_WIDTH,
        }
    }
}

impl Items {
    /// The width of the buttons after the address bar and the gaps before each, with `dropped` gone.
    fn after_address(&self, dropped: Dropped) -> f64 {
        let button = |shown: bool| shown.then_some(TOOLBAR_BUTTON_SIZE);
        [
            self.extensions
                .filter(|_| !dropped.includes(Dropped::Extensions)),
            button(self.downloads && !dropped.includes(Dropped::Downloads)),
            button(self.chat && !dropped.includes(Dropped::Chat)),
            button(true),
        ]
        .into_iter()
        .flatten()
        .map(|width| ITEM_GAP + width)
        .sum()
    }

    fn address_room(&self, width: f64, dropped: Dropped) -> f64 {
        let page_buttons = [Dropped::Forward, Dropped::Reload]
            .into_iter()
            .filter(|button| !dropped.includes(*button))
            .map(|_| self.page_button)
            .sum::<f64>();
        width
            - LEADING
            - self.navigation
            - page_buttons
            - ITEM_GAP
            - self.after_address(dropped)
            - TRAILING
            - SLACK
    }

    /// What a window `width` wide has room for.
    pub(super) fn fit(&self, width: f64) -> ToolbarFit {
        let dropped = Dropped::ALL
            .into_iter()
            .find(|dropped| self.address_room(width, *dropped) >= ADDRESS_BAR_MIN_WIDTH)
            .unwrap_or(Dropped::Forward);
        ToolbarFit {
            dropped,
            address: self
                .address_room(width, dropped)
                .clamp(ADDRESS_BAR_MIN_WIDTH, ADDRESS_BAR_MAX_WIDTH)
                .floor(),
        }
    }
}

impl WindowController {
    /// Shows the buttons the window has room for and sizes the address bar.
    pub(super) fn fit_toolbar(&self) {
        let Some(width) = self.ivars().window.get().map(|w| w.frame().size.width) else {
            return;
        };
        let Some(items) = self.toolbar_items() else {
            return;
        };
        let fit = items.fit(width);
        if self.toolbar_fit().replace(fit) == fit {
            return;
        }
        if let Some(holder) = self.ivars().address_holder.get() {
            holder.width.setConstant(fit.address);
        }
        self.refresh_swift_navigation();
        self.refresh_toolbar_overflow();
        self.refresh_extension_buttons();
        self.refresh_downloads_button();
        self.refit_address_icons();
    }

    /// Shows the address bar's buttons its new width has room for.
    pub(super) fn refit_address_icons(&self) {
        self.note_toolbar_drawn(|_| {});
    }

    /// Whether the toolbar has no room for `button`.
    pub(super) fn toolbar_drops(&self, button: Dropped) -> bool {
        self.toolbar_fit().get().dropped.includes(button)
    }

    /// Where the buttons after the address bar start in a window `width` wide; `None` with only
    /// the last button.
    pub(super) fn toolbar_trailing_start(&self, width: f64) -> Option<f64> {
        let dropped = self.toolbar_fit().get().dropped;
        let used = self.toolbar_items()?.after_address(dropped) - ITEM_GAP;
        (used > TOOLBAR_BUTTON_SIZE).then_some(width - TRAILING - used)
    }

    /// Whether some button is only in the last button's menu.
    pub(super) fn toolbar_overflows(&self) -> bool {
        self.toolbar_items().is_some_and(|items| {
            let page_buttons = !self.split_buttons_shown();
            (items.extensions.is_some() && self.toolbar_drops(Dropped::Extensions))
                || (items.downloads && self.toolbar_drops(Dropped::Downloads))
                || (items.chat && self.toolbar_drops(Dropped::Chat))
                || (page_buttons && self.toolbar_drops(Dropped::Reload))
        })
    }

    /// Puts the buttons without room at the top of the "…" menu.
    pub(super) fn fill_toolbar_overflow(&self, menu: &NSMenu) {
        for item in &menu.itemArray() {
            if item.tag() == OVERFLOW_TAG {
                menu.removeItem(&item);
            }
        }
        let items = self.overflow_items();
        let end = (!items.is_empty()).then(|| NSMenuItem::separatorItem(self.mtm()));
        for (index, item) in (0..).zip(items.iter().chain(end.iter())) {
            item.setTag(OVERFLOW_TAG);
            menu.insertItem_atIndex(item, index);
        }
    }

    /// Downloads are not here: the menu has its own item for them.
    fn overflow_items(&self) -> Vec<Retained<NSMenuItem>> {
        let mtm = self.mtm();
        let entry = |title: &str, symbol: &str, action| {
            let item = menu_item(mtm, title, action, "");
            item.setImage(symbol_image(symbol, title).as_deref());
            if let Some(action) = action {
                item.set_target_action(self, action);
            }
            item
        };
        let mut items = Vec::new();
        if !self.split_buttons_shown() {
            if self.toolbar_drops(Dropped::Forward) {
                let item = entry(
                    &tr!("window-forward"),
                    "chevron.right",
                    Some(sel!(goForward:)),
                );
                item.setEnabled(self.toolbar_button_state(ITEM_FORWARD).0);
                items.push(item);
            }
            if self.toolbar_drops(Dropped::Reload) {
                let (enabled, look) = self.toolbar_button_state(ITEM_RELOAD);
                let (symbol, title) =
                    look.unwrap_or_else(|| ("arrow.clockwise", tr!("window-reload")));
                let item = entry(&title, symbol, Some(sel!(reloadOrStop:)));
                item.setEnabled(enabled);
                items.push(item);
            }
        }
        if !self.is_private() && self.toolbar_drops(Dropped::Chat) {
            let title = if self.chat_visible() {
                tr!("window-agent-close")
            } else {
                tr!("window-agent-open")
            };
            items.push(entry(
                &title,
                super::toolbar::CHAT_SYMBOL,
                Some(sel!(toggleChat:)),
            ));
        }
        if self.toolbar_drops(Dropped::Extensions) && !self.current_extensions().is_empty() {
            let (symbol, _) = self.extensions_menu_symbol();
            let item = entry(&tr!("extensions-toolbar"), symbol, None);
            let list = NSMenu::new(mtm);
            self.fill_extensions_menu(&list);
            item.setSubmenu(Some(&list));
            items.push(item);
        }
        items
    }
}

#[cfg(test)]
mod tests {
    use super::{Dropped, Items};
    use crate::window::address_bar::{ADDRESS_BAR_MAX_WIDTH, ADDRESS_BAR_MIN_WIDTH};

    const PLAIN: Items = Items {
        navigation: 62.0,
        page_button: 31.0,
        extensions: None,
        downloads: false,
        chat: true,
    };

    #[test]
    fn a_wide_window_shows_everything_beside_the_widest_address_bar() {
        let fit = PLAIN.fit(1000.0);
        assert_eq!(fit.dropped, Dropped::Nothing);
        assert!((fit.address - ADDRESS_BAR_MAX_WIDTH).abs() < 0.5);
    }

    #[test]
    fn the_address_bar_gives_way_before_any_button() {
        let fit = PLAIN.fit(700.0);
        assert_eq!(fit.dropped, Dropped::Nothing);
        assert!(fit.address > ADDRESS_BAR_MIN_WIDTH && fit.address < ADDRESS_BAR_MAX_WIDTH);
    }

    #[test]
    fn the_smallest_window_keeps_forward_and_a_readable_address() {
        let fit = PLAIN.fit(500.0);
        assert_eq!(fit.dropped, Dropped::Reload);
        assert!(fit.address >= ADDRESS_BAR_MIN_WIDTH);
    }

    #[test]
    fn extensions_go_first_and_forward_last() {
        let full = Items {
            extensions: Some(122.0),
            downloads: true,
            ..PLAIN
        };
        let mut last = Dropped::Nothing;
        for width in (300..1200).rev().map(f64::from) {
            let fit = full.fit(width);
            assert!(fit.dropped as usize >= last as usize, "at {width}");
            assert!(fit.address >= ADDRESS_BAR_MIN_WIDTH);
            last = fit.dropped;
        }
        assert_eq!(last, Dropped::Forward);
        assert_eq!(full.fit(500.0).dropped, PLAIN.fit(500.0).dropped);
        assert_eq!(full.fit(700.0).dropped, Dropped::Extensions);
    }
}
