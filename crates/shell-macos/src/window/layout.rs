// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Window content layout and opening/closing of the sidebar and bottom terminal.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebView;

use super::inspector_slot;
use super::responsive::Emulation;
use super::terminal_strip::STRIP_HEIGHT;
use crate::terminal;
use crate::ui::animation_duration;
use crate::ui::is_same_object;
use crate::ui::tokens::{motion, spacing};
use crate::window::sidebar::SIDEBAR_DIVIDER_WIDTH;
use crate::window::{TabId, WindowController};

/// Gap between the page panel and the window edges, chat and terminal.
pub(crate) const PAGE_MARGIN: f64 = spacing::STANDARD;

const TERMINAL_INSET: f64 = spacing::STANDARD;

pub(crate) const TERMINAL_DEFAULT_HEIGHT: f64 = 280.0;

pub(crate) const TERMINAL_MIN_HEIGHT: f64 = 80.0;

pub(crate) const TERMINAL_ANIMATION_DURATION: f64 = motion::STANDARD;

/// Minimum page height left when the terminal is enlarged.
pub(crate) const TERMINAL_MIN_PAGE_HEIGHT: f64 = 120.0;

/// The same beside the agent column, whose header, input box and a few lines need more.
const TERMINAL_MIN_CHAT_HEIGHT: f64 = 240.0;

/// In seconds.
pub(crate) const SIDEBAR_ANIMATION_DURATION: f64 = motion::STANDARD;

pub(crate) const DEFAULTS_TERMINAL_HEIGHT: &str = "TerminalHeight";

/// Clamps between the minimum height and the space reserved for the page (`available` is the
/// height below the toolbar), which is more with the agent column (`chat`). Falls back to the
/// minimum when both cannot be met, since `clamp` panics then.
fn clamped_terminal_height(height: f64, available: f64, chat: bool) -> f64 {
    let above = if chat {
        TERMINAL_MIN_CHAT_HEIGHT
    } else {
        TERMINAL_MIN_PAGE_HEIGHT
    };
    height.min(available - above).max(TERMINAL_MIN_HEIGHT)
}

/// Why the bottom terminal and agent column are being opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PanelChange {
    /// From a menu, button or shortcut: focuses it and animates.
    User,
    /// Tab switch: keeps focus on the page and opens immediately without animation.
    TabSwitch,
}

/// `rect` with its edges rounded to whole points. WebKit shows the snapshot of the previous page
/// during a swipe back only if its size matches the page's, and snapshots are whole pixels.
fn whole_points(rect: NSRect) -> NSRect {
    let left = rect.origin.x.round();
    let bottom = rect.origin.y.round();
    let right = (rect.origin.x + rect.size.width).round();
    let top = (rect.origin.y + rect.size.height).round();
    NSRect::new(
        NSPoint::new(left, bottom),
        NSSize::new(right - left, top - bottom),
    )
}

/// What the panels' placement depends on, read from the window's state.
#[derive(Clone, Copy, PartialEq, Debug)]
struct PanelState {
    /// The content view's size.
    width: f64,
    height: f64,
    /// Height hidden under the toolbar.
    top: f64,
    sidebar_hidden: bool,
    /// The sidebar's width when shown (narrow or as dragged).
    sidebar_width: f64,
    /// 0 when the agent column is closed.
    chat_width: f64,
    terminal_visible: bool,
    /// The terminal's height as last set, before clamping.
    terminal_height: f64,
}

/// Where the panels go for a `PanelState`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct PanelFrames {
    /// The sidebar, off the left edge when hidden so the change can animate.
    sidebar: NSRect,
    /// Left edge of the page and terminal.
    left: f64,
    /// Right edge of the chat column, or the page without it.
    right: f64,
    /// Height of the terminal when open, which its frame animates to.
    full_terminal_height: f64,
    /// 0 when closed.
    terminal_height: f64,
    /// Bottom of the page and chat column.
    above_terminal: f64,
    /// Height of the page and chat column.
    upper_height: f64,
    page: NSRect,
}

/// Page, chat and terminal are rounded panels with margins between them and the window edges.
/// The sidebar's own padding suffices, so the left margin applies only when it is hidden.
fn panel_frames(state: PanelState) -> PanelFrames {
    let below_toolbar = state.height - state.top;
    let shown_sidebar = if state.sidebar_hidden {
        0.0
    } else {
        state.sidebar_width
    };
    let sidebar = NSRect::new(
        NSPoint::new(
            if state.sidebar_hidden {
                -state.sidebar_width
            } else {
                0.0
            },
            0.0,
        ),
        NSSize::new(state.sidebar_width, below_toolbar),
    );
    let full_terminal_height =
        clamped_terminal_height(state.terminal_height, below_toolbar, state.chat_width > 0.0);
    let terminal_height = if state.terminal_visible {
        full_terminal_height
    } else {
        0.0
    };
    let left = shown_sidebar
        + if state.sidebar_hidden {
            PAGE_MARGIN
        } else {
            0.0
        };
    let right = state.width - PAGE_MARGIN;
    let above_terminal = PAGE_MARGIN + terminal_height + terminal_height.min(PAGE_MARGIN);
    let upper_height = (below_toolbar - above_terminal).max(0.0);
    let page_right = if state.chat_width > 0.0 {
        right - state.chat_width - PAGE_MARGIN
    } else {
        right
    };
    let page = whole_points(NSRect::new(
        NSPoint::new(left, above_terminal),
        NSSize::new((page_right - left).max(0.0), upper_height),
    ));
    PanelFrames {
        sidebar,
        left,
        right,
        full_terminal_height,
        terminal_height,
        above_terminal,
        upper_height,
        page,
    }
}

impl WindowController {
    pub(crate) fn layout_content(&self) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let bounds = root.bounds();
        // Top area hidden under the toolbar.
        let top = (bounds.size.height - window.contentLayoutRect().size.height).max(0.0);
        if let Some(backdrop) = ivars.toolbar_backdrop.get() {
            backdrop.setFrame(NSRect::new(
                NSPoint::new(0.0, bounds.size.height - top),
                NSSize::new(bounds.size.width, top),
            ));
        }
        self.fit_toolbar();
        let Some(fit) = self.settle_panels() else {
            return;
        };
        self.layout_settings_overlay(bounds.size.width, bounds.size.height - top);
        let hidden = fit.sidebar.is_none();
        let full_width = fit.sidebar.unwrap_or_else(|| self.own_sidebar_width());
        let sidebar_width = if hidden { 0.0 } else { full_width };
        let state = PanelState {
            width: bounds.size.width,
            height: bounds.size.height,
            top,
            sidebar_hidden: hidden,
            sidebar_width: full_width,
            chat_width: fit.chat.unwrap_or(0.0),
            terminal_visible: ivars.terminal_visible.get(),
            terminal_height: ivars.terminal_height.get(),
        };
        let frames = panel_frames(state);
        if let Some(sidebar) = ivars.sidebar.get() {
            let resized = (sidebar.frame().size.width - full_width).abs() >= 0.5;
            sidebar.setFrame(frames.sidebar);
            sidebar.layoutSubtreeIfNeeded();
            if resized {
                self.refresh_swift_space_strip();
            }
        }
        if let Some(divider) = ivars.sidebar_divider.get() {
            divider.setHidden(hidden);
            divider.setFrame(NSRect::new(
                NSPoint::new(full_width - SIDEBAR_DIVIDER_WIDTH / 2.0, 0.0),
                NSSize::new(SIDEBAR_DIVIDER_WIDTH, bounds.size.height - top),
            ));
            if let Some(window) = ivars.window.get() {
                window.invalidateCursorRectsForView(divider);
            }
        }
        // Settings cover the terminal, so the agent column beside them reaches the bottom margin.
        let beside_chat = panel_frames(PanelState {
            terminal_visible: state.terminal_visible && !self.settings_visible(),
            ..state
        });
        self.layout_chat(
            beside_chat.right,
            beside_chat.above_terminal,
            beside_chat.upper_height,
        );
        self.layout_terminal(
            frames.left,
            frames.right,
            frames.terminal_height,
            frames.full_terminal_height,
        );
        let page = frames.page;
        self.layout_frame_backdrop(bounds, top, sidebar_width);
        if let Some(container) = ivars.container.get() {
            container.setFrame(page);
            self.layout_tab_views(page.size);
        }
        self.layout_page_overlays(page);
        if let Some(link_status) = ivars.link_status.get() {
            link_status.layout(self.page_area());
        }
        self.layout_approval_bar(page);
        self.layout_find_bar(page);
        self.layout_copy_notice(page);
        // A tab that joined Split View is shown now.
        if self.split_partner().is_some() && !ivars.held_dialogs.borrow().is_empty() {
            self.present_held_dialogs();
        }
    }

    /// Places tab containers and web views to fit the page panel (`page`). Re-applied every time
    /// because web view autoresizing does not always follow (restored tabs could clip at the top).
    /// The page goes in the part of the container left by a docked inspector (`place_page`).
    fn layout_tab_views(&self, page: NSSize) {
        let tabs: Vec<_> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .map(|tab| (tab.id, tab.web_view.clone(), tab.responsive))
            .collect();
        // container.bounds() returns the pre-animation size during animations, so use the target size.
        // Animating web view size can snap back, so resize immediately outside the animation.
        // Tabs in responsive design mode get the device size, centered.
        NSAnimationContext::beginGrouping();
        let context = NSAnimationContext::currentContext();
        context.setDuration(0.0);
        context.setAllowsImplicitAnimation(false);
        for (id, web_view, responsive) in tabs {
            let host_frame = whole_points(
                self.split_frame(id, page)
                    .unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), page)),
            );
            if let Some(host) = super::tabs::tab_host(&web_view) {
                host.setFrame(host_frame);
                place_page(&host, &web_view, responsive);
            }
        }
        NSAnimationContext::endGrouping();
    }

    /// Re-places the page of the tab in `host` after the docked inspector resized its slot.
    pub(super) fn place_page_in_host(&self, host: &NSView) {
        let tabs = self.ivars().tabs.borrow();
        let tab = tabs.iter().find(|tab| {
            super::tabs::tab_host(&tab.web_view).is_some_and(|h| is_same_object(&*h, host))
        });
        if let Some(tab) = tab {
            place_page(host, &tab.web_view, tab.responsive);
        }
    }

    /// `terminal_height` is the current height; `full_height` is the height when open.
    fn layout_terminal(
        &self,
        left: f64,
        right: f64,
        terminal_height: f64,
        full_terminal_height: f64,
    ) {
        let ivars = self.ivars();
        let terminal_width = (right - left).max(0.0);
        if let Some(panel) = ivars.terminal_panel.get() {
            panel.setFrame(NSRect::new(
                NSPoint::new(left, PAGE_MARGIN),
                NSSize::new(terminal_width, terminal_height),
            ));
        }
        let inner_width = (terminal_width - 2.0 * TERMINAL_INSET).max(0.0);
        let has_strip = self.layout_terminal_strip(NSRect::new(
            NSPoint::new(
                TERMINAL_INSET,
                terminal_height - TERMINAL_INSET - STRIP_HEIGHT,
            ),
            NSSize::new(inner_width, STRIP_HEIGHT),
        ));
        let strip_height = if has_strip { STRIP_HEIGHT } else { 0.0 };
        if let Some(view) = ivars.terminal_view.borrow().as_ref() {
            // Always the open size, under the strip, inset so text clears the rounded corners.
            view.setFrame(NSRect::new(
                NSPoint::new(
                    TERMINAL_INSET,
                    terminal_height - full_terminal_height + TERMINAL_INSET,
                ),
                NSSize::new(
                    inner_width,
                    (full_terminal_height - 2.0 * TERMINAL_INSET - strip_height).max(0.0),
                ),
            ));
        }
    }

    fn layout_frame_backdrop(&self, bounds: NSRect, top: f64, sidebar_width: f64) {
        if let Some(backdrop) = self.ivars().frame_backdrop.get() {
            backdrop.setFrame(NSRect::new(
                NSPoint::new(sidebar_width, 0.0),
                NSSize::new(
                    (bounds.size.width - sidebar_width).max(0.0),
                    (bounds.size.height - top).max(0.0),
                ),
            ));
        }
    }

    fn layout_page_overlays(&self, page: NSRect) {
        self.layout_split(page);
        self.layout_peek(page);
        self.layout_new_tab_page(page);
        self.layout_responsive(page);
    }

    pub(super) fn page_area(&self) -> NSRect {
        self.ivars()
            .container
            .get()
            .map_or(NSRect::ZERO, |container| container.frame())
    }

    pub(crate) fn show_link_status(&self, url: Option<&str>) {
        if let Some(link_status) = self.ivars().link_status.get() {
            link_status.set_url(url);
            link_status.layout(self.page_area());
        }
    }

    /// Tab owning the bottom terminal and agent column: the left tab in Split View, else the current tab.
    pub(crate) fn panel_tab(&self) -> Option<TabId> {
        let active = self.active_tab()?;
        Some(self.split_lead(active))
    }

    pub(crate) fn ensure_terminal_panel(&self) -> Option<Retained<NSView>> {
        let ivars = self.ivars();
        if let Some(panel) = ivars.terminal_panel.get() {
            return Some(panel.clone());
        }
        let root = ivars.window.get()?.contentView()?;
        let panel = terminal::make_panel(
            self.mtm(),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(root.bounds().size.width, ivars.terminal_height.get()),
            ),
        );
        // Below the sidebar so it does not cover it during the sidebar animation.
        if let Some(sidebar) = ivars.sidebar.get() {
            root.addSubview_positioned_relativeTo(
                &panel,
                objc2_app_kit::NSWindowOrderingMode::Below,
                Some(sidebar),
            );
        } else {
            root.addSubview(&panel);
        }
        self.make_terminal_strip(&panel);
        let _ = ivars.terminal_panel.set(panel.clone());
        Some(panel)
    }

    pub(crate) fn present_terminal(
        &self,
        view: &Retained<terminal::TerminalView>,
        change: PanelChange,
    ) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(panel) = self.ensure_terminal_panel() else {
            return;
        };
        for other in self.terminals() {
            other.setHidden(!is_same_object(&*other, &**view));
        }
        ivars.terminal_view.replace(Some(view.clone()));
        self.refresh_terminal_strip();
        self.terminal_presented(view);
        self.layout_content();
        ivars.terminal_visible.set(true);
        crate::app::save_all_sessions();
        panel.setHidden(false);
        // Start the shell (libghostty rendering setup) before animating; creating it mid-animation
        // leaves the first frame undrawn.
        let started = view.ensure_surface();
        self.apply_terminal(change == PanelChange::User);
        if change == PanelChange::User && started {
            window.makeFirstResponder(Some(&**view));
        }
        super::terminal_attention::clear_if_watched(view);
    }

    /// View > Terminal when open. The shell keeps running so the next open resumes it.
    pub(crate) fn hide_terminal(&self) {
        self.remember_terminal_hidden();
        self.close_terminal_panel(true);
    }

    pub(crate) fn close_terminal_panel(&self, animate: bool) {
        let ivars = self.ivars();
        ivars.terminal_visible.set(false);
        crate::app::save_all_sessions();
        self.apply_terminal(animate);
        let Some(window) = ivars.window.get() else {
            return;
        };
        let focused_terminal = match (
            window.firstResponder(),
            ivars.terminal_view.borrow().as_ref(),
        ) {
            (Some(responder), Some(view)) => is_same_object(&*responder, &**view),
            _ => false,
        };
        if focused_terminal {
            match self.active_web_view() {
                Some(web_view) => window.makeFirstResponder(Some(&web_view)),
                None => window.makeFirstResponder(None),
            };
        }
    }

    /// After a tab or space switch or a Split View change, opens or closes the bottom terminal as
    /// the current space has it and the agent column as `panel_tab` has it, and switches to their
    /// terminal and conversation, without animation so page resizing is not visible.
    pub(crate) fn sync_tab_panels(&self) {
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let Some(chat_open) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == owner)
            .map(|t| t.chat_open)
        else {
            return;
        };
        let ivars = self.ivars();
        match self.shown_terminal() {
            Some(view) => {
                let same = ivars
                    .terminal_view
                    .borrow()
                    .as_ref()
                    .is_some_and(|shown| is_same_object(&**shown, &*view));
                if !ivars.terminal_visible.get() || !same {
                    self.present_terminal(&view, PanelChange::TabSwitch);
                }
            }
            None if ivars.terminal_visible.get() => self.close_terminal_panel(false),
            None => {}
        }
        self.refresh_terminal_strip();
        if chat_open {
            self.open_chat(PanelChange::TabSwitch);
        } else if ivars.chat_visible.get() {
            self.close_chat_column(false);
        }
    }

    /// After "Use terminal" changes: updates the terminal strip and the Terminal settings pane.
    pub(crate) fn apply_terminal_setting(&self) {
        self.refresh_terminal_strip();
        self.refresh_settings_pane(super::settings_window::Pane::Terminal);
    }

    fn apply_terminal(&self, animate: bool) {
        if animate {
            self.animate_terminal();
            return;
        }
        self.layout_content();
        if !self.ivars().terminal_visible.get()
            && let Some(panel) = self.ivars().terminal_panel.get()
        {
            panel.setHidden(true);
        }
    }

    /// Hides the panel after closing so it stops rendering.
    pub(crate) fn animate_terminal(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context valid for the duration of the animation.
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(TERMINAL_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.layout_content();
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            let app = &this;
            let ivars = app.ivars();
            if !ivars.terminal_visible.get()
                && let Some(panel) = ivars.terminal_panel.get()
            {
                panel.setHidden(true);
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }

    /// Resizes from a divider drag (`bottom_to_top` is the distance from the window bottom to the
    /// divider). Returns the applied height, or `None` without a window.
    pub(crate) fn resize_terminal(&self, bottom_to_top: f64) -> Option<f64> {
        let ivars = self.ivars();
        let window = ivars.window.get()?;
        let root = window.contentView()?;
        let bounds = root.bounds();
        let top = (bounds.size.height - window.contentLayoutRect().size.height).max(0.0);
        let height =
            clamped_terminal_height(bottom_to_top, bounds.size.height - top, self.chat_visible());
        ivars.terminal_height.set(height);
        self.layout_content();
        Some(height)
    }

    pub(crate) fn finish_terminal_resize(&self, bottom_to_top: f64) {
        if let Some(height) = self.resize_terminal(bottom_to_top) {
            crate::defaults::store()
                .setDouble_forKey(height, &NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
            crate::app::save_all_sessions();
        }
    }

    pub(crate) fn animate_sidebar(&self) {
        self.end_space_slide();
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context valid for the duration of the animation.
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(SIDEBAR_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.refresh_tab_list();
        });
        // The space dots are laid out for the new width.
        let this = self.retain();
        let completion = RcBlock::new(move || {
            this.refresh_space_strip();
            this.hide_closed_chat();
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }
}

/// Places the page in the part of `host` that a docked inspector leaves free (its slot), at the
/// device size in responsive design mode.
fn place_page(host: &NSView, web_view: &WKWebView, responsive: Option<Emulation>) {
    let bounds = NSRect::new(NSPoint::new(0.0, 0.0), host.frame().size);
    let area = match inspector_slot::slot_of(host) {
        Some(slot) if super::reader::has_inspector(web_view) => slot.frame(),
        Some(slot) => {
            slot.setFrame(bounds);
            bounds
        }
        None => bounds,
    };
    let (mut frame, fit) = WindowController::web_view_frame(responsive, area.size);
    frame.origin.x += area.origin.x;
    frame.origin.y += area.origin.y;
    web_view.setFrame(frame);
    super::responsive::set_fit_scale(web_view, responsive, fit);
}

#[cfg(test)]
mod tests {
    use super::{PAGE_MARGIN, PanelState, TERMINAL_MIN_HEIGHT, panel_frames};

    const STATE: PanelState = PanelState {
        width: 1200.0,
        height: 800.0,
        top: 40.0,
        sidebar_hidden: false,
        sidebar_width: 240.0,
        chat_width: 0.0,
        terminal_visible: false,
        terminal_height: 280.0,
    };

    #[test]
    fn the_page_fills_the_right_of_the_sidebar_below_the_toolbar() {
        let frames = panel_frames(STATE);
        assert_eq!(frames.sidebar.origin.x, 0.0);
        assert_eq!(frames.sidebar.size.height, 760.0);
        assert_eq!(frames.page.origin.x, 240.0);
        assert_eq!(frames.page.size.width, 1200.0 - PAGE_MARGIN - 240.0);
        assert_eq!(frames.page.size.height, 760.0 - PAGE_MARGIN);
        assert_eq!(frames.terminal_height, 0.0);
    }

    #[test]
    fn a_hidden_sidebar_slides_off_and_leaves_a_margin() {
        let frames = panel_frames(PanelState {
            sidebar_hidden: true,
            ..STATE
        });
        assert_eq!(frames.sidebar.origin.x, -240.0);
        assert_eq!(frames.page.origin.x, PAGE_MARGIN);
    }

    #[test]
    fn the_chat_column_and_terminal_take_room_from_the_page() {
        let frames = panel_frames(PanelState {
            chat_width: 360.0,
            terminal_visible: true,
            ..STATE
        });
        assert_eq!(
            frames.page.size.width,
            1200.0 - PAGE_MARGIN - 240.0 - 360.0 - PAGE_MARGIN
        );
        assert_eq!(frames.terminal_height, 280.0);
        assert_eq!(frames.above_terminal, 2.0 * PAGE_MARGIN + 280.0);
    }

    #[test]
    fn a_tall_terminal_leaves_more_room_beside_the_agent_column() {
        let tall = PanelState {
            terminal_visible: true,
            terminal_height: 700.0,
            ..STATE
        };
        assert_eq!(panel_frames(tall).terminal_height, 640.0);
        let beside = panel_frames(PanelState {
            chat_width: 360.0,
            ..tall
        });
        assert_eq!(beside.terminal_height, 520.0);
        let lowest = panel_frames(PanelState {
            height: 360.0,
            chat_width: 280.0,
            ..tall
        });
        assert_eq!(lowest.terminal_height, TERMINAL_MIN_HEIGHT);
    }

    #[test]
    fn a_closed_terminal_keeps_its_height_to_open_to() {
        let frames = panel_frames(PanelState {
            terminal_height: 10.0,
            ..STATE
        });
        assert_eq!(frames.terminal_height, 0.0);
        assert_eq!(frames.full_terminal_height, TERMINAL_MIN_HEIGHT);
    }
}
