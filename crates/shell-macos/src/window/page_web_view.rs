// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tab web view that adds AI items (summarize, ask, explain selection) to the context menu.

use std::cell::Cell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSEvent, NSEventPhase, NSEventType, NSMenu, NSMenuItem, NSResponder,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSError, NSObject, NSRect, NSString};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

use noctis_agent::adapter::AgentKind;

use crate::agent;
use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::window::{WindowController, controller_for_window, held_mouse_button};

/// Identifier of WebKit's "Copy" context menu item, present only when text is selected.
const COPY_ITEM_IDENTIFIER: &str = "WKMenuItemIdentifierCopy";
/// Only in the menu of an empty part of the page (no link, image, selection or field).
const RELOAD_ITEM_IDENTIFIER: &str = "WKMenuItemIdentifierReload";

const TAB_KEY: u16 = 48;

const SELECTION_MAX_CHARS: usize = 4000;

define_class!(
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPageWebView"]
    pub(crate) struct PageWebView;

    impl PageWebView {
        /// When the user focuses it (a click in it or a key such as Tab) while in Split View,
        /// make this pane the active tab.
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: Calls WKWebView's implementation (no arguments, returns BOOL).
            let accepted: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if accepted
                && is_focused_by_user(self)
                && let Some(controller) = self.window().and_then(|w| controller_for_window(&w))
            {
                controller.focus_split_web_view(self);
            }
            accepted
        }

        /// Under the new tab page, Tab goes to the page's search field: a web view that has
        /// loaded nothing would swallow it.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let moved = event.keyCode() == TAB_KEY
                && self
                    .window()
                    .and_then(|w| controller_for_window(&w))
                    .is_some_and(|controller| controller.focus_new_tab_page_over(self));
            if !moved {
                // SAFETY: Calls WKWebView's implementation with the received event unchanged.
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(controller) = self.window().and_then(|w| controller_for_window(&w)) {
                controller.find_position_lost(self);
            }
            // SAFETY: Calls WKWebView's implementation with the received event unchanged.
            unsafe { msg_send![super(self), mouseDown: event] }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            // SAFETY: Calls WKWebView's implementation with the received event unchanged.
            unsafe { msg_send![super(self), scrollWheel: event] }
            if event.phase().contains(NSEventPhase::Began) {
                crate::swipe_shadow::watch(self);
            }
        }

        /// A two-finger tap can be released before WebKit reads the button state, which pages
        /// then see as a right press with no buttons held.
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            if let Some(controller) = self.window().and_then(|w| controller_for_window(&w)) {
                controller.find_position_lost(self);
            }
            held_mouse_button::while_held(held_mouse_button::RIGHT_BUTTON, || {
                // SAFETY: Calls WKWebView's implementation with the received event unchanged.
                let _: () = unsafe { msg_send![super(self), rightMouseDown: event] };
            });
        }

        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, event: &NSEvent) {
            // SAFETY: Calls WKWebView's implementation with the received arguments unchanged.
            let _: () = unsafe { msg_send![super(self), willOpenMenu: menu, withEvent: event] };
            if let Some(controller) = self.window().and_then(|w| controller_for_window(&w)) {
                controller.add_peek_menu_item(menu);
                controller.add_page_menu_items(menu);
            }
        }
    }
);

impl PageWebView {
    pub(crate) fn make(
        mtm: MainThreadMarker,
        frame: NSRect,
        configuration: &WKWebViewConfiguration,
    ) -> Retained<WKWebView> {
        // SAFETY: WKWebView's designated initializer, called with correctly typed arguments.
        let this: Retained<Self> = unsafe {
            msg_send![Self::alloc(mtm), initWithFrame: frame, configuration: configuration]
        };
        let web_view = Retained::into_super(this);
        crate::webkit::suppress_page_focus(&web_view);
        web_view
    }
}

/// Seconds an event stays the reason for a focus change.
const USER_EVENT_MAX_AGE: f64 = 1.0;

/// The event behind a focus change, as far as it matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusEvent {
    /// A mouse button pressed inside the view.
    PressInside,
    /// A mouse button pressed elsewhere.
    PressOutside,
    Key,
    Other,
}

fn focuses_by_user(event: FocusEvent, age: f64) -> bool {
    matches!(event, FocusEvent::PressInside | FocusEvent::Key) && age <= USER_EVENT_MAX_AGE
}

/// Whether the event being handled is the user's click in `view` or key press in its window.
fn is_focused_by_user(view: &NSView) -> bool {
    let mtm = view.mtm();
    let Some(event) = objc2_app_kit::NSApplication::sharedApplication(mtm).currentEvent() else {
        return false;
    };
    let same_window = event
        .window(mtm)
        .zip(view.window())
        .is_some_and(|(a, b)| crate::ui::is_same_object(&*a, &*b));
    let kind = match event.r#type() {
        _ if !same_window => FocusEvent::Other,
        NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown => {
            let point = view.convertPoint_fromView(event.locationInWindow(), None);
            if view.mouse_inRect(point, view.bounds()) {
                FocusEvent::PressInside
            } else {
                FocusEvent::PressOutside
            }
        }
        NSEventType::KeyDown => FocusEvent::Key,
        _ => FocusEvent::Other,
    };
    let age = objc2_foundation::NSProcessInfo::processInfo().systemUptime() - event.timestamp();
    focuses_by_user(kind, age)
}

impl WindowController {
    /// Explaining the selected text goes near the top (after Preview Link); translating,
    /// summarizing and asking about the page only over an empty part of it. The agent items are
    /// not added in private windows.
    fn add_page_menu_items(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        let items = menu.itemArray();
        let has = |identifier: &str| {
            items.iter().any(|item| {
                item.identifier()
                    .is_some_and(|id| id.to_string() == identifier)
            })
        };
        let selected = has(COPY_ITEM_IDENTIFIER);
        let empty_area = has(RELOAD_ITEM_IDENTIFIER);
        let (known, agent) = self.page_agent();
        if selected && !self.is_private() {
            let mut at = items
                .iter()
                .position(|item| item.action() == Some(sel!(peekContextLink:)))
                .map_or(0, |peek| peek + 1);
            for (title, action) in [
                (
                    tr!("window-ai-explain-selection-inline"),
                    sel!(explainSelectionInline:),
                ),
                (
                    tr!(
                        "window-ai-explain-selection",
                        known = known,
                        agent = agent.clone()
                    ),
                    sel!(explainSelection:),
                ),
            ] {
                let item = menu_item(mtm, &title, Some(action), "");
                item.set_target_action(self, action);
                menu.insertItem_atIndex(&item, isize::try_from(at).unwrap_or(isize::MAX));
                at += 1;
            }
            menu.insertItem_atIndex(
                &NSMenuItem::separatorItem(mtm),
                isize::try_from(at).unwrap_or(isize::MAX),
            );
        }
        if !empty_area {
            return;
        }
        let translate = match self.active_translation() {
            super::translation::Translation::Original => tr!("menu-translate-page"),
            _ => tr!("menu-show-original"),
        };
        let mut groups = vec![vec![(translate, sel!(translatePage:))]];
        if !self.is_private() {
            groups.push(vec![
                (
                    tr!("menu-summarize-page", known = known, agent = agent.clone()),
                    sel!(summarizePage:),
                ),
                (
                    tr!("menu-ask-about-page", known = known, agent = agent),
                    sel!(askAboutPage:),
                ),
            ]);
        }
        for group in groups {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            for (title, action) in group {
                let item = menu_item(mtm, &title, Some(action), "");
                item.set_target_action(self, action);
                menu.addItem(&item);
            }
        }
    }

    /// Fluent arguments `known` ("yes" or "no") and `agent` naming the agent page questions go
    /// to: the conversation of the tab whose agent column is shown (in Split View, the left tab),
    /// or else the Claude Code conversation a question starts. Unknown in private windows.
    pub(crate) fn page_agent(&self) -> (&'static str, String) {
        if self.is_private() {
            return ("no", String::new());
        }
        let tab = self.panel_tab().and_then(|owner| {
            self.ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| t.id == owner)
                .map(|t| (t.chat_session.clone(), t.scope.space().cloned()))
        });
        let Some((key, space)) = tab else {
            return ("no", String::new());
        };
        let sessions = agent::sessions();
        let session = key
            .as_deref()
            .and_then(agent::session_for_key)
            .filter(|id| {
                sessions.iter().any(|s| {
                    s.id == *id && Some(&s.space) == space.as_ref() && s.kind != AgentKind::External
                })
            });
        let name = session.map_or_else(
            || agent::kind_display_name(AgentKind::ClaudeCode),
            agent::display_name,
        );
        ("yes", name)
    }

    /// Main menu items for page questions name the agent; called when the menu is validated.
    pub(crate) fn refresh_page_agent_item(&self, item: &NSMenuItem) {
        let (known, agent) = self.page_agent();
        let title = if item.action() == Some(sel!(summarizePage:)) {
            tr!("menu-summarize-page", known = known, agent = agent)
        } else if item.action() == Some(sel!(askAboutPage:)) {
            tr!("menu-ask-about-page", known = known, agent = agent)
        } else {
            return;
        };
        item.setTitle(&NSString::from_str(&title));
    }

    /// Opens the chat with the active tab attached; sends `prompt` immediately if given.
    pub(crate) fn ask_ai_about_page(&self, prompt: Option<&str>) {
        self.ask_ai_about_page_as(prompt.map(|text| (text, text)));
    }

    /// `ask_ai_about_page` with the text shown in the chat and the text sent to the agent, which
    /// marks page text in it as untrusted.
    pub(crate) fn ask_ai_about_page_as(&self, prompt: Option<(&str, &str)>) {
        if self.is_private() {
            return;
        }
        let Some(tab) = self.agent_tabs().into_iter().find(|tab| tab.active) else {
            return;
        };
        let Some(space) = tab.scope.space().cloned() else {
            return;
        };
        if !self.chat_visible() {
            self.show_chat();
        }
        if let Some(panel) = self.chat_panel() {
            panel.ask_about_tab(tab.id.raw(), &space, prompt);
        }
    }

    /// Does nothing when no text is selected.
    pub(crate) fn explain_selection(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let this = Cell::new(Some(self.retain()));
        let completion = RcBlock::new(move |result: *mut AnyObject, _error: *mut NSError| {
            let Some(this) = this.take() else { return };
            // SAFETY: WebKit calls this on the main thread with the result or nil.
            let text = unsafe { result.as_ref() }
                .and_then(|r| r.downcast_ref::<NSString>().map(ToString::to_string))
                .unwrap_or_default();
            let text = text.trim();
            if text.is_empty() {
                return;
            }
            let quoted: String = text.chars().take(SELECTION_MAX_CHARS).collect();
            let quoted = quoted
                .lines()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n");
            let prompt = tr!("window-ai-explain-selection-prompt");
            let shown = format!("{prompt}\n\n{quoted}");
            let sent = format!("{prompt}\n\n{}", noctis_agent::mcp::mark_untrusted(&quoted));
            this.ask_ai_about_page_as(Some((&shown, &sent)));
        });
        // The page cannot replace getSelection in the client world.
        web_view.evaluate_in_client_world("String(window.getSelection() || '')", Some(&completion));
    }
}

#[cfg(test)]
mod tests {
    use super::{FocusEvent, focuses_by_user};

    #[test]
    fn only_the_users_click_or_key_switches_panes() {
        assert!(focuses_by_user(FocusEvent::PressInside, 0.0));
        assert!(focuses_by_user(FocusEvent::Key, 0.2));
        assert!(
            !focuses_by_user(FocusEvent::PressOutside, 0.0),
            "click elsewhere"
        );
        assert!(
            !focuses_by_user(FocusEvent::Other, 0.0),
            "no user event (page script)"
        );
        assert!(
            !focuses_by_user(FocusEvent::PressInside, 5.0),
            "an old click"
        );
    }
}
