// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Chat with an AI agent in the column on the right of the window.
//!
//! - Top: session picker (sessions of all spaces, grouped by space), new chat, more actions.
//! - Middle: the conversation in an offline WKWebView (`chat.html`).
//! - Bottom: input field (Enter sends, Shift+Enter inserts a newline) and the send/stop button.
//!
//! Sessions and history are owned by `crate::agent`; this module only renders its `agent::Update`s.

use std::cell::{Cell, OnceCell, RefCell};

use noctis_agent::adapter::AgentKind;
use noctis_agent::transcript::Change;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor,
    NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSEventModifierFlags, NSFont, NSImage,
    NSImageSymbolConfiguration, NSLayoutConstraint, NSMenu, NSMenuItem, NSPopUpButton,
    NSScrollView, NSStackView, NSTextDelegate, NSTextField, NSTextView, NSTextViewDelegate, NSView,
    NSVisualEffectView,
};
use objc2_foundation::{
    NSArray, NSNotification, NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSString,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationType, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use serde_json::{Value, json};

use crate::agent::{self, SessionId, Update};
use crate::agent_prompts::{PromptDelivery, PromptTarget};
use crate::cocoa::{
    NavigationActionExt, TargetAction, WebViewExt, menu_item, set_represented_object,
};
use crate::space::{Scope, SpaceId};
use crate::ui::tokens::{color, radius, spacing};
use crate::ui::{self, secondary_symbol_button};
use crate::window::{
    IconButton, TabId, WindowController, all_controllers, controller_for_view, toolbar_button,
    toolbar_symbol,
};

/// Alpha of the window background tint over the column's backdrop while active; higher than the sidebar for legibility.
const HIDDEN_TABS_SYMBOL: &str = "eye.slash";

const BACKDROP_ACTIVE_TINT_ALPHA: f64 = 0.85;

/// Same, while inactive (25% translucent).
const BACKDROP_INACTIVE_TINT_ALPHA: f64 = 0.75;

/// Column width (default, min, max), in points.
pub(crate) const CHAT_DEFAULT_WIDTH: f64 = 360.0;
pub(crate) const CHAT_MIN_WIDTH: f64 = 280.0;
pub(crate) const CHAT_MAX_WIDTH: f64 = 640.0;

/// NSUserDefaults key for the column width.
pub(crate) const DEFAULTS_CHAT_WIDTH: &str = "ChatWidth";

/// Height of the session picker row, in points.
const HEADER_HEIGHT: f64 = 36.0;

/// Points.
const INPUT_HEIGHT: f64 = 88.0;

/// Height of the row below the input (attach button, attached tabs, send button), in points.
const INPUT_BOTTOM_ROW_HEIGHT: f64 = 34.0;

/// Maximum attached-tab title length, in characters.
const CHIP_TITLE_MAX_CHARS: usize = 16;

/// Points.
const PADDING: f64 = spacing::STANDARD;

/// Outer margin of the input (sides and bottom), matching the conversation's side margin.
const INPUT_MARGIN: f64 = spacing::MEDIUM;

/// Inset of the text inside the input (sides and top), in points.
const INPUT_TEXT_INSET: f64 = spacing::MEDIUM;

const INPUT_CORNER_RADIUS: f64 = radius::PANEL;

const SEND_SYMBOL_POINT_SIZE: f64 = 22.0;

/// Maximum title length in menus, in characters.
const TITLE_MAX_CHARS: usize = 40;

const CHAT_HTML: &str = include_str!("chat.html");

/// Replaced in chat.html with the UI strings (a JSON object) and the UI language.
const CHAT_STRINGS_MARKER: &str = "/*STRINGS*/{}";
const CHAT_LANG_MARKER: &str = "/*LANG*/";

/// Separates the agent and space id in a new-chat menu item's represented value.
const NEW_CHAT_SEPARATOR: char = '\u{1f}';

mod swift;

#[derive(Default)]
pub(crate) struct ChatPanelIvars {
    root: OnceCell<Retained<NSVisualEffectView>>,
    popup: OnceCell<Retained<NSPopUpButton>>,
    web_view: OnceCell<Retained<WKWebView>>,
    input: OnceCell<Retained<NSTextView>>,
    placeholder: OnceCell<Retained<NSTextField>>,
    send: OnceCell<Retained<NSButton>>,
    /// Lists the window's hidden tabs; shown only while there are any.
    hidden_tabs: OnceCell<Retained<IconButton>>,
    /// Set instead of the AppKit header and input box when they are drawn in Swift.
    swift: OnceCell<swift::Parts>,
    hidden_tab_count: Cell<usize>,
    attach: OnceCell<Retained<IconButton>>,
    chips: OnceCell<Retained<NSStackView>>,
    /// Tab keys to attach to the next message.
    attached: RefCell<Vec<u64>>,
    session: Cell<Option<SessionId>>,
    /// Scripts cannot run until chat.html has loaded.
    loaded: Cell<bool>,
    /// Quick prompt ID and active tab key while the user picks a tab to compare with.
    pending_compare: RefCell<Option<(String, u64)>>,
}

define_class!(
    /// Chat column of one window.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisChatPanel"]
    #[ivars = ChatPanelIvars]
    pub(crate) struct ChatPanel;

    impl ChatPanel {
        #[unsafe(method(sendMessage:))]
        fn send_message(&self, _sender: Option<&AnyObject>) {
            self.send_or_stop();
        }

        #[unsafe(method(selectSession:))]
        fn select_session(&self, sender: Option<&NSMenuItem>) {
            if let Some(item) = sender {
                self.show_session(SessionId::from_tag(item.tag()));
            }
        }

        #[unsafe(method(showNewChatMenu:))]
        fn show_new_chat_menu(&self, sender: Option<&NSButton>) {
            if let Some(button) = sender {
                let menu = self.new_chat_menu();
                pop_up_below(&menu, button);
            }
        }

        #[unsafe(method(newChat:))]
        fn new_chat(&self, sender: Option<&NSMenuItem>) {
            let spec = sender
                .and_then(NSMenuItem::representedObject)
                .and_then(|object| object.downcast::<NSString>().ok())
                .map_or_default(|s| s.to_string());
            if let Some((kind, space)) = spec.split_once(NEW_CHAT_SEPARATOR)
                && let Some(kind) = AgentKind::from_key(kind)
            {
                self.start_new_chat(&SpaceId::new(space), kind);
            }
        }

        #[unsafe(method(showHiddenTabsMenu:))]
        fn show_hidden_tabs_menu(&self, sender: Option<&NSButton>) {
            if let Some(button) = sender {
                let menu = self.hidden_tabs_menu();
                pop_up_below(&menu, button);
            }
        }

        #[unsafe(method(showHiddenTab:))]
        fn show_hidden_tab(&self, sender: Option<&NSMenuItem>) {
            if let Some(id) = sender.and_then(|item| TabId::from_tag(item.tag())) {
                crate::window::show_hidden_tab(id.raw());
            }
        }

        #[unsafe(method(showMoreMenu:))]
        fn show_more_menu(&self, sender: Option<&NSButton>) {
            if let Some(button) = sender {
                let menu = self.more_menu();
                pop_up_below(&menu, button);
            }
        }

        #[unsafe(method(showAttachMenu:))]
        fn show_attach_menu(&self, sender: Option<&NSButton>) {
            if let Some(button) = sender {
                let menu = self.attach_menu();
                menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(0.0, 0.0), Some(button));
            }
        }

        /// The user picked the other tab for a comparison quick prompt.
        #[unsafe(method(compareWithTab:))]
        fn compare_with_tab(&self, sender: Option<&NSMenuItem>) {
            let other = sender.and_then(|item| u64::try_from(item.tag()).ok());
            if let (Some((prompt, active)), Some(other)) = (self.ivars().pending_compare.take(), other) {
                self.send_quick_prompt(&prompt, &[active, other]);
            }
        }

        /// "…" > save this conversation as a recipe.
        #[unsafe(method(saveAsRecipe:))]
        fn save_as_recipe(&self, _sender: Option<&AnyObject>) {
            if let (Some(session), Some(controller)) =
                (self.ivars().session.get(), controller_for_view(self.view()))
            {
                controller.save_session_as_recipe(session);
            }
        }

        #[unsafe(method(toggleAttachment:))]
        fn toggle_attachment(&self, sender: Option<&NSMenuItem>) {
            let Some(key) = sender.and_then(|item| u64::try_from(item.tag()).ok()) else {
                return;
            };
            {
                let mut attached = self.ivars().attached.borrow_mut();
                if let Some(index) = attached.iter().position(|k| *k == key) {
                    attached.remove(index);
                } else {
                    attached.push(key);
                }
            }
            self.refresh_chips();
        }

        #[unsafe(method(removeAttachment:))]
        fn remove_attachment(&self, sender: Option<&NSButton>) {
            if let Some(key) = sender.and_then(|b| u64::try_from(b.tag()).ok()) {
                self.ivars().attached.borrow_mut().retain(|k| *k != key);
                self.refresh_chips();
            }
        }

        #[unsafe(method(copyExternalCommand:))]
        fn copy_external_command(&self, _sender: Option<&AnyObject>) {
            if let Some((command, _)) = self.ivars().session.get().and_then(agent::external_setup) {
                copy_to_pasteboard(&command);
            }
        }

        #[unsafe(method(copyExternalConfig:))]
        fn copy_external_config(&self, _sender: Option<&AnyObject>) {
            if let Some((_, config)) = self.ivars().session.get().and_then(agent::external_setup) {
                copy_to_pasteboard(&config);
            }
        }

        #[unsafe(method(clearChat:))]
        fn clear_chat(&self, _sender: Option<&AnyObject>) {
            if let Some(session) = self.ivars().session.get() {
                agent::clear_session(session);
            }
        }

        #[unsafe(method(deleteChat:))]
        fn delete_chat(&self, _sender: Option<&AnyObject>) {
            if let Some(session) = self.ivars().session.get() {
                self.ivars().session.set(None);
                agent::delete_session(session);
                self.show_session(None);
            }
        }

        #[unsafe(method(toggleAutoApprove:))]
        fn toggle_auto_approve(&self, _sender: Option<&AnyObject>) {
            if let Some(session) = self.ivars().session.get() {
                agent::set_auto_approve(session, !agent::auto_approve(session));
            }
        }

        #[unsafe(method(selectModel:))]
        fn select_model(&self, sender: Option<&NSMenuItem>) {
            if let Some(session) = self.ivars().session.get() {
                let mut settings = agent::model_settings(session);
                settings.model = represented_choice(sender);
                agent::set_model_settings(session, settings);
            }
        }

        /// Toggles delegating browser operation to Haiku.
        #[unsafe(method(toggleDelegate:))]
        fn toggle_delegate(&self, _sender: Option<&AnyObject>) {
            if let Some(session) = self.ivars().session.get() {
                let mut settings = agent::model_settings(session);
                settings.delegate = !settings.delegate;
                agent::set_model_settings(session, settings);
            }
        }

        #[unsafe(method(selectEffort:))]
        fn select_effort(&self, sender: Option<&NSMenuItem>) {
            if let Some(session) = self.ivars().session.get() {
                let mut settings = agent::model_settings(session);
                settings.effort = represented_choice(sender);
                agent::set_model_settings(session, settings);
            }
        }

        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            let action = item.action();
            let session = self.ivars().session.get();
            if action == Some(sel!(toggleAutoApprove:)) {
                let on = session.is_some_and(agent::auto_approve);
                item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            }
            if action == Some(sel!(toggleDelegate:)) {
                let on = session.is_some_and(|s| agent::model_settings(s).delegate);
                item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            }
            let needs_session = action == Some(sel!(clearChat:))
                || action == Some(sel!(deleteChat:))
                || action == Some(sel!(toggleAutoApprove:));
            !needs_session || session.is_some()
        }
    }

    unsafe impl NSObjectProtocol for ChatPanel {}

    unsafe impl NSTextDelegate for ChatPanel {
        #[unsafe(method(textDidChange:))]
        fn text_did_change(&self, _notification: &NSNotification) {
            self.refresh_input_state();
        }
    }

    unsafe impl NSTextViewDelegate for ChatPanel {
        /// Enter sends; Shift+Enter (or Option+Enter) inserts a newline. Tab and Shift+Tab move the
        /// focus (Option+Tab inserts a tab). Not called while an input method composes text.
        #[unsafe(method(textView:doCommandBySelector:))]
        fn text_view_do_command(&self, text_view: &NSTextView, selector: Sel) -> bool {
            let newline = selector == sel!(insertNewline:);
            let modifiers = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .map_or(NSEventModifierFlags::empty(), |event| event.modifierFlags());
            let send = newline && !modifiers.contains(NSEventModifierFlags::Shift);
            let next = selector == sel!(insertTab:);
            let previous = selector == sel!(insertBacktab:);
            if send {
                self.send_or_stop();
            } else if let Some(window) = text_view.window().filter(|_| next || previous) {
                if next {
                    window.selectKeyViewFollowingView(text_view);
                } else {
                    window.selectKeyViewPrecedingView(text_view);
                }
            }
            send || next || previous
        }
    }

    unsafe impl WKNavigationDelegate for ChatPanel {
        /// Blocks navigation inside the conversation view; links open in a new tab in the session's space.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            let url = action.request_url().and_then(|u| u.absoluteString()).map(|u| u.to_string());
            let initial = !self.ivars().loaded.get() && action.navigation_type() == WKNavigationType::Other;
            if !initial
                && action.navigation_type() == WKNavigationType::LinkActivated
                && let Some(url) = url.as_deref()
            {
                if let Some(answer) = url.strip_prefix(APPROVAL_SCHEME) {
                    self.answer_approval(answer);
                } else if let Some(tab) = url.strip_prefix(SHOW_TAB_SCHEME) {
                    if let Ok(tab) = tab.parse() {
                        crate::window::show_hidden_tab(tab);
                    }
                } else if let Some(prompt) = url.strip_prefix(PROMPT_SCHEME) {
                    self.quick_prompt_link(prompt);
                } else {
                    self.open_link(url);
                }
            }
            decision_handler.call((if initial {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            if !self.ivars().loaded.replace(true) {
                self.render();
            }
        }

        /// Loads the view again if its process ended (e.g. reclaimed for memory); render redraws
        /// the conversation once it has loaded.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn process_did_terminate(&self, web_view: &WKWebView) {
            self.ivars().loaded.set(false);
            web_view.load_html(&chat_html(), None);
        }
    }
);

impl SessionId {
    fn tag(self) -> isize {
        isize::try_from(self.raw()).unwrap_or(isize::MAX)
    }

    fn from_tag(tag: isize) -> Option<Self> {
        u64::try_from(tag)
            .ok()
            .filter(|t| *t > 0)
            .map(SessionId::from_raw)
    }
}

impl ChatPanel {
    /// Builds the column (see `view()`). `initial` is the conversation to show first (the active tab's).
    pub(crate) fn new(mtm: MainThreadMarker, initial: Option<SessionId>) -> Retained<Self> {
        let this: Retained<Self> = {
            let this = Self::alloc(mtm).set_ivars(ChatPanelIvars::default());
            // SAFETY: Calls NSObject's `init`.
            unsafe { msg_send![super(this), init] }
        };
        this.build();
        this.ivars().session.set(initial);
        this.refresh_sessions();
        this.refresh_input_state();
        this
    }

    pub(crate) fn view(&self) -> &NSVisualEffectView {
        self.ivars().root.get().expect("built in new")
    }

    /// Focused when the column opens.
    pub(crate) fn input(&self) -> &NSTextView {
        self.ivars().input.get().expect("built in new")
    }

    #[expect(
        clippy::too_many_lines,
        reason = "builds the column's views and constraints in one place"
    )]
    fn build(&self) {
        let mtm = self.mtm();
        let root = ui::chrome_backdrop(mtm);
        // Rounded panel matching the page.
        ui::round_corners(&root, radius::PANEL);
        root.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        root.setClipsToBounds(true);
        if self.build_swift(&root) {
            return;
        }

        // Top: session picker, new chat and more actions.
        let popup =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
        popup.setBordered(false);
        popup.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        popup.setTranslatesAutoresizingMaskIntoConstraints(false);
        // Long titles shrink and truncate instead of overlapping the buttons on the right.
        popup.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        popup.setContentHuggingPriority_forOrientation(
            750.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        popup.setAccessibilityLabel(Some(&NSString::from_str(&tr!("agent-chat-picker"))));
        root.addSubview(&popup);
        // Right-hand buttons look like toolbar buttons (background on hover).
        let new_chat = toolbar_button(
            mtm,
            "noctis.chat.new",
            toolbar_symbol("square.and.pencil", &tr!("agent-chat-new")).as_deref(),
            &tr!("agent-chat-new"),
            self,
            sel!(showNewChatMenu:),
        );
        root.addSubview(&new_chat);
        let hidden_tabs = toolbar_button(
            mtm,
            "noctis.chat.hidden-tabs",
            toolbar_symbol(HIDDEN_TABS_SYMBOL, &tr!("agent-chat-hidden-tabs")).as_deref(),
            &tr!("agent-chat-hidden-tabs"),
            self,
            sel!(showHiddenTabsMenu:),
        );
        hidden_tabs.setHidden(true);
        root.addSubview(&hidden_tabs);
        let more = toolbar_button(
            mtm,
            "noctis.chat.more",
            toolbar_symbol("ellipsis", &tr!("agent-chat-more")).as_deref(),
            &tr!("agent-chat-more"),
            self,
            sel!(showMoreMenu:),
        );
        root.addSubview(&more);
        let top_line = separator(mtm);
        root.addSubview(&top_line);

        // Middle: conversation.
        let web_view = make_chat_web_view(mtm);
        // SAFETY: The delegate is weak; WindowController keeps the ChatPanel alive until the window closes.
        unsafe { web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self))) };
        web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&web_view);

        // Bottom: input.
        let input_box = NSView::new(mtm);
        let input_fill = ui::field_box(mtm, INPUT_CORNER_RADIUS);
        input_fill.setTranslatesAutoresizingMaskIntoConstraints(false);
        input_box.addSubview(&input_fill);
        input_box.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&input_box);
        let (scroll, input, placeholder) = self.make_input();
        input_box.addSubview(&scroll);
        input_box.addSubview(&placeholder);
        let send = secondary_symbol_button(
            mtm,
            "arrow.up.circle.fill",
            &tr!("agent-chat-send"),
            self,
            sel!(sendMessage:),
        );
        send.setImage(send_symbol("arrow.up.circle.fill", &tr!("agent-chat-send")).as_deref());
        send.setToolTip(Some(&NSString::from_str(&tr!("agent-chat-send-tooltip"))));
        input_box.addSubview(&send);
        // Bottom left: attach button and attached tabs.
        let attach = toolbar_button(
            mtm,
            "noctis.chat.attach",
            toolbar_symbol("paperclip", &tr!("agent-chat-attach")).as_deref(),
            &tr!("agent-chat-attach"),
            self,
            sel!(showAttachMenu:),
        );
        input_box.addSubview(&attach);
        let chips = NSStackView::new(mtm);
        chips.setOrientation(objc2_app_kit::NSUserInterfaceLayoutOrientation::Horizontal);
        chips.setSpacing(spacing::SMALL);
        chips.setTranslatesAutoresizingMaskIntoConstraints(false);
        // When space runs out, clip the trailing tabs.
        chips.setClippingResistancePriority_forOrientation(
            250.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        input_box.addSubview(&chips);

        let constraints = [
            popup
                .centerYAnchor()
                .constraintEqualToAnchor_constant(&root.topAnchor(), HEADER_HEIGHT / 2.0),
            popup
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), PADDING),
            popup
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&hidden_tabs.leadingAnchor(), -PADDING),
            hidden_tabs
                .trailingAnchor()
                .constraintEqualToAnchor(&new_chat.leadingAnchor()),
            hidden_tabs
                .centerYAnchor()
                .constraintEqualToAnchor(&popup.centerYAnchor()),
            new_chat
                .trailingAnchor()
                .constraintEqualToAnchor(&more.leadingAnchor()),
            new_chat
                .centerYAnchor()
                .constraintEqualToAnchor(&popup.centerYAnchor()),
            more.centerYAnchor()
                .constraintEqualToAnchor(&popup.centerYAnchor()),
            more.trailingAnchor()
                .constraintEqualToAnchor_constant(&root.trailingAnchor(), -PADDING / 2.0),
            top_line
                .topAnchor()
                .constraintEqualToAnchor_constant(&root.topAnchor(), HEADER_HEIGHT),
            top_line
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            top_line
                .trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            web_view
                .topAnchor()
                .constraintEqualToAnchor(&top_line.bottomAnchor()),
            web_view
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            web_view
                .trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            web_view
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&input_box.topAnchor(), -PADDING),
            input_box
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), INPUT_MARGIN),
            input_box
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&root.trailingAnchor(), -INPUT_MARGIN),
            input_box
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&root.bottomAnchor(), -INPUT_MARGIN),
            input_fill
                .topAnchor()
                .constraintEqualToAnchor(&input_box.topAnchor()),
            input_fill
                .bottomAnchor()
                .constraintEqualToAnchor(&input_box.bottomAnchor()),
            input_fill
                .leadingAnchor()
                .constraintEqualToAnchor(&input_box.leadingAnchor()),
            input_fill
                .trailingAnchor()
                .constraintEqualToAnchor(&input_box.trailingAnchor()),
            input_box
                .heightAnchor()
                .constraintEqualToConstant(INPUT_HEIGHT),
            attach
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&input_box.leadingAnchor(), 3.0),
            attach
                .centerYAnchor()
                .constraintEqualToAnchor(&send.centerYAnchor()),
            chips
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&attach.trailingAnchor(), 2.0),
            chips
                .centerYAnchor()
                .constraintEqualToAnchor(&send.centerYAnchor()),
            chips
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&send.leadingAnchor(), -6.0),
            send.trailingAnchor()
                .constraintEqualToAnchor_constant(&input_box.trailingAnchor(), -7.0),
            send.bottomAnchor()
                .constraintEqualToAnchor_constant(&input_box.bottomAnchor(), -7.0),
        ];
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&constraints));
        place_input(&input_box, &scroll, &placeholder);

        let ivars = self.ivars();
        let _ = ivars.root.set(root);
        let _ = ivars.popup.set(popup);
        let _ = ivars.web_view.set(web_view.clone());
        let _ = ivars.input.set(input);
        let _ = ivars.placeholder.set(placeholder);
        let _ = ivars.send.set(send);
        let _ = ivars.hidden_tabs.set(hidden_tabs);
        let _ = ivars.attach.set(attach);
        let _ = ivars.chips.set(chips);
        web_view.load_html(&chat_html(), None);
    }

    /// The message input and its placeholder, which go in the input box.
    fn make_input(
        &self,
    ) -> (
        Retained<NSScrollView>,
        Retained<NSTextView>,
        Retained<NSTextField>,
    ) {
        let mtm = self.mtm();
        let scroll = NSTextView::scrollableTextView(mtm);
        scroll.setDrawsBackground(false);
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        let input = scroll
            .documentView()
            .and_then(|view| view.downcast::<NSTextView>().ok())
            .expect("scrollableTextView holds an NSTextView");
        input.setRichText(false);
        input.setAllowsUndo(true);
        input.setDrawsBackground(false);
        input.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        input.setTextContainerInset(NSSize::new(0.0, INPUT_TEXT_INSET - 2.0));
        // Writing Tools from the context menu only, without the floating button.
        input.setWritingToolsBehavior(objc2_app_kit::NSWritingToolsBehavior::Limited);
        input.setAccessibilityLabel(Some(&NSString::from_str(&tr!("agent-chat-message"))));
        // The delegate is weak; WindowController keeps the ChatPanel alive until the window closes.
        input.setDelegate(Some(ProtocolObject::from_ref(self)));
        let placeholder = NSTextField::labelWithString(
            &NSString::from_str(&tr!("agent-chat-message-placeholder")),
            mtm,
        );
        placeholder.setTextColor(Some(&NSColor::placeholderTextColor()));
        placeholder.setTranslatesAutoresizingMaskIntoConstraints(false);
        (scroll, input, placeholder)
    }

    /// Sends, or stops while a reply is in progress.
    fn send_or_stop(&self) {
        let ivars = self.ivars();
        if let Some(session) = ivars.session.get()
            && agent::is_busy(session)
        {
            agent::cancel(session);
            return;
        }
        let input = self.input();
        let text = input.string().to_string();
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if text == "/clear" {
            input.setString(&NSString::from_str(""));
            self.refresh_input_state();
            if let Some(session) = ivars.session.get() {
                agent::clear_session(session);
            }
            return;
        }
        // Without a session, create a Claude Code session in the window's space.
        let session = if let Some(session) = ivars.session.get() {
            session
        } else {
            let Some(space) = self.window_space() else {
                return;
            };
            let Some(session) = agent::create_session(&space, AgentKind::ClaudeCode) else {
                return;
            };
            ivars.session.set(Some(session));
            self.refresh_sessions();
            self.render();
            self.notify_tab_session();
            session
        };
        if Self::session_kind(session) == Some(AgentKind::External) {
            return;
        }
        let text = text.to_owned();
        input.setString(&NSString::from_str(""));
        self.refresh_input_state();
        let tabs = std::mem::take(&mut *ivars.attached.borrow_mut());
        self.refresh_chips();
        agent::send_prompt(session, &text, &tabs);
    }

    fn session_kind(session: SessionId) -> Option<AgentKind> {
        agent::sessions()
            .into_iter()
            .find(|s| s.id == session)
            .map(|s| s.kind)
    }

    /// Space for attachments: the shown session's space, else the window's.
    fn attach_space(&self) -> Option<SpaceId> {
        let session = self.ivars().session.get();
        session
            .and_then(|id| agent::sessions().into_iter().find(|s| s.id == id))
            .map(|s| s.space)
            .or_else(|| self.window_space())
    }

    /// Tabs in the attachment space, with attached ones checked.
    fn attach_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let space = self.attach_space();
        let attached = self.ivars().attached.borrow().clone();
        let tabs: Vec<_> = all_controllers()
            .into_iter()
            .flat_map(|c| c.agent_tabs())
            .filter(|tab| space.is_some() && tab.scope.space() == space.as_ref())
            .collect();
        if tabs.is_empty() {
            let item = menu_item(mtm, &tr!("agent-chat-attach-none"), None, "");
            item.setEnabled(false);
            menu.addItem(&item);
        }
        for tab in tabs {
            let title = if tab.title.trim().is_empty() {
                tab.url.clone()
            } else {
                tab.title.clone()
            };
            let item = menu_item(
                mtm,
                &truncate(&title, TITLE_MAX_CHARS),
                Some(sel!(toggleAttachment:)),
                "",
            );
            item.set_target_action(self, sel!(toggleAttachment:));
            item.setTag(isize::try_from(tab.id.raw()).unwrap_or(-1));
            if attached.contains(&tab.id.raw()) {
                item.setState(NSControlStateValueOn);
            }
            menu.addItem(&item);
        }
        menu
    }

    /// Rebuilds the attached-tab row, dropping closed tabs.
    fn refresh_chips(&self) {
        let tabs: Vec<_> = all_controllers()
            .into_iter()
            .flat_map(|c| c.agent_tabs())
            .collect();
        let mut attached = self.ivars().attached.borrow_mut();
        attached.retain(|key| tabs.iter().any(|t| t.id.raw() == *key));
        let Some(chips) = self.ivars().chips.get() else {
            drop(attached);
            self.update_swift_composer();
            return;
        };
        for view in chips.arrangedSubviews() {
            chips.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let mtm = self.mtm();
        for key in attached.iter() {
            let Some(tab) = tabs.iter().find(|t| t.id.raw() == *key) else {
                continue;
            };
            let title = if tab.title.trim().is_empty() {
                &tab.url
            } else {
                &tab.title
            };
            let chip = crate::cocoa::button(
                mtm,
                &truncate(title, CHIP_TITLE_MAX_CHARS),
                self,
                sel!(removeAttachment:),
            );
            chip.setBezelStyle(objc2_app_kit::NSBezelStyle::AccessoryBar);
            chip.setControlSize(objc2_app_kit::NSControlSize::Small);
            chip.setImage(ui::symbol_image("xmark", &tr!("agent-chat-detach")).as_deref());
            chip.setImagePosition(objc2_app_kit::NSCellImagePosition::ImageTrailing);
            chip.setTag(isize::try_from(*key).unwrap_or(-1));
            chip.setToolTip(Some(&NSString::from_str(&tr!(
                "agent-chat-detach-tooltip",
                title = title.as_str()
            ))));
            chips.addArrangedSubview(&chip);
        }
    }

    /// Summarize-page and ask-about-page actions. Sends `prompt` immediately if given; otherwise attaches
    /// the tab and focuses the input.
    /// `prompt` is the text shown and the text sent; they differ when page text in it is marked
    /// as untrusted for the agent.
    pub(crate) fn ask_about_tab(&self, key: u64, space: &SpaceId, prompt: Option<(&str, &str)>) {
        let (text, sent) = prompt.unwrap_or_default();
        self.ask_with_tabs(&[key], space, (text, sent), prompt.is_some());
    }

    /// Asks with tabs `keys` in the shown conversation (creating a Claude Code one if none). If `send`, sends
    /// immediately the second text of `prompt`, showing the first (or leaves the first in the input while
    /// replying); otherwise puts the first in the input, attaches the tabs and focuses the input.
    fn ask_with_tabs(&self, keys: &[u64], space: &SpaceId, prompt: (&str, &str), send: bool) {
        let (text, for_agent) = prompt;
        let sessions = agent::sessions();
        let usable = |id: SessionId| {
            sessions
                .iter()
                .any(|s| s.id == id && s.space == *space && s.kind != AgentKind::External)
        };
        let session = self
            .ivars()
            .session
            .get()
            .filter(|id| usable(*id))
            .or_else(|| agent::create_session(space, AgentKind::ClaudeCode));
        let Some(session) = session else {
            return;
        };
        if self.ivars().session.get() != Some(session) {
            self.show_session(Some(session));
        }
        if send && !text.is_empty() && !agent::is_busy(session) {
            agent::send_prompt_as(session, text, for_agent, keys);
            return;
        }
        if !text.is_empty() {
            self.input().setString(&NSString::from_str(text));
        }
        self.ivars().attached.replace(keys.to_vec());
        self.refresh_chips();
        self.refresh_input_state();
        if let Some(window) = self.view().window() {
            window.makeFirstResponder(Some(self.input()));
        }
    }

    /// A quick prompt button (its prompt's ID) or the gear (`settings`) was clicked in the
    /// conversation view.
    fn quick_prompt_link(&self, value: &str) {
        let Some(controller) = controller_for_view(self.view()) else {
            return;
        };
        if value == "settings" {
            controller
                .open_settings_at(crate::window::settings_window::Pane::Agent, Some("prompts"));
            return;
        }
        let Some(id) = NSString::from_str(value)
            .stringByRemovingPercentEncoding()
            .map(|id| id.to_string())
        else {
            return;
        };
        let Some(prompt) = crate::agent_prompts::find(&id) else {
            return;
        };
        if controller.is_private() {
            return;
        }
        let tabs = controller.agent_tabs();
        let active = tabs.iter().find(|t| t.active);
        let keys = match prompt.target {
            PromptTarget::Page => active.map_or_default(|t| vec![t.id.raw()]),
            PromptTarget::PageAndOther => {
                let Some(active) = active else {
                    return;
                };
                // In Split View use the paired tab; otherwise let the user pick one to compare.
                if let Some(partner) = controller.split_partner() {
                    vec![active.id.raw(), partner.raw()]
                } else {
                    self.choose_compare_tab(&prompt.id, active.id.raw());
                    return;
                }
            }
            PromptTarget::SpaceTabs => {
                let space = self.prompt_space();
                all_controllers()
                    .into_iter()
                    .flat_map(|c| c.agent_tabs())
                    .filter(|t| space.is_some() && t.scope.space() == space.as_ref())
                    .map(|t| t.id.raw())
                    .collect()
            }
            PromptTarget::None => Vec::new(),
        };
        self.send_quick_prompt(&prompt.id, &keys);
    }

    fn send_quick_prompt(&self, id: &str, keys: &[u64]) {
        let Some(prompt) = crate::agent_prompts::find(id) else {
            return;
        };
        let Some(space) = self.prompt_space() else {
            return;
        };
        let send = prompt.delivery == PromptDelivery::Send;
        self.ask_with_tabs(keys, &space, (&prompt.text, &prompt.text), send);
    }

    /// Space for quick prompts: the active tab's space, else the window's.
    fn prompt_space(&self) -> Option<SpaceId> {
        controller_for_view(self.view())
            .and_then(|c| c.agent_tabs().into_iter().find(|t| t.active))
            .and_then(|t| t.scope.space().cloned())
            .or_else(|| self.window_space())
    }

    /// Shows a menu of other tabs in the active tab's space at the cursor.
    fn choose_compare_tab(&self, prompt: &str, active: u64) {
        let mtm = self.mtm();
        let space = self.prompt_space();
        let menu = NSMenu::new(mtm);
        let header = menu_item(mtm, &tr!("agent-chat-compare-header"), None, "");
        header.setEnabled(false);
        menu.addItem(&header);
        let tabs: Vec<_> = all_controllers()
            .into_iter()
            .flat_map(|c| c.agent_tabs())
            .filter(|t| {
                space.is_some() && t.scope.space() == space.as_ref() && t.id.raw() != active
            })
            .collect();
        if tabs.is_empty() {
            let item = menu_item(mtm, &tr!("agent-chat-compare-none"), None, "");
            item.setEnabled(false);
            menu.addItem(&item);
        }
        for tab in tabs {
            let title = if tab.title.trim().is_empty() {
                tab.url.clone()
            } else {
                tab.title.clone()
            };
            let item = menu_item(
                mtm,
                &truncate(&title, TITLE_MAX_CHARS),
                Some(sel!(compareWithTab:)),
                "",
            );
            item.set_target_action(self, sel!(compareWithTab:));
            item.setTag(isize::try_from(tab.id.raw()).unwrap_or(-1));
            menu.addItem(&item);
        }
        self.ivars()
            .pending_compare
            .replace(Some((prompt.to_owned(), active)));
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    }

    pub(crate) fn session(&self) -> Option<SessionId> {
        self.ivars().session.get()
    }

    /// Redraws the quick prompt buttons if the conversation is empty.
    pub(crate) fn refresh_prompts(&self) {
        self.render();
    }

    fn start_new_chat(&self, space: &SpaceId, kind: AgentKind) {
        if let Some(session) = agent::create_session(space, kind) {
            self.show_session(Some(session));
            if let Some(window) = self.view().window() {
                window.makeFirstResponder(Some(self.input()));
            }
        }
    }

    /// Switches sessions (clearing attachments) and records it as the active tab's conversation.
    fn show_session(&self, session: Option<SessionId>) {
        self.display_session(session);
        self.notify_tab_session();
    }

    /// Shows the conversation of the newly selected tab; no-op if unchanged.
    pub(crate) fn show_tab_session(&self, session: Option<SessionId>) {
        if self.ivars().session.get() != session {
            self.display_session(session);
        }
    }

    fn notify_tab_session(&self) {
        if let Some(controller) = controller_for_view(self.view()) {
            controller.set_tab_chat_session(self.ivars().session.get());
        }
    }

    /// Switches sessions and clears attachments.
    fn display_session(&self, session: Option<SessionId>) {
        self.ivars().session.set(session);
        self.ivars().attached.borrow_mut().clear();
        self.refresh_chips();
        self.refresh_sessions();
        self.render();
        self.refresh_input_state();
    }

    /// `None` in private windows.
    fn window_space(&self) -> Option<SpaceId> {
        controller_for_view(self.view())?.current_space()
    }

    pub(crate) fn handle(&self, update: Update) {
        let current = self.ivars().session.get();
        match update {
            Update::Changed(session, change) if Some(session) == current => {
                let index = match change {
                    Change::Appended(index) | Change::Updated(index) => index,
                };
                let mut item = agent::item_json(session, index);
                add_display_text(&mut item, &agent::display_name(session));
                add_show_tab(&mut item, session);
                self.run_script(&format!("noctis.apply({index}, {item})"));
            }
            Update::Reset(session) if Some(session) == current => self.render(),
            Update::State(session) if Some(session) == current => self.refresh_input_state(),
            Update::List => {
                // Clear the selection if the shown session was deleted.
                if let Some(session) = current
                    && !agent::sessions().iter().any(|s| s.id == session)
                {
                    self.show_session(None);
                }
                self.refresh_sessions();
            }
            _ => {}
        }
    }

    fn refresh_sessions(&self) {
        let Some(popup) = self.ivars().popup.get() else {
            self.update_swift_header();
            return;
        };
        popup.setMenu(Some(&self.session_menu()));
        let tag = self.ivars().session.get().map_or(0, SessionId::tag);
        popup.selectItemWithTag(tag);
    }

    /// The conversations of all spaces, grouped by space.
    fn session_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let sessions = agent::sessions();
        let current = self.ivars().session.get();
        if sessions.is_empty() || current.is_none() {
            let item = menu_item(mtm, &tr!("agent-chat-new"), None, "");
            item.setTag(0);
            item.setEnabled(false);
            menu.addItem(&item);
        }
        for space in crate::space::all() {
            let in_space: Vec<_> = sessions.iter().filter(|s| s.space == space.id).collect();
            if in_space.is_empty() {
                continue;
            }
            menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
                &NSString::from_str(&crate::space::space_label(&space)),
                mtm,
            ));
            for session in in_space.into_iter().rev() {
                let title = menu_title(session.kind, &session.title);
                let item = menu_item(mtm, &title, Some(sel!(selectSession:)), "");
                item.set_target_action(self, sel!(selectSession:));
                item.setTag(session.id.tag());
                item.setSubtitle(Some(&NSString::from_str(&agent_subtitle(
                    session.id,
                    session.kind,
                ))));
                menu.addItem(&item);
            }
        }
        menu
    }

    /// Per space, choose an agent.
    fn new_chat_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let current = self.window_space();
        let mut spaces = crate::space::all();
        // The window's current space first.
        spaces.sort_by_key(|w| Some(&w.id) != current.as_ref());
        for space in spaces {
            menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
                &NSString::from_str(&crate::space::space_label(&space)),
                mtm,
            ));
            for kind in AgentKind::ALL.into_iter().chain([AgentKind::External]) {
                let title = if kind == AgentKind::External {
                    tr!("agent-chat-connect-external")
                } else {
                    kind.title().to_owned()
                };
                let item = menu_item(mtm, &title, Some(sel!(newChat:)), "");
                item.set_target_action(self, sel!(newChat:));
                let spec = format!("{}{NEW_CHAT_SEPARATOR}{}", kind.key(), space.id);
                set_represented_object(&item, &NSString::from_str(&spec));
                menu.addItem(&item);
            }
        }
        menu
    }

    fn more_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        if let Some(session) = self.ivars().session.get()
            && let Some(kind) = agent::sessions()
                .into_iter()
                .find(|s| s.id == session)
                .map(|s| s.kind)
        {
            if kind == AgentKind::External {
                for (title, action) in [
                    (tr!("agent-chat-copy-command"), sel!(copyExternalCommand:)),
                    (tr!("agent-chat-copy-config"), sel!(copyExternalConfig:)),
                ] {
                    let item = menu_item(mtm, &title, Some(action), "");
                    item.set_target_action(self, action);
                    menu.addItem(&item);
                }
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
            let settings = agent::model_settings(session);
            let models: Vec<(&str, String)> = kind
                .models()
                .iter()
                .map(|c| (c.id, c.title.to_owned()))
                .collect();
            let efforts: Vec<(&str, String)> = kind
                .efforts()
                .iter()
                .map(|id| (*id, effort_title(id)))
                .collect();
            for (title, choices, current, action) in [
                (
                    tr!("agent-chat-model"),
                    models,
                    settings.model.as_deref(),
                    sel!(selectModel:),
                ),
                (
                    tr!("agent-chat-effort"),
                    efforts,
                    settings.effort.as_deref(),
                    sel!(selectEffort:),
                ),
            ] {
                if choices.is_empty() {
                    continue;
                }
                let item = menu_item(mtm, &title, None, "");
                item.setSubmenu(Some(&self.choice_menu(&choices, current, action)));
                menu.addItem(&item);
            }
            if kind.can_delegate() {
                let action = sel!(toggleDelegate:);
                let item = menu_item(mtm, &tr!("agent-chat-delegate"), Some(action), "");
                item.set_target_action(self, action);
                item.setToolTip(Some(&NSString::from_str(&tr!(
                    "agent-chat-delegate-tooltip"
                ))));
                menu.addItem(&item);
            }
            if kind != AgentKind::External {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
            }
        }
        if let Some(session) = self.ivars().session.get()
            && agent::sessions()
                .iter()
                .any(|s| s.id == session && s.kind != AgentKind::External && !s.title.is_empty())
        {
            let action = sel!(saveAsRecipe:);
            let item = menu_item(mtm, &tr!("agent-chat-save-recipe"), Some(action), "");
            item.set_target_action(self, action);
            menu.addItem(&item);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        for (title, action) in [
            (tr!("agent-chat-auto-approve"), sel!(toggleAutoApprove:)),
            (tr!("agent-chat-clear"), sel!(clearChat:)),
            (tr!("agent-chat-delete"), sel!(deleteChat:)),
        ] {
            let item = menu_item(mtm, &title, Some(action), "");
            item.set_target_action(self, action);
            menu.addItem(&item);
        }
        menu
    }

    /// Model or effort choices (id, title) after a default entry; the current one is checked.
    fn choice_menu(
        &self,
        choices: &[(&str, String)],
        current: Option<&str>,
        action: Sel,
    ) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let default = ("", tr!("agent-chat-default-choice"));
        for (id, title) in std::iter::once(&default).chain(choices) {
            let item = menu_item(mtm, title, Some(action), "");
            item.set_target_action(self, action);
            crate::cocoa::set_represented_object(&item, &NSString::from_str(id));
            let selected = current.unwrap_or_default() == *id;
            item.setState(if selected {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
        }
        menu
    }

    /// `answer` is "<approval id>:allow" or "<approval id>:deny".
    fn answer_approval(&self, answer: &str) {
        if let Some(session) = self.ivars().session.get()
            && let Some((approval, choice)) = answer.rsplit_once(':')
        {
            agent::resolve_approval(session, approval, choice == "allow");
        }
    }

    fn render(&self) {
        let session = self.ivars().session.get();
        let mut items = session.map_or(Value::Array(Vec::new()), agent::transcript_json);
        if let Value::Array(list) = &mut items {
            let name = session.map_or_default(agent::display_name);
            for item in list.iter_mut() {
                add_display_text(item, &name);
                if let Some(session) = session {
                    add_show_tab(item, session);
                }
            }
        }
        let placeholder = Self::placeholder_text(session);
        // Quick prompt buttons are hidden for external agents and private windows.
        let external = session.and_then(Self::session_kind) == Some(AgentKind::External);
        let private = controller_for_view(self.view()).is_none_or(|c| c.is_private());
        let prompts = if external || private {
            Value::Null
        } else {
            json!(
                crate::agent_prompts::prompts()
                    .into_iter()
                    .map(|p| json!({ "id": p.id, "name": p.name }))
                    .collect::<Vec<_>>()
            )
        };
        self.run_script(&format!(
            "noctis.render({items}, {}, {prompts})",
            json!(placeholder)
        ));
        let busy = session.is_some_and(agent::is_busy);
        self.run_script(&format!("noctis.setBusy({busy})"));
    }

    /// Guidance shown while the conversation is empty.
    fn placeholder_text(session: Option<SessionId>) -> String {
        let summary = session.and_then(|id| agent::sessions().into_iter().find(|s| s.id == id));
        match summary {
            Some(summary) if summary.kind == AgentKind::External => {
                let space = crate::space::all()
                    .into_iter()
                    .find(|w| w.id == summary.space)
                    .map_or_else(|| summary.space.to_string(), |w| w.name);
                tr!("agent-chat-external-intro", space = space)
            }
            Some(summary) => {
                let space = crate::space::all()
                    .into_iter()
                    .find(|w| w.id == summary.space)
                    .map_or_else(|| summary.space.to_string(), |w| w.name);
                tr!(
                    "agent-chat-intro",
                    agent = summary.kind.title(),
                    space = space
                )
            }
            None => tr!("agent-chat-start"),
        }
    }

    /// Syncs the input placeholder and the send/stop button with the current state.
    fn refresh_input_state(&self) {
        let ivars = self.ivars();
        let busy = ivars.session.get().is_some_and(agent::is_busy);
        // External agents' chats are read-only; they are driven from the agent's side.
        let external =
            ivars.session.get().and_then(Self::session_kind) == Some(AgentKind::External);
        self.input().setEditable(!external);
        if let Some(attach) = ivars.attach.get() {
            attach.setHidden(external);
        }
        if let Some(placeholder) = ivars.placeholder.get() {
            placeholder.setStringValue(&NSString::from_str(&if external {
                tr!("agent-chat-external-placeholder")
            } else {
                tr!("agent-chat-message-placeholder")
            }));
            placeholder.setHidden(self.input().string().length() > 0);
        }
        if let Some(send) = ivars.send.get() {
            let (symbol, description, tooltip) = if busy {
                (
                    "stop.circle.fill",
                    tr!("agent-chat-stop"),
                    tr!("agent-chat-stop"),
                )
            } else {
                (
                    "arrow.up.circle.fill",
                    tr!("agent-chat-send"),
                    tr!("agent-chat-send-tooltip"),
                )
            };
            send.setImage(send_symbol(symbol, &description).as_deref());
            send.setToolTip(Some(&NSString::from_str(&tooltip)));
            send.setHidden(external);
            let color = if busy || self.input().string().length() > 0 {
                color::text()
            } else {
                color::tertiary_text()
            };
            send.setContentTintColor(Some(&color));
        }
        self.update_swift_composer();
        if ivars.loaded.get() {
            self.run_script(&format!("noctis.setBusy({busy})"));
        }
    }

    fn run_script(&self, script: &str) {
        let ivars = self.ivars();
        if !ivars.loaded.get() {
            // render draws everything once loading finishes.
            return;
        }
        if let Some(web_view) = ivars.web_view.get() {
            web_view.evaluate_script(script, None);
        }
    }

    fn open_link(&self, url: &str) {
        let Ok(url) = url::Url::parse(url) else {
            return;
        };
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        let space = self
            .ivars()
            .session
            .get()
            .and_then(|id| agent::sessions().into_iter().find(|s| s.id == id))
            .map(|s| s.space);
        if let Some(controller) = controller_for_view(self.view()) {
            let scope = space.map_or_else(|| controller.current_scope(), Scope::Space);
            controller.add_tab(scope, Some(&url));
        }
    }
}

/// A conversation's title in the picker.
fn menu_title(kind: AgentKind, title: &str) -> String {
    if kind == AgentKind::External && title.is_empty() {
        tr!("agent-chat-external-session")
    } else {
        session_title(title)
    }
}

/// Truncates long titles; empty becomes the new-chat placeholder title.
fn session_title(title: &str) -> String {
    let title = title.lines().next().unwrap_or_default().trim();
    if title.is_empty() {
        return tr!("agent-chat-new");
    }
    truncate(title, TITLE_MAX_CHARS)
}

/// Truncates to `max` characters with "…".
fn truncate(text: &str, max: usize) -> String {
    let mut chars = text.trim().chars();
    let short: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

fn copy_to_pasteboard(text: &str) {
    let pasteboard = objc2_app_kit::NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    // SAFETY: Reads an immutable AppKit-defined constant.
    let kind = unsafe { objc2_app_kit::NSPasteboardTypeString };
    pasteboard.setString_forType(&NSString::from_str(text), kind);
}

/// Places the message input and its placeholder in `input_box`, above its bottom row.
fn place_input(input_box: &NSView, scroll: &NSScrollView, placeholder: &NSTextField) {
    let constraints = [
        scroll
            .topAnchor()
            .constraintEqualToAnchor_constant(&input_box.topAnchor(), 2.0),
        // Text left edge = scroll view left edge + lineFragmentPadding (5 pt).
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&input_box.leadingAnchor(), INPUT_TEXT_INSET - 5.0),
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&input_box.trailingAnchor(), -4.0),
        scroll
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&input_box.bottomAnchor(), -INPUT_BOTTOM_ROW_HEIGHT),
        // The label has a 2 pt inset before its text, so shift it left by that.
        placeholder
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&input_box.leadingAnchor(), INPUT_TEXT_INSET - 2.0),
        placeholder
            .topAnchor()
            .constraintEqualToAnchor_constant(&input_box.topAnchor(), INPUT_TEXT_INSET),
    ];
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&constraints));
}

fn separator(mtm: MainThreadMarker) -> Retained<NSBox> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Separator);
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line
}

fn pop_up_below(menu: &NSMenu, button: &NSButton) {
    let bounds = button.bounds();
    menu.popUpMenuPositioningItem_atLocation_inView(
        None,
        NSPoint::new(0.0, bounds.size.height + 4.0),
        Some(button),
    );
}

/// Conversation web view with a non-persistent data store and a transparent background.
fn make_chat_web_view(mtm: MainThreadMarker) -> Retained<WKWebView> {
    // SAFETY: Creates a configuration and sets a non-persistent data store.
    let configuration = unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        configuration
    };
    // SAFETY: Calls WKWebView's designated initializer.
    let web_view = unsafe {
        WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), NSRect::ZERO, &configuration)
    };
    // SAFETY: Sets the drawsBackground key, which WKWebView accepts, to an NSNumber false.
    unsafe {
        let _: () = msg_send![&web_view, setValue: &*NSNumber::new_bool(false), forKey: &*NSString::from_str("drawsBackground")];
    }
    web_view
}

/// Choice id stored in the menu item; empty means the default (`None`).
fn represented_choice(sender: Option<&NSMenuItem>) -> Option<String> {
    sender
        .and_then(NSMenuItem::representedObject)
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|s| s.to_string())
        .filter(|id| !id.is_empty())
}

/// Agent name in the session picker, with the model if chosen (e.g. "Claude Code · Haiku").
fn agent_subtitle(session: SessionId, kind: AgentKind) -> String {
    let model = agent::model_settings(session).model;
    match model.and_then(|id| kind.models().iter().find(|c| c.id == id)) {
        Some(choice) => tr!(
            "agent-chat-subtitle-model",
            agent = agent_name(kind),
            model = choice.title
        ),
        None => agent_name(kind),
    }
}

/// The agent's name: the product name, or a generic one for external agents.
fn agent_name(kind: AgentKind) -> String {
    if kind == AgentKind::External {
        tr!("agent-external")
    } else {
        kind.title().to_owned()
    }
}

fn effort_title(id: &str) -> String {
    match id {
        "low" => tr!("agent-chat-effort-low"),
        "medium" => tr!("agent-chat-effort-medium"),
        "high" => tr!("agent-chat-effort-high"),
        _ => id.to_owned(),
    }
}

/// What a tool does, for the conversation; unknown tools show their name.
pub(crate) fn tool_label(tool: &str) -> String {
    match tool {
        "list_tabs" => tr!("agent-tool-list-tabs"),
        "page_snapshot" => tr!("agent-tool-page-snapshot"),
        "page_text" => tr!("agent-tool-page-text"),
        "page_selection" => tr!("agent-tool-page-selection"),
        "page_screenshot" => tr!("agent-tool-page-screenshot"),
        "search_history" => tr!("agent-tool-search-history"),
        "list_bookmarks" => tr!("agent-tool-list-bookmarks"),
        "click" => tr!("agent-tool-click"),
        "type" => tr!("agent-tool-type"),
        "press_key" => tr!("agent-tool-press-key"),
        "select_option" => tr!("agent-tool-select-option"),
        "scroll" => tr!("agent-tool-scroll"),
        "wait_for" => tr!("agent-tool-wait-for"),
        "navigate" => tr!("agent-tool-navigate"),
        "back" => tr!("agent-tool-back"),
        "forward" => tr!("agent-tool-forward"),
        "reload" => tr!("agent-tool-reload"),
        "open_tab" => tr!("agent-tool-open-tab"),
        "close_tab" => tr!("agent-tool-close-tab"),
        "fetch" => tr!("agent-tool-fetch"),
        "upload_file" => tr!("agent-tool-upload-file"),
        "batch" => tr!("agent-tool-batch"),
        "devtools_command" => tr!("agent-tool-devtools-command"),
        "network_mock" => tr!("agent-tool-network-mock"),
        "har_export" => tr!("agent-tool-har-export"),
        "emulate" => tr!("agent-tool-emulate"),
        "hover" => tr!("agent-tool-hover"),
        "drag" => tr!("agent-tool-drag"),
        "upload_image" => tr!("agent-tool-upload-image"),
        "network_response" => tr!("agent-tool-network-response"),
        "devtools_events" => tr!("agent-tool-devtools-events"),
        "performance" => tr!("agent-tool-performance"),
        "cookies" => tr!("agent-tool-cookies"),
        "run" => tr!("agent-tool-run"),
        "flow_start" => tr!("agent-tool-flow-start"),
        "flow_save" => tr!("agent-tool-flow-save"),
        "flow_list" => tr!("agent-tool-flow-list"),
        "flow_run" => tr!("agent-tool-flow-run"),
        "gif_creator" => tr!("agent-tool-gif-creator"),
        "browser_config" => tr!("agent-tool-browser-config"),
        "Agent" | "Task" => tr!("agent-tool-delegate"),
        _ => tool.to_owned(),
    }
}

/// Adds the localized text chat.html shows for a transcript item: tool labels, the approval
/// prompt, and the wording of notices recorded as events.
/// `agent` is the agent's name for confirmations.
fn add_display_text(item: &mut Value, agent: &str) {
    let agent = agent::shown_name(agent);
    let tool = item["tool"].as_str().map(tool_label);
    match item["kind"].as_str() {
        Some("tool") => item["label"] = json!(tool),
        Some("approval") => {
            // One rule for both sides: chat.html words the buttons from `once`.
            let once = item["reason"].as_str().is_some_and(|r| !r.is_empty());
            item["once"] = json!(once);
            item["prompt"] = json!(if once {
                tr!("agent-approval-once", agent = agent)
            } else {
                tr!(
                    "agent-approval-site",
                    agent = agent,
                    action = tool.clone().unwrap_or_default()
                )
            });
            item["label"] = json!(tool);
        }
        Some("notice") => match item["event"].as_str() {
            Some("denied") => {
                let tool = item["tool"].as_str().unwrap_or_default().to_owned();
                item["text"] = json!(tr!("agent-notice-denied", tool = tool));
            }
            Some("interrupted") => item["text"] = json!(tr!("agent-notice-interrupted")),
            _ => {}
        },
        _ => {}
    }
}

/// Adds `showTab` (the tab key) to a pending confirmation for a hidden tab, so the card can offer
/// to show the page before answering.
fn add_show_tab(item: &mut Value, session: SessionId) {
    if item["kind"] != "approval" || item["state"] != "pending" {
        return;
    }
    let tab = item["id"]
        .as_str()
        .and_then(|approval| crate::window::approval_bar::pending_tab(session, approval))
        .filter(|tab| crate::window::is_hidden_tab(*tab));
    if let Some(tab) = tab {
        item["showTab"] = json!(tab.to_string());
    }
}

/// chat.html with its UI strings filled in.
fn chat_html() -> String {
    let strings = json!({
        "typing": tr!("agent-chat-typing"),
        "promptSettings": tr!("agent-chat-prompt-settings"),
        "reason": tr!("agent-approval-reason-label"),
        "allowOnce": tr!("agent-approval-allow-once"),
        "allowSite": tr!("agent-approval-allow-site"),
        "allowedOnce": tr!("agent-approval-allowed-once"),
        "allowedSite": tr!("agent-approval-allowed-site"),
        "deny": tr!("agent-approval-deny"),
        "denied": tr!("agent-approval-denied"),
        "showTab": tr!("agent-approval-show-tab"),
    });
    // Inside a <script> element, "</" could end it early.
    let strings = strings.to_string().replace("</", "<\\/");
    CHAT_HTML
        .replace(CHAT_STRINGS_MARKER, &strings)
        .replace(CHAT_LANG_MARKER, crate::i18n::language())
}

/// Link prefix for showing a hidden tab from an approval card; followed by the tab key.
const SHOW_TAB_SCHEME: &str = "noctis-show-tab:";

/// Link prefix for approval card answers.
const APPROVAL_SCHEME: &str = "noctis-approval:";

/// URL prefix for quick prompt buttons; followed by the index or `settings`.
const PROMPT_SCHEME: &str = "noctis-prompt:";

/// Brings a session awaiting approval into view. No-op if any window shows it. Otherwise switches to
/// the tab owning the conversation, or opens the chat in a window showing the session's space (else the
/// frontmost normal window), where it becomes the active tab's conversation.
pub(crate) fn reveal(session: SessionId) {
    let controllers = all_controllers();
    let shown = controllers.iter().any(|c| {
        c.chat_visible()
            && c.chat_panel()
                .is_some_and(|p| p.ivars().session.get() == Some(session))
    });
    if shown {
        return;
    }
    if let Some(key) = agent::session_key(session) {
        for controller in &controllers {
            if let Some(tab) = controller.tab_with_chat_session(&key) {
                controller.activate_tab(tab);
                controller.show_chat();
                return;
            }
        }
    }
    let Some(space) = agent::sessions()
        .into_iter()
        .find(|s| s.id == session)
        .map(|s| s.space)
    else {
        return;
    };
    let controller = controllers
        .iter()
        .find(|c| c.current_space().as_ref() == Some(&space))
        .or_else(|| controllers.iter().find(|c| !c.is_private()));
    if let Some(controller) = controller {
        if !controller.chat_visible() {
            controller.show_chat();
        }
        if let Some(panel) = controller.chat_panel() {
            panel.show_session(Some(session));
        }
    }
}

/// Forwards agent updates to every window's chat. Call once at launch.
pub(crate) fn install() {
    agent::set_observer(|update| {
        for controller in all_controllers() {
            if let Some(panel) = controller.chat_panel() {
                panel.handle(update);
            }
            // Toggle the yellow dot on the conversation's tab when its replying state changes.
            if matches!(update, Update::State(_)) {
                controller.refresh_busy_dots();
            } else {
                // Confirmations are asked, answered and dropped with transcript and list changes.
                controller.refresh_space_strip_marks();
            }
        }
    });
}

impl ChatPanel {
    /// Adjusts the backdrop tint to the window's active state; stays translucent while inactive.
    pub(crate) fn set_active(&self, active: bool) {
        ui::set_translucent_backdrop_active(
            self.view(),
            active,
            BACKDROP_ACTIVE_TINT_ALPHA,
            BACKDROP_INACTIVE_TINT_ALPHA,
        );
    }
}

impl ChatPanel {
    fn hidden_tabs_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let tabs = controller_for_view(self.view()).map_or_default(|c| c.hidden_tabs());
        let header = menu_item(
            mtm,
            &tr!("agent-chat-hidden-tabs-header", count = tabs.len()),
            None,
            "",
        );
        header.setEnabled(false);
        menu.addItem(&header);
        for (id, title, url) in tabs {
            let label = if title.is_empty() { url } else { title };
            let item = menu_item(mtm, &label, Some(sel!(showHiddenTab:)), "");
            // SAFETY: The panel outlives the menu, which is only shown while the panel is open.
            unsafe { item.setTarget(Some(self)) };
            item.setTag(id.tag());
            item.setToolTip(Some(&NSString::from_str(&tr!(
                "agent-chat-show-hidden-tab"
            ))));
            menu.addItem(&item);
        }
        menu
    }

    fn refresh_hidden_tabs(&self, count: usize) {
        self.ivars().hidden_tab_count.set(count);
        let Some(button) = self.ivars().hidden_tabs.get() else {
            self.update_swift_header();
            return;
        };
        button.setHidden(count == 0);
        let label = tr!("agent-chat-hidden-tabs-header", count = count);
        button.setToolTip(Some(&NSString::from_str(&label)));
        button.setAccessibilityLabel(Some(&NSString::from_str(&label)));
    }
}

impl WindowController {
    /// Shows or hides the agent panel's hidden tabs button.
    pub(crate) fn refresh_hidden_tabs_button(&self) {
        if let Some(panel) = self.chat_panel() {
            panel.refresh_hidden_tabs(self.hidden_tab_count());
        }
    }

    /// `None` until the chat has been opened in this window.
    pub(crate) fn chat_panel(&self) -> Option<Retained<ChatPanel>> {
        self.chat_panel_cell().get().cloned()
    }
}

/// Slightly enlarged send/stop button image.
fn send_symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        SEND_SYMBOL_POINT_SIZE,
        // SAFETY: Reads an immutable AppKit-defined constant.
        unsafe { objc2_app_kit::NSFontWeightRegular },
    );
    ui::symbol_image(name, description)?.imageWithSymbolConfiguration(&configuration)
}

#[cfg(test)]
mod tests {
    use objc2::runtime::AnyClass;

    use super::*;

    #[test]
    fn chat_html_gets_its_strings() {
        let html = chat_html();
        assert!(!html.contains(CHAT_STRINGS_MARKER), "strings");
        assert!(!html.contains(CHAT_LANG_MARKER), "language");
    }

    /// Runs `markdown()` from chat.html in a bare JavaScript context, which has no DOM or network.
    fn render_markdown(source: &str) -> String {
        let start = CHAT_HTML.find("const escape =").expect("start of markdown");
        let end = CHAT_HTML
            .find("function element(")
            .expect("end of markdown");
        let script = format!("{}\nmarkdown({});", &CHAT_HTML[start..end], json!(source));
        let class = AnyClass::get(c"JSContext").expect("JavaScriptCore is loaded with WebKit");
        // SAFETY: `+[JSContext new]` takes no arguments and returns a new object.
        let context: Retained<AnyObject> = unsafe { msg_send![class, new] };
        // SAFETY: `-evaluateScript:` takes an NSString and returns a nullable JSValue.
        let value: Option<Retained<AnyObject>> =
            unsafe { msg_send![&context, evaluateScript: &*NSString::from_str(&script)] };
        let value = value.expect("script result");
        // SAFETY: `-[JSValue toString]` takes no arguments and returns a nullable NSString.
        let html: Option<Retained<NSString>> = unsafe { msg_send![&value, toString] };
        html.expect("string result").to_string()
    }

    #[test]
    fn link_url_containing_a_url_stays_in_its_attribute() {
        assert_eq!(
            render_markdown("[x](https://192.0.2.1/(https://192.0.2.1/onclick='1'/z)"),
            r#"<p><a href="https://192.0.2.1/(https://192.0.2.1/onclick='1'/z">x</a></p>"#
        );
    }

    #[test]
    fn inline_markdown_renders() {
        let cases = [
            (
                "**[x](https://192.0.2.1/a)** (https://192.0.2.1/b) *i* `c`",
                r#"<p><strong><a href="https://192.0.2.1/a">x</a></strong> (<a href="https://192.0.2.1/b">https://192.0.2.1/b</a>) <em>i</em> <code>c</code></p>"#,
            ),
            (
                "<0> [x](https://192.0.2.1/)\n<1>",
                r#"<p>&lt;0&gt; <a href="https://192.0.2.1/">x</a><br>&lt;1&gt;</p>"#,
            ),
            (
                "[x](https://192.0.2.1/?q=`b`)",
                r#"<p><a href="https://192.0.2.1/?q=<code>b</code>">x</a></p>"#,
            ),
            (
                "https://192.0.2.1/で`npm start`を実行 する",
                r#"<p><a href="https://192.0.2.1/で<code>npm start</code>を実行">https://192.0.2.1/で<code>npm start</code>を実行</a> する</p>"#,
            ),
            (
                "[x](https://192.0.2.1/web/*/a/*)",
                r#"<p><a href="https://192.0.2.1/web/<em>/a/</em>">x</a></p>"#,
            ),
        ];
        for (source, html) in cases {
            assert_eq!(render_markdown(source), html, "{source}");
        }
    }

    #[test]
    fn notices_and_tools_get_display_text() {
        let mut notice = json!({ "kind": "notice", "event": "denied", "tool": "Bash" });
        add_display_text(&mut notice, "Claude");
        assert!(
            notice["text"].as_str().is_some_and(|t| t.contains("Bash")),
            "{notice}"
        );
        let mut approval = json!({ "kind": "approval", "tool": "click", "reason": null });
        add_display_text(&mut approval, "Claude");
        assert_eq!(approval["label"], "Click", "label");
        assert!(
            approval["prompt"]
                .as_str()
                .is_some_and(|t| t.contains("Click")),
            "{approval}"
        );
    }

    #[test]
    fn titles_are_shortened() {
        assert_eq!(session_title(""), "New Agent", "empty");
        assert_eq!(session_title("hello\nworld"), "hello", "first line");
        let long = "あ".repeat(TITLE_MAX_CHARS + 5);
        assert_eq!(
            session_title(&long).chars().count(),
            TITLE_MAX_CHARS + 1,
            "shortened with ellipsis"
        );
    }
}
