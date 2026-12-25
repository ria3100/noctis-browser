// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The agent column's header and input box drawn in Swift (`NOCTIS_SWIFT_UI=1`). The conversation
//! view, the message input, the menus and what each action does stay in Rust.

use objc2::rc::Weak;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSLayoutConstraint, NSVisualEffectView};
use objc2_foundation::{NSArray, NSPoint};

use super::{
    AgentKind, CHIP_TITLE_MAX_CHARS, ChatPanel, INPUT_MARGIN, PADDING, SessionId, chat_html,
    make_chat_web_view, menu_title, place_input, truncate,
};
use crate::agent;
use crate::cocoa::WebViewExt;
use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{
    Action, ChatAction, ChatChip, ChatComposerSnapshot, ChatHeaderSnapshot, ChatMenu,
};
use crate::window::all_controllers;

pub(super) struct Parts {
    header: SwiftView,
    composer: SwiftView,
}

impl ChatPanel {
    /// Fills `root` with the Swift header and input box; `false` to build the AppKit ones.
    pub(super) fn build_swift(&self, root: &NSVisualEffectView) -> bool {
        if !crate::swift_ui::enabled() {
            return false;
        }
        let panel = Weak::from_retained(&self.retain());
        let header =
            crate::swift_ui::make_chat_header_view(&self.header_snapshot(), move |action| {
                if let (Some(panel), Action::Chat { action }) = (panel.load(), action) {
                    panel.perform_chat(action, Part::Header);
                }
            });
        let panel = Weak::from_retained(&self.retain());
        let composer = crate::swift_ui::make_chat_composer_view(
            &ChatComposerSnapshot {
                session: None,
                read_only: false,
                busy: false,
                has_text: false,
                chips: Vec::new(),
            },
            move |action| {
                if let (Some(panel), Action::Chat { action }) = (panel.load(), action) {
                    panel.perform_chat(action, Part::Composer);
                }
            },
        );
        let (Some(header), Some(composer)) = (header, composer) else {
            return false;
        };

        let web_view = make_chat_web_view(self.mtm());
        // SAFETY: The delegate is weak; WindowController keeps the ChatPanel alive until the window closes.
        unsafe {
            web_view.setNavigationDelegate(Some(objc2::runtime::ProtocolObject::from_ref(self)));
        }
        web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let (scroll, input, placeholder) = self.make_input();
        root.addSubview(&header.view);
        root.addSubview(&web_view);
        root.addSubview(&composer.view);
        composer.view.addSubview(&scroll);
        composer.view.addSubview(&placeholder);
        let constraints = [
            header
                .view
                .topAnchor()
                .constraintEqualToAnchor(&root.topAnchor()),
            header
                .view
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            header
                .view
                .trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            web_view
                .topAnchor()
                .constraintEqualToAnchor(&header.view.bottomAnchor()),
            web_view
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            web_view
                .trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            web_view
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&composer.view.topAnchor(), -PADDING),
            composer
                .view
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), INPUT_MARGIN),
            composer
                .view
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&root.trailingAnchor(), -INPUT_MARGIN),
            composer
                .view
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&root.bottomAnchor(), -INPUT_MARGIN),
        ];
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&constraints));
        place_input(&composer.view, &scroll, &placeholder);

        let ivars = self.ivars();
        let _ = ivars.root.set(root.retain());
        let _ = ivars.web_view.set(web_view.clone());
        let _ = ivars.input.set(input);
        let _ = ivars.placeholder.set(placeholder);
        let _ = ivars.swift.set(Parts { header, composer });
        web_view.load_html(&chat_html(), None);
        true
    }

    pub(super) fn update_swift_header(&self) {
        if let Some(parts) = self.ivars().swift.get() {
            parts.header.update(&self.header_snapshot());
        }
    }

    pub(super) fn update_swift_composer(&self) {
        let Some(parts) = self.ivars().swift.get() else {
            return;
        };
        let session = self.ivars().session.get();
        let tabs: Vec<_> = all_controllers()
            .into_iter()
            .flat_map(|c| c.agent_tabs())
            .collect();
        let chips = self
            .ivars()
            .attached
            .borrow()
            .iter()
            .filter_map(|key| tabs.iter().find(|t| t.id.raw() == *key))
            .map(|tab| {
                let title = if tab.title.trim().is_empty() {
                    &tab.url
                } else {
                    &tab.title
                };
                ChatChip {
                    key: tab.id.raw(),
                    title: truncate(title, CHIP_TITLE_MAX_CHARS),
                    tooltip: tr!("agent-chat-detach-tooltip", title = title.as_str()),
                }
            })
            .collect();
        parts.composer.update(&ChatComposerSnapshot {
            session: session.map(SessionId::raw),
            read_only: session.and_then(Self::session_kind) == Some(AgentKind::External),
            busy: session.is_some_and(agent::is_busy),
            has_text: self.input().string().length() > 0,
            chips,
        });
    }

    fn header_snapshot(&self) -> ChatHeaderSnapshot {
        let current = self.ivars().session.get();
        let shown = agent::sessions()
            .into_iter()
            .find(|s| Some(s.id) == current)
            .map(|s| menu_title(s.kind, &s.title));
        let empty = shown.is_none();
        let title = shown.unwrap_or_else(|| tr!("agent-chat-new"));
        let count = self.ivars().hidden_tab_count.get();
        ChatHeaderSnapshot {
            title,
            empty,
            hidden_tabs: (count > 0).then(|| tr!("agent-chat-hidden-tabs-header", count = count)),
        }
    }

    fn perform_chat(&self, action: ChatAction, part: Part) {
        let current = self.ivars().session.get().map(SessionId::raw);
        let busy = self.ivars().session.get().is_some_and(agent::is_busy);
        if !applies(&action, current, busy) {
            return;
        }
        match action {
            ChatAction::Menu { menu, x, y } => self.open_chat_menu(&menu, x, y, part),
            ChatAction::Send { .. } | ChatAction::Stop { .. } => self.send_or_stop(),
            ChatAction::Detach { key } => {
                self.ivars().attached.borrow_mut().retain(|k| *k != key);
                self.refresh_chips();
            }
        }
    }

    /// Opens `menu` at `x`, `y` from the top left of `part`.
    fn open_chat_menu(&self, menu: &ChatMenu, x: f64, y: f64, part: Part) {
        let Some(parts) = self.ivars().swift.get() else {
            return;
        };
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        let view = match part {
            Part::Header => parts.header.view.clone(),
            Part::Composer => parts.composer.view.clone(),
        };
        let menu = match menu {
            ChatMenu::Sessions => {
                let menu = self.session_menu();
                let current = self.ivars().session.get().map_or(0, SessionId::tag);
                if let Some(item) = menu.itemWithTag(current) {
                    item.setState(objc2_app_kit::NSControlStateValueOn);
                }
                menu
            }
            ChatMenu::NewChat => self.new_chat_menu(),
            ChatMenu::HiddenTabs => self.hidden_tabs_menu(),
            ChatMenu::More => self.more_menu(),
            ChatMenu::Attach => self.attach_menu(),
        };
        let y = if view.isFlipped() {
            y
        } else {
            view.bounds().size.height - y
        };
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(x, y), Some(&view));
    }
}

#[derive(Clone, Copy)]
enum Part {
    Header,
    Composer,
}

/// Whether a press still means what it did when its button was drawn: the button sends or stops
/// depending on the conversation and on whether it is replying.
fn applies(action: &ChatAction, current: Option<u64>, busy: bool) -> bool {
    match action {
        ChatAction::Send { session } => *session == current && !busy,
        ChatAction::Stop { session } => Some(*session) == current && busy,
        ChatAction::Menu { .. } | ChatAction::Detach { .. } => true,
    }
}

#[cfg(test)]
mod tests {
    use super::applies;
    use crate::swift_ui::contract::ChatAction;

    #[test]
    fn a_press_drawn_as_send_never_stops_and_the_reverse() {
        let send = ChatAction::Send { session: Some(1) };
        assert!(applies(&send, Some(1), false));
        assert!(!applies(&send, Some(1), true));
        assert!(!applies(&send, Some(2), false));
        let stop = ChatAction::Stop { session: 1 };
        assert!(applies(&stop, Some(1), true));
        assert!(!applies(&stop, Some(1), false));
        assert!(!applies(&stop, Some(2), true));
        assert!(!applies(&stop, None, true));
    }

    #[test]
    fn the_first_message_is_sent_without_a_conversation() {
        let send = ChatAction::Send { session: None };
        assert!(applies(&send, None, false));
        assert!(!applies(&send, Some(1), false));
    }
}
