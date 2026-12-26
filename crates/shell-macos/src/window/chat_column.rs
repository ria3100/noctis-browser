// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Opening, closing and resizing the chat column on the right (contents live in `crate::chat`).

use std::cell::OnceCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilitySplitterRole, NSAnimationContext, NSCursor, NSEvent, NSView,
};
use objc2_foundation::NSString;

use crate::agent::{self, SessionId};
use crate::chat::{
    CHAT_DEFAULT_WIDTH, CHAT_MAX_WIDTH, CHAT_MIN_WIDTH, ChatPanel, DEFAULTS_CHAT_WIDTH,
};
use crate::ui::animation_duration;
use crate::ui::tokens::motion;
use crate::window::layout::PanelChange;
use crate::window::settings_window::chat_width_beside_settings;
use crate::window::{TabId, WindowController, controller_for_view};

/// Open/close animation duration, in seconds.
const CHAT_ANIMATION_DURATION: f64 = motion::STANDARD;

/// Width of the drag handle on the column's left edge, in points.
pub(crate) const CHAT_DIVIDER_WIDTH: f64 = 6.0;
/// How far a press on the drag handle can be from the column's edge.
const DRAG_TOLERANCE: f64 = super::layout::PAGE_MARGIN + CHAT_DIVIDER_WIDTH;

define_class!(
    /// Drag handle on the chat column's left edge for resizing.
    #[unsafe(super(NSView, objc2_app_kit::NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisChatDivider"]
    pub(crate) struct ChatDivider;

    impl ChatDivider {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::columnResizeCursor());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_chat(x);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_chat(x);
                crate::defaults::store().setDouble_forKey(
                    app.ivars().chat_width.get(),
                    &NSString::from_str(DEFAULTS_CHAT_WIDTH),
                );
                crate::app::save_all_sessions();
            }
        }
    }
);

impl ChatDivider {
    /// The dragged window and the cursor's offset from the column's left edge.
    fn drag_target(&self, event: &NSEvent) -> Option<(Retained<WindowController>, f64)> {
        let root = self.window()?.contentView()?;
        let point = root.convertPoint_fromView(event.locationInWindow(), None);
        Some((controller_for_view(self)?, point.x))
    }

    fn make(mtm: MainThreadMarker) -> Retained<NSView> {
        // SAFETY: ChatDivider subclasses NSView and is usable after `init`.
        let divider: Retained<ChatDivider> = unsafe { msg_send![ChatDivider::alloc(mtm), init] };
        divider.setAccessibilityElement(true);
        // SAFETY: Reads an AppKit-defined constant.
        divider.setAccessibilityRole(Some(unsafe { NSAccessibilitySplitterRole }));
        divider.setAccessibilityLabel(Some(&NSString::from_str(&tr!("agent-chat-width"))));
        Retained::into_super(divider)
    }
}

impl WindowController {
    pub(crate) fn chat_panel_cell(&self) -> &OnceCell<Retained<ChatPanel>> {
        &self.ivars().chat_panel
    }

    pub(crate) fn load_chat_width(&self) {
        let width = crate::defaults::store().doubleForKey(&NSString::from_str(DEFAULTS_CHAT_WIDTH));
        self.ivars().chat_width.set(if width > 0.0 {
            width.clamp(CHAT_MIN_WIDTH, CHAT_MAX_WIDTH)
        } else {
            CHAT_DEFAULT_WIDTH
        });
    }

    /// Column width while open; 0 when closed.
    pub(crate) fn chat_column_width(&self) -> f64 {
        if self.ivars().chat_visible.get() {
            self.fitted_chat_width()
        } else {
            0.0
        }
    }

    /// The column's own width, or less while open settings need the room.
    fn fitted_chat_width(&self) -> f64 {
        let width = self.ivars().chat_width.get();
        let root = self.ivars().window.get().and_then(|w| w.contentView());
        match root {
            Some(root) if self.settings_visible() => {
                chat_width_beside_settings(root.bounds().size.width, width)
            }
            _ => width,
        }
    }

    /// View > Agent: toggles the column.
    pub(crate) fn toggle_chat(&self) {
        if self.ivars().chat_visible.get() {
            self.hide_chat();
        } else {
            self.show_chat();
        }
    }

    pub(crate) fn chat_visible(&self) -> bool {
        self.ivars().chat_visible.get()
    }

    /// View > Agent: opens the column for `panel_tab` and focuses the input field.
    pub(crate) fn show_chat(&self) {
        self.open_chat(PanelChange::User);
    }

    /// Opens the column for `panel_tab` with its conversation (created on first use). From menus it
    /// animates and focuses the input; on tab switches it opens immediately.
    pub(crate) fn open_chat(&self, change: PanelChange) {
        if self.is_private() {
            return;
        }
        let ivars = self.ivars();
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let key = {
            let mut tabs = ivars.tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == owner) else {
                return;
            };
            tab.chat_open = true;
            tab.chat_session.clone()
        };
        // A deleted conversation shows the empty state; the next message creates a new one.
        let session = key.as_deref().and_then(agent::session_for_key);
        if ivars.chat_panel.get().is_none() {
            let panel = ChatPanel::new(self.mtm(), session);
            root.addSubview(panel.view());
            panel.set_active(window.isKeyWindow() || window.isMainWindow());
            let divider = ChatDivider::make(self.mtm());
            root.addSubview(&divider);
            let _ = ivars.chat_panel.set(panel);
            let _ = ivars.chat_divider.set(divider);
            self.refresh_hidden_tabs_button();
            // Start the animation from the closed position (off the right edge).
            self.layout_content();
        }
        let Some(panel) = ivars.chat_panel.get() else {
            return;
        };
        panel.show_tab_session(session);
        let was_visible = ivars.chat_visible.replace(true);
        self.refresh_chat_button();
        // Persist the open state for the next launch.
        crate::app::save_all_sessions();
        panel.view().setHidden(false);
        if change == PanelChange::User {
            if !was_visible || ivars.chat_focus.borrow().is_none() {
                ivars.chat_focus.replace(self.remember_focus());
            }
            window.makeFirstResponder(Some(panel.input()));
        } else if !was_visible {
            ivars.chat_focus.replace(None);
        }
        if !was_visible {
            self.apply_chat(change == PanelChange::User);
        }
    }

    /// Closes the column; the conversation continues. Focus in the column returns to where it was
    /// before the column was opened, or to the page.
    pub(crate) fn hide_chat(&self) {
        if let Some(owner) = self.panel_tab()
            && let Some(tab) = self
                .ivars()
                .tabs
                .borrow_mut()
                .iter_mut()
                .find(|t| t.id == owner)
        {
            tab.chat_open = false;
        }
        self.close_chat_column(true);
    }

    /// Closes the column without changing the tab's open state; closes immediately unless `animate`.
    pub(crate) fn close_chat_column(&self, animate: bool) {
        let ivars = self.ivars();
        ivars.chat_visible.set(false);
        self.refresh_chat_button();
        crate::app::save_all_sessions();
        // Before the column hides, which moves its focus elsewhere.
        let focus_was_in = ivars.chat_panel.get().is_some_and(|panel| {
            ivars
                .window
                .get()
                .and_then(|w| w.firstResponder())
                .and_then(|r| r.downcast::<NSView>().ok())
                .is_some_and(|focused| focused.isDescendantOf(panel.view()))
        });
        self.apply_chat(animate);
        let saved = ivars.chat_focus.take();
        if focus_was_in {
            self.return_focus(saved, true);
        }
    }

    /// Records the conversation selected or created in the column as `panel_tab`'s.
    pub(crate) fn set_tab_chat_session(&self, session: Option<SessionId>) {
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let key = session.and_then(agent::session_key);
        let changed = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == owner) else {
                return;
            };
            let changed = tab.chat_session != key;
            tab.chat_session = key;
            changed
        };
        if changed {
            crate::app::save_all_sessions();
        }
    }

    pub(crate) fn tab_with_chat_session(&self, key: &str) -> Option<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.chat_session.as_deref() == Some(key))
            .map(|t| t.id)
    }

    /// Applies the open state; hides the column once closed.
    fn apply_chat(&self, animate: bool) {
        if animate {
            self.animate_chat();
            return;
        }
        self.layout_content();
        if !self.ivars().chat_visible.get()
            && let Some(panel) = self.ivars().chat_panel.get()
        {
            panel.view().setHidden(true);
        }
    }

    fn animate_chat(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes a context valid for the duration of the animation.
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(CHAT_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.layout_content();
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            // Views placed from the page frame (the new tab page) read it mid-animation, so place
            // them again at the final size.
            this.layout_content();
            let ivars = this.ivars();
            if !ivars.chat_visible.get()
                && let Some(panel) = ivars.chat_panel.get()
            {
                panel.view().setHidden(true);
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }

    /// Resizes during a drag to cursor position `x`, measured from the window's left edge.
    fn resize_chat(&self, x: f64) {
        let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) else {
            return;
        };
        let width = (root.bounds().size.width - x).clamp(CHAT_MIN_WIDTH, CHAT_MAX_WIDTH);
        let fitted = self.fitted_chat_width();
        // Settings hold the column narrower than its own width, which only a drag to less changes.
        if fitted < self.ivars().chat_width.get() && width > fitted - DRAG_TOLERANCE {
            return;
        }
        self.ivars().chat_width.set(width);
        self.layout_content();
    }

    /// Called from layout_content. `right` is the column's right edge (inset from the window edge),
    /// `bottom` the top of the bottom terminal, `height` the height from there to the toolbar.
    pub(crate) fn layout_chat(&self, right: f64, bottom: f64, height: f64) {
        let ivars = self.ivars();
        let width = self.fitted_chat_width();
        let visible = ivars.chat_visible.get();
        if let Some(panel) = ivars.chat_panel.get() {
            // When closed, slide right out of the window (there is margin to the right of `right`).
            let x = if visible {
                right - width
            } else {
                right + super::layout::PAGE_MARGIN
            };
            let frame = objc2_foundation::NSRect::new(
                objc2_foundation::NSPoint::new(x, bottom),
                objc2_foundation::NSSize::new(width, height),
            );
            let view = panel.view();
            let current = view.frame();
            if current.size != frame.size {
                // Resizing the inner web view inside an animation can snap back to the old size,
                // so change the size immediately outside the animation.
                NSAnimationContext::beginGrouping();
                let context = NSAnimationContext::currentContext();
                context.setDuration(0.0);
                context.setAllowsImplicitAnimation(false);
                view.setFrame(objc2_foundation::NSRect::new(current.origin, frame.size));
                NSAnimationContext::endGrouping();
            }
            // Animate only the position (the horizontal slide).
            view.setFrameOrigin(frame.origin);
        }
        if let Some(divider) = ivars.chat_divider.get() {
            divider.setHidden(!visible);
            divider.setFrame(objc2_foundation::NSRect::new(
                // Centered in the gap next to the page.
                objc2_foundation::NSPoint::new(
                    right - width - f64::midpoint(super::layout::PAGE_MARGIN, CHAT_DIVIDER_WIDTH),
                    bottom,
                ),
                objc2_foundation::NSSize::new(CHAT_DIVIDER_WIDTH, height),
            ));
            if let Some(window) = ivars.window.get() {
                window.invalidateCursorRectsForView(divider);
            }
        }
    }
}
