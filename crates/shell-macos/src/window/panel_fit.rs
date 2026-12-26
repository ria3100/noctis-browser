// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! How the sidebar and the agent column share a window with its page.
//!
//! A window too narrow for the page beside the sidebar at its own width shows the sidebar compact,
//! and the agent column narrower if the page still lacks room. The column, which each tab opens for
//! itself, never decides the sidebar's form. This changes only what is on screen: what the user has
//! open, its widths and a compact sidebar they chose, which are saved, stay as they are.

use std::cell::Cell;

use objc2::DefinedClass;
use objc2::Message;
use objc2_app_kit::{NSEvent, NSEventType, NSTextView};

use super::WindowController;
use super::layout::PAGE_MARGIN;
use super::settings_window::chat_width_beside_settings;
use super::sidebar::{SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH};
use crate::chat::{CHAT_DEFAULT_WIDTH, CHAT_MIN_WIDTH};

/// The agent column and a sidebar the user expanded leave the page this much.
const MIN_PAGE_WIDTH: f64 = 240.0;
/// A page that would be narrower than this without the agent column makes the sidebar compact: it
/// has room for the standard column.
const ROOMY_PAGE_WIDTH: f64 = MIN_PAGE_WIDTH + CHAT_DEFAULT_WIDTH + PAGE_MARGIN;
/// Page width beyond the limit before the sidebar expands or the agent column returns, so that it
/// does not flicker at the edge.
const RETURN_ROOM: f64 = 12.0;
/// How far a press on a panel's drag handle can be from the panel's edge.
pub(super) const DRAG_TOLERANCE: f64 = PAGE_MARGIN + super::sidebar::SIDEBAR_DIVIDER_WIDTH;

/// What the user has open.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Wish {
    /// The sidebar's own width, compact or as dragged.
    sidebar: f64,
    sidebar_hidden: bool,
    /// The agent column's width.
    chat: Option<f64>,
    /// The user expanded the sidebar where it would be compact, so the agent column makes room.
    expanded: bool,
}

/// What must not change now.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Held {
    /// Whether the sidebar that stays as it is, is compact.
    sidebar: Option<bool>,
    chat: bool,
}

/// What the window's width took away, which needs `RETURN_ROOM` to return.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Taken {
    /// The sidebar's own width.
    sidebar: bool,
    /// The agent column.
    chat: bool,
}

/// What the panels show as.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Fit {
    /// The sidebar's width, also while it is hidden.
    pub(super) sidebar: f64,
    pub(super) sidebar_hidden: bool,
    /// The agent column's width; `None` if not shown.
    pub(super) chat: Option<f64>,
}

impl Fit {
    fn compact(self) -> bool {
        self.sidebar <= SIDEBAR_COMPACT_WIDTH
    }
}

#[derive(Clone, Copy)]
struct Last {
    wish: Wish,
    held: Held,
    fit: Fit,
}

/// The user expanded the sidebar where there is not enough room for it.
#[derive(Clone, Copy)]
struct Expanded {
    /// The user had chosen the compact sidebar.
    was_compact: bool,
}

#[derive(Default)]
pub(super) struct PanelFit {
    /// Until the window has room for the sidebar.
    expanded: Cell<Option<Expanded>>,
    /// The mouse button went down in the sidebar and is not up yet.
    sidebar_pressed: Cell<bool>,
    /// The edge of a panel is being dragged.
    resizing: Cell<bool>,
    /// The user changed the sidebar since the last layout, so it shows that way at once.
    sidebar_asked: Cell<bool>,
    /// As `sidebar_asked`, for opening the agent column.
    chat_asked: Cell<bool>,
    /// The last layout.
    last: Cell<Option<Last>>,
}

/// The page's width beside panels of the given widths in a window `width` wide.
fn page_width(width: f64, sidebar: Option<f64>, chat: Option<f64>) -> f64 {
    width
        - PAGE_MARGIN
        - sidebar.unwrap_or(PAGE_MARGIN)
        - chat.map_or(0.0, |chat| chat + PAGE_MARGIN)
}

/// `panel` made narrower by what the page `page` wide lacks, but not below `min`.
fn give_way(panel: f64, page: f64, min: f64) -> f64 {
    (panel + (page - MIN_PAGE_WIDTH).min(0.0)).max(min.min(panel))
}

fn fit(width: f64, wish: Wish, held: Held, taken: Taken) -> Fit {
    let page = |sidebar, chat| page_width(width, sidebar, chat);
    let narrowed_chat = |sidebar| {
        wish.chat
            .map(|chat| give_way(chat, page(sidebar, Some(chat)), CHAT_MIN_WIDTH))
    };
    if wish.sidebar_hidden {
        let shown = Wish {
            sidebar_hidden: false,
            ..wish
        };
        return Fit {
            sidebar_hidden: true,
            chat: narrowed_chat(None),
            ..fit(width, shown, held, taken)
        };
    }
    let beside = |sidebar| Fit {
        sidebar,
        sidebar_hidden: false,
        chat: narrowed_chat(Some(sidebar)),
    };
    let own = beside(wish.sidebar);
    let compact = beside(SIDEBAR_COMPACT_WIDTH);
    let limit = |least: f64, taken| least + if taken { RETURN_ROOM } else { 0.0 };
    let narrowed_sidebar = |chat| {
        give_way(
            wish.sidebar,
            page(Some(wish.sidebar), chat),
            SIDEBAR_MIN_WIDTH,
        )
    };
    if own.compact() {
        return own;
    }
    if wish.expanded {
        let least_chat = wish.chat.map(|chat| chat.min(CHAT_MIN_WIDTH));
        if page(Some(wish.sidebar), least_chat) >= limit(MIN_PAGE_WIDTH, taken.chat) {
            return own;
        }
        if !held.chat {
            return Fit {
                sidebar: narrowed_sidebar(None),
                chat: None,
                ..own
            };
        }
    }
    match held.sidebar {
        Some(false) => Fit {
            sidebar: narrowed_sidebar(own.chat),
            ..own
        },
        None if page(Some(wish.sidebar), None) >= limit(ROOMY_PAGE_WIDTH, taken.sidebar) => own,
        _ => compact,
    }
}

/// The widest a panel can be dragged to in a window `width` wide with a panel `other` wide (its
/// margins included) on the other side.
fn room(width: f64, other: f64) -> f64 {
    width - PAGE_MARGIN - other - MIN_PAGE_WIDTH
}

impl WindowController {
    fn window_width(&self) -> Option<f64> {
        let root = self.ivars().window.get()?.contentView()?;
        Some(root.bounds().size.width)
    }

    fn wish(&self) -> Wish {
        let ivars = self.ivars();
        Wish {
            sidebar: if ivars.sidebar_compact.get() {
                SIDEBAR_COMPACT_WIDTH
            } else {
                ivars.sidebar_width.get()
            },
            sidebar_hidden: ivars.sidebar_hidden.get(),
            chat: ivars.chat_visible.get().then(|| ivars.chat_width.get()),
            expanded: ivars.panel_fit.expanded.get().is_some(),
        }
    }

    /// Whether a tab or header is pressed or dragged in the sidebar, or a name edited.
    fn sidebar_in_use(&self) -> bool {
        let ivars = self.ivars();
        if ivars.panel_fit.sidebar_pressed.get() || ivars.tab_drag.borrow().is_some() {
            return true;
        }
        let editor = ivars
            .window
            .get()
            .and_then(|window| window.firstResponder())
            .and_then(|responder| responder.downcast::<NSTextView>().ok());
        match (editor, ivars.sidebar.get()) {
            (Some(editor), Some(sidebar)) => editor.isDescendantOf(sidebar),
            _ => false,
        }
    }

    /// Whether the agent column shows a confirmation.
    fn chat_asks(&self) -> bool {
        self.chat_panel()
            .and_then(|panel| panel.session())
            .is_some_and(crate::agent::session_awaits_approval)
    }

    fn held(&self, shown: Option<Fit>) -> Held {
        let Some(shown) = shown else {
            return Held::default();
        };
        let state = &self.ivars().panel_fit;
        let in_use = !shown.sidebar_hidden
            && !state.sidebar_asked.get()
            && (state.resizing.get() || self.sidebar_in_use());
        Held {
            sidebar: in_use.then(|| shown.compact()),
            chat: shown.chat.is_some() && self.chat_asks(),
        }
    }

    /// What the panels have room for now.
    pub(super) fn panel_fit(&self) -> Fit {
        let state = &self.ivars().panel_fit;
        let mut wish = self.wish();
        let last = state.last.get();
        let shown = last.map(|last| last.fit);
        let Some(width) = self.window_width() else {
            return Fit {
                sidebar: wish.sidebar,
                sidebar_hidden: wish.sidebar_hidden,
                chat: wish.chat,
            };
        };
        let folded = shown.is_some_and(|shown| shown.chat.is_none());
        // A folded column waits for the end of the drag.
        if state.resizing.get() && folded {
            wish.chat = None;
        }
        let taken = last.map_or_else(Taken::default, |last| Taken {
            sidebar: last.fit.compact() && !state.sidebar_asked.get(),
            chat: folded
                && last.wish.chat == wish.chat
                && last.wish.expanded == wish.expanded
                && !state.chat_asked.get(),
        });
        let fit = fit(width, wish, self.held(shown), taken);
        if !self.settings_visible() {
            return fit;
        }
        // Settings cover the sidebar and make their own room beside the agent column.
        Fit {
            chat: wish
                .chat
                .filter(|_| !(wish.expanded && folded))
                .map(|chat| chat_width_beside_settings(width, chat)),
            ..fit
        }
    }

    pub(crate) fn sidebar_shown(&self) -> bool {
        !self.ivars().sidebar_hidden.get()
    }

    /// Whether the sidebar shows icons only, by the user's choice or for lack of room.
    pub(super) fn sidebar_shows_compact(&self) -> bool {
        self.panel_fit().compact()
    }

    /// Whether the agent column is open and has room.
    pub(crate) fn chat_visible(&self) -> bool {
        self.panel_fit().chat.is_some()
    }

    /// Whether a confirmation in the agent column leaves no room to expand the sidebar.
    pub(super) fn question_needs_room(&self) -> bool {
        let ivars = self.ivars();
        let held = self.held(ivars.panel_fit.last.get().map(|last| last.fit));
        let wish = Wish {
            sidebar: ivars.sidebar_width.get(),
            sidebar_hidden: false,
            expanded: true,
            ..self.wish()
        };
        let held = Held {
            sidebar: None,
            ..held
        };
        held.chat
            && self
                .window_width()
                .is_some_and(|width| fit(width, wish, held, Taken::default()).compact())
    }

    /// The page's width beside the expanded sidebar, without the agent column.
    fn page_beside_expanded(&self) -> f64 {
        page_width(
            self.window_width().unwrap_or(f64::INFINITY),
            Some(self.ivars().sidebar_width.get()),
            None,
        )
    }

    /// Whether the expanded sidebar leaves the page too little room.
    fn sidebar_crowds_page(&self) -> bool {
        self.page_beside_expanded() < ROOMY_PAGE_WIDTH
    }

    /// The user changed the sidebar: it shows that way at once.
    pub(super) fn note_sidebar_choice(&self) {
        self.ivars().panel_fit.sidebar_asked.set(true);
    }

    /// The user opens the agent column: a sidebar they expanded gives way if both do not fit.
    pub(super) fn make_room_for_chat(&self) {
        let ivars = self.ivars();
        let page = page_width(
            self.window_width().unwrap_or(f64::INFINITY),
            Some(ivars.sidebar_width.get()),
            Some(ivars.chat_width.get().min(CHAT_MIN_WIDTH)),
        );
        if page < MIN_PAGE_WIDTH {
            self.end_expanded_sidebar();
        }
        ivars.panel_fit.chat_asked.set(true);
    }

    /// The user expands the sidebar; in a narrow window only until it has room.
    pub(super) fn expand_sidebar(&self) {
        let ivars = self.ivars();
        let was_compact = ivars.sidebar_compact.replace(false);
        let expanded = &ivars.panel_fit.expanded;
        if expanded.get().is_none() && self.sidebar_crowds_page() {
            expanded.set(Some(Expanded { was_compact }));
        }
        self.note_sidebar_choice();
    }

    /// The user makes the sidebar compact; in a narrow window that only undoes `expand_sidebar`.
    pub(super) fn compact_sidebar(&self) {
        self.end_expanded_sidebar();
        if !self.sidebar_crowds_page() {
            self.ivars().sidebar_compact.set(true);
        }
        self.note_sidebar_choice();
    }

    /// Leaves the sidebar to the window's width again.
    pub(super) fn end_expanded_sidebar(&self) {
        let ivars = self.ivars();
        if let Some(expanded) = ivars.panel_fit.expanded.take()
            && expanded.was_compact
        {
            ivars.sidebar_compact.set(true);
            self.save_sidebar_width();
        }
    }

    /// Decides what the panels have room for and lays them out if that changed.
    pub(crate) fn refit_panels(&self) {
        let last = self.ivars().panel_fit.last.get();
        if last.is_some_and(|last| last.fit != self.panel_fit()) {
            self.layout_content();
        }
    }

    /// Decides again once what is happening now is over, if it kept the sidebar.
    pub(super) fn refit_held_sidebar(&self) {
        let last = self.ivars().panel_fit.last.get();
        if last.is_none_or(|last| last.held.sidebar.is_none()) {
            return;
        }
        let this = objc2::rc::Weak::from_retained(&self.retain());
        crate::cocoa::after(0.0, move || {
            if let Some(this) = this.load() {
                this.refit_panels();
            }
        });
    }

    /// The expanded sidebar has room, so the next lack of it is decided anew.
    fn forget_expanded_sidebar(&self) {
        if self.page_beside_expanded() >= ROOMY_PAGE_WIDTH + RETURN_ROOM {
            self.ivars().panel_fit.expanded.set(None);
        }
    }

    /// What to lay the panels out as. `None` when that is done: what the window's size alone
    /// changes is animated.
    pub(super) fn settle_panels(&self) -> Option<Fit> {
        let state = &self.ivars().panel_fit;
        self.forget_expanded_sidebar();
        let last = state.last.get();
        let fit = self.panel_fit();
        if fit.compact() {
            // A confirmation took its room; the answer does not expand it again.
            self.end_expanded_sidebar();
        }
        let wish = self.wish();
        let held = self.held(last.map(|last| last.fit));
        state.last.set(Some(Last { wish, held, fit }));
        let asked = state.sidebar_asked.replace(false) | state.chat_asked.replace(false);
        let Some(last) = last else {
            return Some(fit);
        };
        let form_changes = last.fit.compact() != fit.compact();
        if !form_changes
            && last.fit.sidebar_hidden == fit.sidebar_hidden
            && last.fit.chat.is_some() == fit.chat.is_some()
        {
            return Some(fit);
        }
        self.panels_changed(last.fit, fit);
        let unasked = Wish {
            expanded: wish.expanded,
            ..last.wish
        };
        let by_itself = !asked && unasked == wish;
        let window_shows = self.ivars().window.get().is_some_and(|w| w.isVisible());
        if by_itself && window_shows {
            self.animate_sidebar();
            return None;
        }
        if form_changes {
            self.refresh_swift_sidebar();
            self.refresh_swift_private_new_tab_row();
            self.refresh_space_strip();
        }
        Some(fit)
    }

    /// Updates what depends on whether the panels show, before they move.
    fn panels_changed(&self, before: Fit, fit: Fit) {
        let ivars = self.ivars();
        if before.sidebar_hidden != fit.sidebar_hidden {
            self.refresh_swift_navigation();
            if fit.sidebar_hidden
                && let Some(view) = ivars.sidebar.get()
                && self.has_focus_in(view)
            {
                self.return_focus(None, true);
            }
        }
        if before.chat.is_some() != fit.chat.is_some() {
            self.refresh_chat_button();
            let Some(panel) = ivars.chat_panel.get() else {
                return;
            };
            if fit.chat.is_some() {
                panel.view().setHidden(false);
            } else if ivars.chat_visible.get() {
                let saved = ivars.chat_focus.take();
                if self.has_focus_in(panel.view()) {
                    self.return_focus(saved, true);
                }
            }
        }
    }

    /// A panel's edge is dragged: what the drag does not change stays as it is.
    pub(super) fn begin_panel_resize(&self) {
        self.ivars().panel_fit.resizing.set(true);
    }

    pub(super) fn end_panel_resize(&self) {
        self.ivars().panel_fit.resizing.set(false);
        self.refit_panels();
    }

    /// The widest the sidebar can be dragged to. The agent column narrows only if it already did,
    /// or if the sidebar could not expand otherwise.
    pub(super) fn sidebar_room(&self) -> f64 {
        let width = self.window_width().unwrap_or(f64::INFINITY);
        let Some(shown) = self.panel_fit().chat else {
            return room(width, 0.0);
        };
        let own = self.ivars().chat_width.get();
        let beside_own = room(width, own + PAGE_MARGIN);
        if shown < own || beside_own < SIDEBAR_MIN_WIDTH {
            room(width, own.min(CHAT_MIN_WIDTH) + PAGE_MARGIN)
        } else {
            beside_own
        }
    }

    /// The widest the agent column can be dragged to.
    pub(super) fn chat_room(&self) -> f64 {
        let fit = self.panel_fit();
        let sidebar = if fit.sidebar_hidden {
            PAGE_MARGIN
        } else {
            fit.sidebar
        };
        room(
            self.window_width().unwrap_or(f64::INFINITY),
            sidebar + PAGE_MARGIN,
        )
    }

    /// Notes a press in the sidebar, which keeps it as it is until the button is up.
    pub(super) fn note_sidebar_press(&self, event: &NSEvent) {
        if event.r#type() != NSEventType::LeftMouseDown {
            return;
        }
        let pressed = self.ivars().sidebar.get().is_some_and(|sidebar| {
            let point = sidebar.convertPoint_fromView(event.locationInWindow(), None);
            sidebar.mouse_inRect(point, sidebar.bounds())
        });
        self.ivars().panel_fit.sidebar_pressed.set(pressed);
    }

    /// After `event` was handled: the press is over with the button up, which a view that tracks
    /// the mouse itself may have taken.
    pub(super) fn note_sidebar_release(&self, event: &NSEvent) {
        let pressed = &self.ivars().panel_fit.sidebar_pressed;
        let up = match event.r#type() {
            NSEventType::LeftMouseUp => true,
            NSEventType::LeftMouseDown => NSEvent::pressedMouseButtons() & 1 == 0,
            _ => false,
        };
        if up && pressed.replace(false) {
            self.refit_held_sidebar();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Fit, Held, MIN_PAGE_WIDTH, RETURN_ROOM, ROOMY_PAGE_WIDTH, Taken, Wish, fit, page_width,
    };
    use crate::chat::CHAT_MIN_WIDTH;
    use crate::window::sidebar::{SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH};

    const COMPACT: f64 = SIDEBAR_COMPACT_WIDTH;
    const HOLD_CHAT: Held = Held {
        sidebar: None,
        chat: true,
    };

    fn wish(sidebar: f64, chat: Option<f64>) -> Wish {
        Wish {
            sidebar,
            chat,
            ..Wish::default()
        }
    }

    fn expanded(sidebar: f64, chat: Option<f64>) -> Wish {
        Wish {
            expanded: true,
            ..wish(sidebar, chat)
        }
    }

    fn hold_sidebar(compact: bool) -> Held {
        Held {
            sidebar: Some(compact),
            chat: false,
        }
    }

    fn hold(width: f64, wish: Wish, held: Held) -> Fit {
        fit(width, wish, held, Taken::default())
    }

    fn free(width: f64, wish: Wish) -> Fit {
        hold(width, wish, Held::default())
    }

    /// As laid out after `before`.
    fn after(before: Fit, width: f64, wish: Wish) -> Fit {
        let taken = Taken {
            sidebar: before.compact(),
            chat: before.chat.is_none(),
        };
        fit(width, wish, Held::default(), taken)
    }

    fn shown(sidebar: f64, chat: Option<f64>) -> Fit {
        Fit {
            sidebar,
            sidebar_hidden: false,
            chat,
        }
    }

    #[test]
    fn a_narrow_window_makes_the_sidebar_compact_with_or_without_the_agent_column() {
        for chat in [None, Some(280.0), Some(360.0), Some(640.0)] {
            let at = |width, sidebar| free(width, wish(sidebar, chat)).sidebar;
            assert_eq!(at(856.0, 240.0), 240.0);
            assert_eq!(at(855.0, 240.0), COMPACT);
            assert_eq!(at(500.0, 240.0), COMPACT);
            assert_eq!(at(1096.0, 480.0), 480.0);
            assert_eq!(at(1095.0, 480.0), COMPACT);
        }
    }

    #[test]
    fn the_agent_column_narrows_to_leave_a_page() {
        let both = wish(240.0, Some(360.0));
        assert_eq!(free(856.0, both), shown(240.0, Some(360.0)));
        assert_eq!(
            free(856.0, wish(240.0, Some(640.0))),
            shown(240.0, Some(360.0))
        );
        assert_eq!(free(855.0, both), shown(COMPACT, Some(360.0)));
        assert_eq!(free(668.0, both), shown(COMPACT, Some(360.0)));
        assert_eq!(free(600.0, both), shown(COMPACT, Some(292.0)));
        assert_eq!(free(500.0, both), shown(COMPACT, Some(CHAT_MIN_WIDTH)));
    }

    #[test]
    fn a_sidebar_the_user_made_compact_stays_compact() {
        for width in [500.0, 900.0, 3000.0] {
            assert_eq!(free(width, wish(COMPACT, None)), shown(COMPACT, None));
        }
    }

    #[test]
    fn a_sidebar_the_user_hid_stays_hidden() {
        for wish in [wish(240.0, Some(360.0)), expanded(240.0, Some(360.0))] {
            let hidden = Wish {
                sidebar_hidden: true,
                ..wish
            };
            for width in [500.0, 900.0, 3000.0] {
                let fit = free(width, hidden);
                assert!(fit.sidebar_hidden);
                assert_eq!(fit.sidebar, free(width, wish).sidebar);
                assert!(fit.chat.is_some());
            }
        }
    }

    #[test]
    fn a_sidebar_the_user_expanded_narrows_then_folds_the_agent_column() {
        let wish = expanded(240.0, Some(360.0));
        assert_eq!(free(856.0, wish), shown(240.0, Some(360.0)));
        assert_eq!(free(800.0, wish), shown(240.0, Some(304.0)));
        assert_eq!(free(776.0, wish), shown(240.0, Some(CHAT_MIN_WIDTH)));
        assert_eq!(free(775.0, wish), shown(240.0, None));
        assert_eq!(free(500.0, wish), shown(240.0, None));
    }

    #[test]
    fn a_wide_sidebar_the_user_expanded_narrows_to_leave_a_page() {
        assert_eq!(free(500.0, expanded(480.0, None)), shown(252.0, None));
        assert_eq!(
            free(300.0, expanded(480.0, None)),
            shown(SIDEBAR_MIN_WIDTH, None)
        );
    }

    #[test]
    fn a_confirmation_keeps_the_agent_column() {
        let wish = expanded(240.0, Some(360.0));
        assert_eq!(
            hold(776.0, wish, HOLD_CHAT),
            shown(240.0, Some(CHAT_MIN_WIDTH))
        );
        for width in [500.0, 600.0, 775.0] {
            let fit = hold(width, wish, HOLD_CHAT);
            assert_eq!(fit.sidebar, COMPACT);
            assert!(fit.chat.is_some());
        }
    }

    #[test]
    fn a_sidebar_in_use_stays_as_it_is() {
        let both = wish(240.0, Some(360.0));
        assert_eq!(
            hold(800.0, both, hold_sidebar(false)),
            shown(240.0, Some(304.0))
        );
        assert_eq!(
            hold(600.0, both, hold_sidebar(false)),
            shown(SIDEBAR_MIN_WIDTH, Some(CHAT_MIN_WIDTH))
        );
        assert_eq!(
            hold(1400.0, both, hold_sidebar(true)),
            shown(COMPACT, Some(360.0))
        );
        let folded = expanded(240.0, Some(360.0));
        assert_eq!(
            hold(600.0, folded, hold_sidebar(false)),
            free(600.0, folded)
        );
    }

    #[test]
    fn the_sidebar_needs_more_room_to_expand_again() {
        for chat in [None, Some(360.0)] {
            let wish = wish(300.0, chat);
            let edge = 300.0 + ROOMY_PAGE_WIDTH + 8.0;
            let compact = free(edge - 1.0, wish);
            assert_eq!(compact.sidebar, COMPACT);
            assert_eq!(after(compact, edge + RETURN_ROOM - 1.0, wish), compact);
            let back = after(compact, edge + RETURN_ROOM, wish);
            assert_eq!(back.sidebar, 300.0);
            assert_eq!(after(back, edge, wish).sidebar, 300.0);
            assert_eq!(after(back, edge - 1.0, wish), compact);
        }
    }

    #[test]
    fn a_folded_agent_column_needs_more_room_to_return() {
        let wish = expanded(240.0, Some(360.0));
        let folded = free(775.0, wish);
        assert_eq!(folded.chat, None);
        assert_eq!(after(folded, 787.0, wish), folded);
        assert_eq!(after(folded, 788.0, wish).chat, Some(292.0));
        let shown = free(788.0, wish);
        assert_eq!(after(shown, 776.0, wish).chat, Some(CHAT_MIN_WIDTH));
    }

    #[test]
    fn the_page_keeps_its_least_width_and_everything_comes_back() {
        for wish in [
            wish(480.0, None),
            wish(480.0, Some(640.0)),
            expanded(480.0, Some(640.0)),
        ] {
            let mut last = free(500.0, wish);
            for width in (500..=1800).chain((500..=1800).rev()).chain([1800]) {
                let width = f64::from(width);
                let fit = after(last, width, wish);
                let page = page_width(width, Some(fit.sidebar), fit.chat);
                let narrow = fit == shown(COMPACT, Some(CHAT_MIN_WIDTH));
                assert!(page >= MIN_PAGE_WIDTH || narrow, "{width}: {fit:?}");
                last = fit;
            }
            assert_eq!(last, shown(480.0, wish.chat));
        }
    }
}
