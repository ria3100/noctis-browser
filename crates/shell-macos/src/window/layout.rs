// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Window content layout and opening/closing of the sidebar and bottom terminal.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSUserDefaults};
use objc2_web_kit::WKWebView;

use super::inspector_slot;
use super::responsive::Emulation;
use super::terminal_strip::STRIP_HEIGHT;
use crate::ui::animation_duration;
use crate::ui::is_same_object;
use crate::window::sidebar::{SIDEBAR_COMPACT_WIDTH, SIDEBAR_DIVIDER_WIDTH};
use crate::window::{TabId, WindowController};
use crate::{find_bar, terminal};

/// Gap between the page panel and the window edges, chat and terminal.
pub(crate) const PAGE_MARGIN: f64 = 8.0;

pub(crate) const PAGE_CORNER_RADIUS: f64 = 10.0;

const TERMINAL_INSET: f64 = 6.0;

pub(crate) const TERMINAL_DEFAULT_HEIGHT: f64 = 280.0;

pub(crate) const TERMINAL_MIN_HEIGHT: f64 = 80.0;

pub(crate) const TERMINAL_ANIMATION_DURATION: f64 = 0.25;

/// Minimum page height left when the terminal is enlarged.
pub(crate) const TERMINAL_MIN_PAGE_HEIGHT: f64 = 120.0;

/// In seconds.
pub(crate) const SIDEBAR_ANIMATION_DURATION: f64 = 0.25;

pub(crate) const DEFAULTS_TERMINAL_HEIGHT: &str = "TerminalHeight";

/// Clamps between the minimum height and the space reserved for the page (`available` is the
/// height below the toolbar). Falls back to the minimum when both cannot be met, since `clamp` panics then.
fn clamped_terminal_height(height: f64, available: f64) -> f64 {
    height
        .min(available - TERMINAL_MIN_PAGE_HEIGHT)
        .max(TERMINAL_MIN_HEIGHT)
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
        self.layout_settings_overlay(bounds.size.width, bounds.size.height - top);
        self.refresh_sidebar_widgets();
        let hidden = ivars.sidebar_hidden.get();
        let full_width = if ivars.sidebar_compact.get() {
            SIDEBAR_COMPACT_WIDTH
        } else {
            ivars.sidebar_width.get()
        };
        let sidebar_width = if hidden { 0.0 } else { full_width };
        let chat_width = self.chat_column_width();
        if let Some(sidebar) = ivars.sidebar.get() {
            // Hidden sidebars slide off the left edge so the change can animate.
            sidebar.setFrame(NSRect::new(
                NSPoint::new(if hidden { -full_width } else { 0.0 }, 0.0),
                NSSize::new(full_width, bounds.size.height - top),
            ));
            sidebar.layoutSubtreeIfNeeded();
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
        // The frame height animates between 0 (closed) and this full height.
        let full_terminal_height =
            clamped_terminal_height(ivars.terminal_height.get(), bounds.size.height - top);
        let terminal_height = if ivars.terminal_visible.get() {
            full_terminal_height
        } else {
            0.0
        };
        // Page, chat and terminal are rounded panels with margins between them and the window
        // edges. The sidebar's own padding suffices, so the left margin applies only when it is hidden.
        let left = sidebar_width + if hidden { PAGE_MARGIN } else { 0.0 };
        let right = bounds.size.width - PAGE_MARGIN;
        let above_terminal = PAGE_MARGIN + terminal_height + terminal_height.min(PAGE_MARGIN);
        let upper_height = (bounds.size.height - top - above_terminal).max(0.0);
        self.layout_chat(right, above_terminal, upper_height);
        self.layout_terminal(left, right, terminal_height, full_terminal_height);
        let page_right = if chat_width > 0.0 {
            right - chat_width - PAGE_MARGIN
        } else {
            right
        };
        let page = whole_points(NSRect::new(
            NSPoint::new(left, above_terminal),
            NSSize::new((page_right - left).max(0.0), upper_height),
        ));
        self.layout_frame_backdrop(bounds, top, sidebar_width);
        if let Some(container) = ivars.container.get() {
            container.setFrame(page);
            self.layout_tab_views(page.size);
        }
        self.layout_page_overlays(page);
        if let Some(link_status) = ivars.link_status.get() {
            link_status.layout(self.page_area());
        }
        if let Some(find_bar) = ivars.find_bar.get() {
            find_bar.view.setFrame(NSRect::new(
                NSPoint::new(
                    page.origin.x + page.size.width - find_bar::WIDTH - find_bar::MARGIN,
                    page.origin.y + page.size.height - find_bar::HEIGHT - find_bar::MARGIN,
                ),
                NSSize::new(find_bar::WIDTH, find_bar::HEIGHT),
            ));
        }
        self.layout_approval_bar(page);
        self.layout_copy_notice(page);
    }

    /// Places tab containers and web views to fit the page panel (`page`). Re-applied every time
    /// because web view autoresizing does not always follow (restored tabs could clip at the top).
    /// The page goes in the part of the container left by a docked inspector (`place_page`).
    fn layout_tab_views(&self, page: NSSize) {
        let tabs = self.ivars().tabs.borrow();
        // container.bounds() returns the pre-animation size during animations, so use the target size.
        // Animating web view size can snap back, so resize immediately outside the animation.
        // Tabs in responsive design mode get the device size, centered.
        NSAnimationContext::beginGrouping();
        let context = NSAnimationContext::currentContext();
        context.setDuration(0.0);
        context.setAllowsImplicitAnimation(false);
        for tab in tabs.iter() {
            let host_frame = whole_points(
                self.split_frame(tab.id, page)
                    .unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), page)),
            );
            if let Some(host) = super::tabs::tab_host(&tab.web_view) {
                host.setFrame(host_frame);
                place_page(&host, &tab.web_view, tab.responsive);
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
        Some(
            self.ivars()
                .split
                .get()
                .filter(|(left, right)| active == *left || active == *right)
                .map_or(active, |(left, _)| left),
        )
    }

    pub(crate) fn show_terminal(&self) {
        self.reopen_space_terminal();
        self.open_terminal(PanelChange::User);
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

    /// Opens `panel_tab`'s terminal (creating it, or restarting an exited shell), or the current
    /// space's terminal if selected. `PanelChange::User` focuses and animates; `TabSwitch` opens
    /// immediately and leaves focus on the page.
    fn open_terminal(&self, change: PanelChange) {
        if let Some(view) = self.shown_space_terminal() {
            self.present_terminal(&view, change);
            return;
        }
        if !super::settings::terminal_enabled() {
            return;
        }
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let Some(panel) = self.ensure_terminal_panel() else {
            return;
        };
        let view = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == owner) else {
                return;
            };
            tab.terminal_open = true;
            tab.terminal
                .get_or_insert_with(|| terminal::add_terminal_view(self.mtm(), &panel))
                .clone()
        };
        // Before the shell starts, launch it in the space's working folder with the key for
        // connecting to Noctis (home in private windows, which have no space).
        if !view.has_surface() {
            self.prepare_tab_terminal(&view);
            let restore = self
                .ivars()
                .tabs
                .borrow_mut()
                .iter_mut()
                .find(|t| t.id == owner)
                .and_then(|t| t.terminal_restore.take());
            if let Some(restore) = restore {
                view.set_restore(restore);
            }
        }
        self.present_terminal(&view, change);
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
        self.space_terminal_presented(view);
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

    pub(crate) fn panel_tab_terminal_open(&self) -> bool {
        let Some(owner) = self.panel_tab() else {
            return false;
        };
        if !super::settings::terminal_enabled() {
            return false;
        }
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .any(|t| t.id == owner && t.terminal_open)
    }

    /// View > Terminal when open. The shell keeps running so the next open resumes it.
    pub(crate) fn hide_terminal(&self) {
        if !self.hide_space_terminal()
            && let Some(owner) = self.panel_tab()
            && let Some(tab) = self
                .ivars()
                .tabs
                .borrow_mut()
                .iter_mut()
                .find(|t| t.id == owner)
        {
            tab.terminal_open = false;
        }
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

    /// After a tab switch or Split View change, opens or closes the bottom terminal and agent column
    /// as `panel_tab` had them and switches to its terminal and conversation, without animation so
    /// page resizing is not visible.
    pub(crate) fn sync_tab_panels(&self) {
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let (chat_open, terminal_open, view) = {
            let tabs = self.ivars().tabs.borrow();
            let Some(tab) = tabs.iter().find(|t| t.id == owner) else {
                return;
            };
            (
                tab.chat_open,
                tab.terminal_open && super::settings::terminal_enabled(),
                tab.terminal.clone(),
            )
        };
        let ivars = self.ivars();
        // A selected space terminal stays open regardless of the tab.
        let space_view = self.shown_space_terminal();
        if space_view.is_some() || terminal_open {
            let wanted = space_view.or(view);
            let shown = ivars.terminal_view.borrow().clone();
            let same =
                matches!((&shown, &wanted), (Some(a), Some(b)) if is_same_object(&**a, &**b));
            if !ivars.terminal_visible.get() || !same {
                self.open_terminal(PanelChange::TabSwitch);
            }
        } else if ivars.terminal_visible.get() {
            self.close_terminal_panel(false);
        }
        self.refresh_terminal_strip();
        if chat_open {
            self.open_chat(PanelChange::TabSwitch);
        } else if self.chat_visible() {
            self.close_chat_column(false);
        }
    }

    /// After "Use terminal" changes: closes a shown tab terminal when turned off (its shell keeps
    /// running) and updates the terminal strip and the Terminal settings pane.
    pub(crate) fn apply_terminal_setting(&self) {
        if !super::settings::terminal_enabled()
            && self.ivars().terminal_visible.get()
            && self.shown_space_terminal().is_none()
        {
            self.close_terminal_panel(false);
        }
        self.refresh_terminal_strip();
        self.refresh_settings_pane(super::settings_window::Pane::Terminal);
    }

    /// Whether close_all_terminals would close anything: the panel is open, or a tab or space
    /// terminal would come back on switching.
    pub(crate) fn has_open_terminals(&self) -> bool {
        let ivars = self.ivars();
        ivars.terminal_visible.get()
            || ivars.tabs.borrow().iter().any(|tab| tab.terminal_open)
            || ivars
                .space_terminals
                .borrow()
                .values()
                .any(|entry| entry.open && entry.selected.is_some())
    }

    /// Closes tab terminals (their shells keep running); space terminals stay.
    pub(crate) fn close_tab_terminals(&self) {
        for tab in self.ivars().tabs.borrow_mut().iter_mut() {
            tab.terminal_open = false;
        }
        if self.ivars().terminal_visible.get() && self.shown_space_terminal().is_none() {
            self.close_terminal_panel(false);
        }
        self.refresh_terminal_strip();
    }

    pub(crate) fn discard_tab_terminal(
        &self,
        view: &terminal::TerminalView,
        space: Option<&crate::space::SpaceId>,
    ) {
        if !self.is_private() && view.has_surface() {
            crate::terminal_restore::remember_closed(view, space);
        }
        view.destroy_surface();
        view.removeFromSuperview();
        let mut shown = self.ivars().terminal_view.borrow_mut();
        if shown.as_ref().is_some_and(|s| is_same_object(&**s, view)) {
            *shown = None;
        }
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
        let height = clamped_terminal_height(bottom_to_top, bounds.size.height - top);
        ivars.terminal_height.set(height);
        self.layout_content();
        Some(height)
    }

    pub(crate) fn finish_terminal_resize(&self, bottom_to_top: f64) {
        if let Some(height) = self.resize_terminal(bottom_to_top) {
            NSUserDefaults::standardUserDefaults()
                .setDouble_forKey(height, &NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
            crate::app::save_all_sessions();
        }
    }

    pub(crate) fn terminal_closed(&self, view: &terminal::TerminalView) {
        if self.space_terminal_closed(view) {
            return;
        }
        let ivars = self.ivars();
        if let Some(tab) = ivars.tabs.borrow_mut().iter_mut().find(|t| {
            t.terminal
                .as_ref()
                .is_some_and(|v| is_same_object(&**v, view))
        }) {
            tab.terminal_open = false;
        }
        let shown = ivars
            .terminal_view
            .borrow()
            .as_ref()
            .is_some_and(|v| is_same_object(&**v, view));
        if shown && ivars.terminal_visible.get() {
            self.close_terminal_panel(true);
        } else {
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
        // The space icons scroll the current one into view at the new width.
        let this = self.retain();
        let completion = RcBlock::new(move || this.refresh_space_strip());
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
