// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which of the sidebar and the agent column a window has room for beside its page.
//!
//! What does not fit is hidden or narrowed on screen only: what the user has open and its widths,
//! which are saved, stay as they are and show again once there is room.

use std::cell::Cell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::DefinedClass;
use objc2::Message;
use objc2_app_kit::{NSAnimationContext, NSEvent, NSEventType, NSTextView};

use super::WindowController;
use super::layout::PAGE_MARGIN;
use super::settings_window::chat_width_beside_settings;
use super::sidebar::{SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH};
use crate::chat::CHAT_MIN_WIDTH;
use crate::ui::animation_duration;
use crate::ui::tokens::motion;

/// The page narrower than this hides the sidebar.
const MIN_PAGE_WIDTH: f64 = 240.0;
/// Page width beyond the minimum before something hidden returns, so that it does not flicker at
/// the edge.
const RETURN_ROOM: f64 = 12.0;
/// In seconds.
const ANIMATION_DURATION: f64 = motion::STANDARD;
/// How far a press on a panel's drag handle can be from the panel's edge.
pub(super) const DRAG_TOLERANCE: f64 = PAGE_MARGIN + super::sidebar::SIDEBAR_DIVIDER_WIDTH;

/// What the user has open.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Wish {
    /// The sidebar's width.
    sidebar: Option<f64>,
    /// The agent column's width.
    chat: Option<f64>,
    /// The user showed the sidebar where it does not fit, so the agent column makes room for it.
    sidebar_first: bool,
}

/// What must not disappear now.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Held {
    sidebar: bool,
    chat: bool,
}

/// The widths to show the sidebar and the agent column at; `None` if not shown.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Fit {
    pub(super) sidebar: Option<f64>,
    pub(super) chat: Option<f64>,
}

#[derive(Clone, Copy)]
struct Last {
    wish: Wish,
    held: Held,
    fit: Fit,
}

#[derive(Default)]
pub(super) struct PanelFit {
    sidebar_first: Cell<bool>,
    /// The mouse button went down in the sidebar and is not up yet.
    sidebar_pressed: Cell<bool>,
    /// The edge of a panel is being dragged.
    resizing: Cell<bool>,
    /// The user opened or closed a panel since the last layout, so what fits shows at once.
    asked: Cell<bool>,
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

fn fit(width: f64, wish: Wish, held: Held) -> Fit {
    let page = |sidebar, chat| page_width(width, sidebar, chat);
    let Wish { sidebar, chat, .. } = wish;
    if page(sidebar, chat) >= MIN_PAGE_WIDTH {
        return Fit { sidebar, chat };
    }
    let beside = |sidebar| Fit {
        sidebar,
        chat: chat.map(|chat| give_way(chat, page(sidebar, Some(chat)), CHAT_MIN_WIDTH)),
    };
    if !wish.sidebar_first || held.chat {
        return beside(sidebar.filter(|_| held.sidebar));
    }
    let both = beside(sidebar);
    if chat.is_some() && page(both.sidebar, both.chat) >= MIN_PAGE_WIDTH {
        return both;
    }
    Fit {
        sidebar: sidebar
            .map(|sidebar| give_way(sidebar, page(Some(sidebar), None), SIDEBAR_MIN_WIDTH)),
        chat: None,
    }
}

/// Whether `now` shows a panel that `before` does not.
fn returns(before: Fit, now: Fit) -> bool {
    (before.sidebar.is_none() && now.sidebar.is_some())
        || (before.chat.is_none() && now.chat.is_some())
}

/// `fit`, except that what the window's width alone hid (`before`) needs some more to return.
fn settled(before: Option<Fit>, width: f64, wish: Wish, held: Held) -> Fit {
    let now = fit(width, wish, held);
    match before {
        Some(before) if returns(before, now) => {
            let strict = fit(width - RETURN_ROOM, wish, held);
            if returns(before, strict) { now } else { strict }
        }
        _ => now,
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

    /// The sidebar's own width, compact or as dragged.
    pub(super) fn own_sidebar_width(&self) -> f64 {
        let ivars = self.ivars();
        if ivars.sidebar_compact.get() {
            SIDEBAR_COMPACT_WIDTH
        } else {
            ivars.sidebar_width.get()
        }
    }

    fn wish(&self) -> Wish {
        let ivars = self.ivars();
        Wish {
            sidebar: (!ivars.sidebar_hidden.get()).then(|| self.own_sidebar_width()),
            chat: ivars.chat_visible.get().then(|| ivars.chat_width.get()),
            sidebar_first: ivars.panel_fit.sidebar_first.get(),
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
        let resizing = self.ivars().panel_fit.resizing.get();
        Held {
            sidebar: shown.sidebar.is_some() && (resizing || self.sidebar_in_use()),
            chat: shown.chat.is_some() && self.chat_asks(),
        }
    }

    /// The widths the panels have room for now.
    pub(super) fn panel_fit(&self) -> Fit {
        let state = &self.ivars().panel_fit;
        let mut wish = self.wish();
        let last = state.last.get();
        let shown = last.map(|last| last.fit);
        let Some(width) = self.window_width() else {
            return Fit {
                sidebar: wish.sidebar,
                chat: wish.chat,
            };
        };
        // Settings cover the sidebar and make their own room beside the agent column.
        if self.settings_visible() {
            let hidden = last.is_some_and(|last| {
                last.wish.sidebar == wish.sidebar && last.fit.sidebar.is_none()
            });
            let folded = shown.is_some_and(|shown| shown.chat.is_none());
            return Fit {
                sidebar: wish.sidebar.filter(|_| wish.sidebar_first || !hidden),
                chat: wish
                    .chat
                    .filter(|_| !(wish.sidebar_first && folded))
                    .map(|chat| chat_width_beside_settings(width, chat)),
            };
        }
        // What is hidden waits for the end of the drag.
        if state.resizing.get()
            && let Some(shown) = shown
        {
            wish.sidebar = wish.sidebar.filter(|_| shown.sidebar.is_some());
            wish.chat = wish.chat.filter(|_| shown.chat.is_some());
        }
        let before = last
            .filter(|last| last.wish == wish && !state.asked.get())
            .map(|last| last.fit);
        settled(before, width, wish, self.held(shown))
    }

    /// Whether the sidebar is open and has room.
    pub(crate) fn sidebar_shown(&self) -> bool {
        self.panel_fit().sidebar.is_some()
    }

    /// Whether the agent column is open and has room.
    pub(crate) fn chat_visible(&self) -> bool {
        self.panel_fit().chat.is_some()
    }

    /// Whether a confirmation in the agent column leaves no room for a sidebar `sidebar` wide.
    pub(super) fn question_needs_room(&self, sidebar: f64) -> bool {
        let held = self.held(self.ivars().panel_fit.last.get().map(|last| last.fit));
        let wish = Wish {
            sidebar: Some(sidebar),
            sidebar_first: true,
            ..self.wish()
        };
        held.chat
            && self
                .window_width()
                .is_some_and(|width| fit(width, wish, held).sidebar.is_none())
    }

    /// The user opened the sidebar (`sidebar`) or the agent column: the other makes room for it.
    pub(super) fn prefer_panel(&self, sidebar: bool) {
        let Wish {
            sidebar: own, chat, ..
        } = self.wish();
        let fits = self
            .window_width()
            .is_none_or(|width| page_width(width, own, chat) >= MIN_PAGE_WIDTH);
        let state = &self.ivars().panel_fit;
        state.sidebar_first.set(sidebar && !fits);
        state.asked.set(true);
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
        if !last.is_some_and(|last| last.held.sidebar) {
            return;
        }
        let this = objc2::rc::Weak::from_retained(&self.retain());
        crate::cocoa::after(0.0, move || {
            if let Some(this) = this.load() {
                this.refit_panels();
            }
        });
    }

    /// Everything fits, so the next lack of room is decided anew.
    fn forget_sidebar_first(&self) {
        let ivars = self.ivars();
        let chat = (!self.is_private()).then(|| ivars.chat_width.get());
        let fits = self.window_width().is_some_and(|width| {
            page_width(width, Some(self.own_sidebar_width()), chat) >= MIN_PAGE_WIDTH + RETURN_ROOM
        });
        if fits && !self.settings_visible() {
            ivars.panel_fit.sidebar_first.set(false);
        }
    }

    /// The widths to lay the panels out at. `None` when that is done: a panel that the window's
    /// size alone hides or brings back slides.
    pub(super) fn settle_panels(&self) -> Option<Fit> {
        let state = &self.ivars().panel_fit;
        self.forget_sidebar_first();
        let last = state.last.get();
        let (wish, fit) = (self.wish(), self.panel_fit());
        let held = self.held(last.map(|last| last.fit));
        state.last.set(Some(Last { wish, held, fit }));
        state.asked.set(false);
        let Some(last) = last else {
            return Some(fit);
        };
        if last.fit.sidebar.is_some() == fit.sidebar.is_some()
            && last.fit.chat.is_some() == fit.chat.is_some()
        {
            return Some(fit);
        }
        self.panels_changed(last.fit, fit);
        let by_itself = last.wish.sidebar == wish.sidebar && last.wish.chat == wish.chat;
        let window_shows = self.ivars().window.get().is_some_and(|w| w.isVisible());
        if by_itself && window_shows {
            self.animate_panels();
            return None;
        }
        Some(fit)
    }

    /// Updates what depends on whether the panels show, before they move.
    fn panels_changed(&self, before: Fit, fit: Fit) {
        let ivars = self.ivars();
        if before.sidebar.is_some() != fit.sidebar.is_some() {
            self.refresh_swift_navigation();
            if fit.sidebar.is_none()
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

    fn animate_panels(&self) {
        self.end_space_slide();
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context valid for the duration of the animation.
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.layout_content();
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            this.layout_content();
            this.hide_closed_chat();
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }

    /// A panel's edge is dragged: what is hidden stays hidden, and what shows stays shown.
    pub(super) fn begin_panel_resize(&self) {
        self.ivars().panel_fit.resizing.set(true);
    }

    pub(super) fn end_panel_resize(&self) {
        self.ivars().panel_fit.resizing.set(false);
        self.refit_panels();
    }

    /// The widest the sidebar can be dragged to.
    pub(super) fn sidebar_room(&self) -> f64 {
        let ivars = self.ivars();
        let chat = self.panel_fit().chat.map_or(0.0, |_| {
            let own = ivars.chat_width.get();
            let least = if ivars.panel_fit.sidebar_first.get() {
                own.min(CHAT_MIN_WIDTH)
            } else {
                own
            };
            least + PAGE_MARGIN
        });
        room(self.window_width().unwrap_or(f64::INFINITY), chat)
    }

    /// The widest the agent column can be dragged to.
    pub(super) fn chat_room(&self) -> f64 {
        let sidebar = self.panel_fit().sidebar.unwrap_or(PAGE_MARGIN);
        room(
            self.window_width().unwrap_or(f64::INFINITY),
            sidebar + PAGE_MARGIN,
        )
    }

    /// Notes a press in the sidebar, which keeps it shown until the button is up.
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
    use super::{Fit, Held, MIN_PAGE_WIDTH, RETURN_ROOM, Wish, fit, page_width, settled};
    use crate::chat::CHAT_MIN_WIDTH;
    use crate::window::sidebar::{SIDEBAR_COMPACT_WIDTH, SIDEBAR_MIN_WIDTH};

    fn wish(sidebar: Option<f64>, chat: Option<f64>) -> Wish {
        Wish {
            sidebar,
            chat,
            sidebar_first: false,
        }
    }

    fn first(sidebar: f64, chat: Option<f64>) -> Wish {
        Wish {
            sidebar_first: true,
            ..wish(Some(sidebar), chat)
        }
    }

    fn free(width: f64, wish: Wish) -> Fit {
        fit(width, wish, Held::default())
    }

    fn shown(sidebar: Option<f64>, chat: Option<f64>) -> Fit {
        Fit { sidebar, chat }
    }

    const HOLD_SIDEBAR: Held = Held {
        sidebar: true,
        chat: false,
    };
    const HOLD_CHAT: Held = Held {
        sidebar: false,
        chat: true,
    };

    #[test]
    fn the_standard_sidebar_fits_the_smallest_window() {
        let sidebar = wish(Some(240.0), None);
        assert_eq!(free(500.0, sidebar), shown(Some(240.0), None));
    }

    #[test]
    fn a_wide_sidebar_hides_in_a_narrow_window() {
        assert_eq!(free(500.0, wish(Some(480.0), None)), shown(None, None));
        assert_eq!(
            free(728.0, wish(Some(480.0), None)),
            shown(Some(480.0), None)
        );
    }

    #[test]
    fn the_sidebar_hides_before_the_agent_column_narrows() {
        let both = wish(Some(240.0), Some(360.0));
        assert_eq!(free(856.0, both), shown(Some(240.0), Some(360.0)));
        assert_eq!(free(855.0, both), shown(None, Some(360.0)));
        assert_eq!(free(600.0, both), shown(None, Some(336.0)));
        assert_eq!(free(500.0, both), shown(None, Some(CHAT_MIN_WIDTH)));
    }

    #[test]
    fn a_compact_sidebar_stays_where_it_fits() {
        let compact = wish(Some(SIDEBAR_COMPACT_WIDTH), Some(280.0));
        assert_eq!(free(600.0, compact).sidebar, Some(SIDEBAR_COMPACT_WIDTH));
        assert_eq!(free(500.0, compact).sidebar, None);
    }

    #[test]
    fn a_sidebar_the_user_hid_stays_hidden() {
        for width in [500.0, 900.0, 3000.0] {
            assert_eq!(free(width, wish(None, Some(360.0))).sidebar, None);
        }
    }

    #[test]
    fn a_sidebar_the_user_showed_narrows_then_folds_the_agent_column() {
        let wish = first(240.0, Some(360.0));
        assert_eq!(free(800.0, wish), shown(Some(240.0), Some(304.0)));
        assert_eq!(free(776.0, wish), shown(Some(240.0), Some(CHAT_MIN_WIDTH)));
        assert_eq!(free(775.0, wish), shown(Some(240.0), None));
        assert_eq!(free(500.0, wish), shown(Some(240.0), None));
    }

    #[test]
    fn a_wide_sidebar_the_user_showed_narrows_to_leave_a_page() {
        assert_eq!(free(500.0, first(480.0, None)), shown(Some(252.0), None));
        assert_eq!(
            free(300.0, first(480.0, None)),
            shown(Some(SIDEBAR_MIN_WIDTH), None)
        );
        let compact = first(SIDEBAR_COMPACT_WIDTH, None);
        assert_eq!(free(250.0, compact), shown(compact.sidebar, None));
    }

    #[test]
    fn a_confirmation_keeps_the_agent_column() {
        let wish = first(240.0, Some(360.0));
        for width in [500.0, 600.0, 775.0] {
            let fit = fit(width, wish, HOLD_CHAT);
            assert_eq!(fit.sidebar, None);
            assert!(fit.chat.is_some());
        }
    }

    #[test]
    fn a_sidebar_in_use_stays_and_the_agent_column_narrows() {
        let wish = wish(Some(240.0), Some(360.0));
        assert_eq!(
            fit(600.0, wish, HOLD_SIDEBAR),
            shown(Some(240.0), Some(CHAT_MIN_WIDTH))
        );
        assert_eq!(fit(600.0, wish, Held::default()).sidebar, None);
    }

    #[test]
    fn what_the_width_hid_needs_more_room_to_return() {
        let wish = wish(Some(300.0), None);
        let edge = 300.0 + MIN_PAGE_WIDTH + 8.0;
        let hidden = settled(None, edge - 1.0, wish, Held::default());
        assert_eq!(hidden.sidebar, None);
        let at = |before, width| settled(Some(before), width, wish, Held::default());
        assert_eq!(at(hidden, edge + RETURN_ROOM - 1.0), hidden);
        let back = at(hidden, edge + RETURN_ROOM);
        assert_eq!(back.sidebar, Some(300.0));
        assert_eq!(at(back, edge), back);
        assert_eq!(at(back, edge - 1.0), hidden);
        assert_eq!(settled(None, edge, wish, Held::default()), back);
    }

    #[test]
    fn a_folded_agent_column_needs_more_room_to_return() {
        let wish = first(240.0, Some(360.0));
        let at = |before, width| settled(Some(before), width, wish, Held::default());
        let folded = free(775.0, wish);
        assert_eq!(folded.chat, None);
        assert_eq!(at(folded, 787.0), folded);
        assert_eq!(at(folded, 788.0).chat, Some(292.0));
        assert_eq!(at(free(788.0, wish), 776.0).chat, Some(CHAT_MIN_WIDTH));
    }

    #[test]
    fn both_come_back_at_their_own_widths_in_a_wide_window() {
        for wish in [wish(Some(480.0), Some(640.0)), first(480.0, Some(640.0))] {
            let mut last = None;
            for width in (500..=1600).chain((500..=1600).rev()).chain([1600]) {
                let fit = settled(last, f64::from(width), wish, Held::default());
                let page = page_width(f64::from(width), fit.sidebar, fit.chat);
                assert!(page >= 196.0, "{width}: {fit:?}");
                last = Some(fit);
            }
            assert_eq!(last, Some(shown(Some(480.0), Some(640.0))));
        }
    }
}
