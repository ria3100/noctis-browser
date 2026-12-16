// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ウィンドウの右側のカラムに出す、AI エージェントとのチャット。
//!
//! - 上: セッションの選択（全ワークスペースのセッションを、ワークスペースごとに並べる）、新しいチャット、その他の操作
//! - 中: 会話（ネットワークにつながない WKWebView。`chat.html`）
//! - 下: 入力欄（Enter で送信、Shift+Enter で改行）と送信・停止のボタン
//!
//! セッションと履歴は `crate::agent` が持つ。ここはその変化（`agent::Update`）を受けて描くだけ。

use std::cell::{Cell, OnceCell};

use noctis_agent::adapter::{AgentKind, Choice};
use noctis_agent::transcript::Change;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor,
    NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSFont, NSImage,
    NSImageSymbolConfiguration, NSLayoutConstraint, NSMenu, NSMenuItem, NSPopUpButton,
    NSTextDelegate, NSTextField, NSTextView, NSTextViewDelegate, NSView, NSVisualEffectView,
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
use crate::cocoa::{
    NavigationActionExt, TargetAction, WebViewExt, menu_item, set_represented_object,
};
use crate::ui::{self, secondary_symbol_button};
use crate::window::{
    ToolbarButton, WindowController, all_controllers, controller_for_view, toolbar_symbol,
};

/// カラムの幅（既定・最小・最大）
pub(crate) const CHAT_DEFAULT_WIDTH: f64 = 360.0;
pub(crate) const CHAT_MIN_WIDTH: f64 = 280.0;
pub(crate) const CHAT_MAX_WIDTH: f64 = 640.0;

/// カラムの幅（NSUserDefaults のキー）
pub(crate) const DEFAULTS_CHAT_WIDTH: &str = "ChatWidth";

/// 上のセッションの選択の行の高さ
const HEADER_HEIGHT: f64 = 36.0;

/// 入力欄の高さ
const INPUT_HEIGHT: f64 = 72.0;

/// 端の余白
const PADDING: f64 = 8.0;

/// 入力欄の外側の余白（左右と下。会話の左右の余白とそろえる）
const INPUT_MARGIN: f64 = 12.0;

/// 入力欄の中の、文字の左右と上の余白
const INPUT_TEXT_INSET: f64 = 10.0;

/// 入力欄の角の丸み
const INPUT_CORNER_RADIUS: f64 = 12.0;

/// 入力欄の背景と枠線の濃さ（文字色に対して）
const INPUT_FILL_ALPHA: f64 = 0.06;
const INPUT_BORDER_ALPHA: f64 = 0.14;

/// 送信ボタンのアイコンの大きさ（pt）
const SEND_SYMBOL_POINT_SIZE: f64 = 22.0;

/// メニューに出す題名の長さの上限（文字数）
const TITLE_MAX_CHARS: usize = 40;

/// 会話の表示
const CHAT_HTML: &str = include_str!("chat.html");

/// 新しいチャットのメニュー項目に持たせる値の区切り（エージェントとワークスペースの ID の間）
const NEW_CHAT_SEPARATOR: char = '\u{1f}';

#[derive(Default)]
pub(crate) struct ChatPanelIvars {
    root: OnceCell<Retained<NSVisualEffectView>>,
    popup: OnceCell<Retained<NSPopUpButton>>,
    web_view: OnceCell<Retained<WKWebView>>,
    input: OnceCell<Retained<NSTextView>>,
    placeholder: OnceCell<Retained<NSTextField>>,
    send: OnceCell<Retained<NSButton>>,
    /// 表示中のセッション
    session: Cell<Option<SessionId>>,
    /// chat.html を読み込み終えたか（終わるまではスクリプトを呼べない）
    loaded: Cell<bool>,
}

define_class!(
    /// 1 つのウィンドウのチャットのカラム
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
            if let Some((kind, workspace)) = spec.split_once(NEW_CHAT_SEPARATOR)
                && let Some(kind) = AgentKind::from_key(kind)
            {
                self.start_new_chat(workspace, kind);
            }
        }

        #[unsafe(method(showMoreMenu:))]
        fn show_more_menu(&self, sender: Option<&NSButton>) {
            if let Some(button) = sender {
                let menu = self.more_menu();
                pop_up_below(&menu, button);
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
        /// Enter で送信、Shift+Enter（または Option+Enter）で改行
        #[unsafe(method(textView:doCommandBySelector:))]
        fn text_view_do_command(&self, _text_view: &NSTextView, selector: Sel) -> bool {
            let newline = selector == sel!(insertNewline:);
            let modifiers = NSApplication::sharedApplication(self.mtm())
                .currentEvent()
                .map_or(NSEventModifierFlags::empty(), |event| event.modifierFlags());
            let send = newline && !modifiers.contains(NSEventModifierFlags::Shift);
            if send {
                self.send_or_stop();
            }
            send
        }
    }

    unsafe impl WKNavigationDelegate for ChatPanel {
        /// 会話の表示の中では移動させない。リンクはセッションのワークスペースの新しいタブで開く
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
    }
);

impl SessionId {
    /// メニュー項目の tag に入れる値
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
    /// カラムを作る（ビューは `view()`）。`workspace` は最初に選ぶセッションのワークスペース
    pub(crate) fn new(mtm: MainThreadMarker, workspace: Option<&str>) -> Retained<Self> {
        let this: Retained<Self> = {
            let this = Self::alloc(mtm).set_ivars(ChatPanelIvars::default());
            // SAFETY: NSObject の init を呼ぶだけ
            unsafe { msg_send![super(this), init] }
        };
        this.build();
        let initial = workspace.and_then(|workspace| {
            agent::sessions()
                .into_iter()
                .rev()
                .find(|s| s.workspace == workspace)
                .map(|s| s.id)
        });
        this.ivars().session.set(initial);
        this.refresh_sessions();
        this.refresh_input_state();
        this
    }

    /// カラムのビュー
    pub(crate) fn view(&self) -> &NSVisualEffectView {
        self.ivars().root.get().expect("built in new")
    }

    /// 入力欄（カラムを開いたときに入力の対象にする）
    pub(crate) fn input(&self) -> &NSTextView {
        self.ivars().input.get().expect("built in new")
    }

    #[expect(
        clippy::too_many_lines,
        reason = "カラムの部品と制約を 1 か所で組み立てる"
    )]
    fn build(&self) {
        let mtm = self.mtm();
        let root = ui::chrome_backdrop(mtm);
        root.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        root.setClipsToBounds(true);

        // 上: セッションの選択と、新しいチャット・その他の操作
        let popup =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
        popup.setBordered(false);
        popup.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        popup.setTranslatesAutoresizingMaskIntoConstraints(false);
        // 題名が長いときは縮めて省略し、右のボタンに重ならないようにする
        popup.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        popup.setContentHuggingPriority_forOrientation(
            750.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        popup.setAccessibilityLabel(Some(&NSString::from_str("チャット")));
        root.addSubview(&popup);
        // 右端のボタンは、ツールバーのボタンと同じ見た目（カーソルを乗せると背景が出る）
        let new_chat = ToolbarButton::new(
            mtm,
            "noctis.chat.new",
            toolbar_symbol("square.and.pencil", "新しいチャット").as_deref(),
            "新しいチャット",
            self,
            sel!(showNewChatMenu:),
        );
        root.addSubview(&new_chat);
        let more = ToolbarButton::new(
            mtm,
            "noctis.chat.more",
            toolbar_symbol("ellipsis", "その他").as_deref(),
            "その他",
            self,
            sel!(showMoreMenu:),
        );
        root.addSubview(&more);
        let top_line = separator(mtm);
        root.addSubview(&top_line);

        // 中: 会話
        let web_view = make_chat_web_view(mtm);
        // SAFETY: デリゲートは弱参照。ChatPanel はウィンドウが閉じるまで WindowController が持つ
        unsafe { web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self))) };
        web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&web_view);

        // 下: 入力欄
        let input_box = NSView::new(mtm);
        let input_fill = NSBox::new(mtm);
        input_fill.setBoxType(NSBoxType::Custom);
        input_fill.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
        input_fill.setBorderWidth(1.0);
        input_fill.setCornerRadius(INPUT_CORNER_RADIUS);
        // 文字色を薄くした色（外観の切り替えに AppKit が追従する）
        input_fill.setFillColor(&NSColor::labelColor().colorWithAlphaComponent(INPUT_FILL_ALPHA));
        input_fill
            .setBorderColor(&NSColor::labelColor().colorWithAlphaComponent(INPUT_BORDER_ALPHA));
        input_fill.setTranslatesAutoresizingMaskIntoConstraints(false);
        input_box.addSubview(&input_fill);
        input_box.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&input_box);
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
        // Writing Tools は右クリックのメニューから使う（入力欄の外に浮かぶボタンは出さない）
        input.setWritingToolsBehavior(objc2_app_kit::NSWritingToolsBehavior::Limited);
        input.setAccessibilityLabel(Some(&NSString::from_str("メッセージ")));
        // デリゲートは弱参照。ChatPanel はウィンドウが閉じるまで WindowController が持つ
        input.setDelegate(Some(ProtocolObject::from_ref(self)));
        input_box.addSubview(&scroll);
        let placeholder =
            NSTextField::labelWithString(&NSString::from_str("メッセージを入力"), mtm);
        placeholder.setTextColor(Some(&NSColor::placeholderTextColor()));
        placeholder.setTranslatesAutoresizingMaskIntoConstraints(false);
        input_box.addSubview(&placeholder);
        let send = secondary_symbol_button(
            mtm,
            "arrow.up.circle.fill",
            "送信",
            self,
            sel!(sendMessage:),
        );
        send.setImage(send_symbol("arrow.up.circle.fill", "送信").as_deref());
        send.setToolTip(Some(&NSString::from_str("送信（Enter）")));
        input_box.addSubview(&send);

        let constraints = [
            popup
                .centerYAnchor()
                .constraintEqualToAnchor_constant(&root.topAnchor(), HEADER_HEIGHT / 2.0),
            popup
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), PADDING),
            popup
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&new_chat.leadingAnchor(), -PADDING),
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
            scroll
                .topAnchor()
                .constraintEqualToAnchor_constant(&input_box.topAnchor(), 2.0),
            // 文字の左端 = スクロールの左端 + 行の余白（lineFragmentPadding の 5pt）
            scroll.leadingAnchor().constraintEqualToAnchor_constant(
                &input_box.leadingAnchor(),
                INPUT_TEXT_INSET - 5.0,
            ),
            scroll
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&send.leadingAnchor(), -4.0),
            scroll
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&input_box.bottomAnchor(), -2.0),
            // ラベルは文字の左に 2pt の余白を持つので、その分だけ左に置く
            placeholder
                .leadingAnchor()
                .constraintEqualToAnchor_constant(
                    &input_box.leadingAnchor(),
                    INPUT_TEXT_INSET - 2.0,
                ),
            placeholder
                .topAnchor()
                .constraintEqualToAnchor_constant(&input_box.topAnchor(), INPUT_TEXT_INSET),
            send.trailingAnchor()
                .constraintEqualToAnchor_constant(&input_box.trailingAnchor(), -7.0),
            send.bottomAnchor()
                .constraintEqualToAnchor_constant(&input_box.bottomAnchor(), -7.0),
        ];
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&constraints));

        let ivars = self.ivars();
        let _ = ivars.root.set(root);
        let _ = ivars.popup.set(popup);
        let _ = ivars.web_view.set(web_view.clone());
        let _ = ivars.input.set(input);
        let _ = ivars.placeholder.set(placeholder);
        let _ = ivars.send.set(send);
        web_view.load_html(CHAT_HTML, None);
    }

    /// 送信（返答中なら停止）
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
        // セッションがなければ、ウィンドウのワークスペースに Claude Code で作る
        let session = if let Some(session) = ivars.session.get() {
            session
        } else {
            let Some(workspace) = self.window_workspace() else {
                return;
            };
            let Some(session) = agent::create_session(&workspace, AgentKind::ClaudeCode) else {
                return;
            };
            ivars.session.set(Some(session));
            self.refresh_sessions();
            self.render();
            session
        };
        let text = text.to_owned();
        input.setString(&NSString::from_str(""));
        self.refresh_input_state();
        agent::send_prompt(session, &text);
    }

    fn start_new_chat(&self, workspace: &str, kind: AgentKind) {
        if let Some(session) = agent::create_session(workspace, kind) {
            self.show_session(Some(session));
            if let Some(window) = self.view().window() {
                window.makeFirstResponder(Some(self.input()));
            }
        }
    }

    /// セッションを切り替える
    fn show_session(&self, session: Option<SessionId>) {
        self.ivars().session.set(session);
        self.refresh_sessions();
        self.render();
        self.refresh_input_state();
    }

    /// ウィンドウで表示中のワークスペース（プライベートウィンドウでは None）
    fn window_workspace(&self) -> Option<String> {
        controller_for_view(self.view())?.current_workspace()
    }

    /// agent の変化を反映する
    pub(crate) fn handle(&self, update: Update) {
        let current = self.ivars().session.get();
        match update {
            Update::Changed(session, change) if Some(session) == current => {
                let index = match change {
                    Change::Appended(index) | Change::Updated(index) => index,
                };
                let item = agent::item_json(session, index);
                self.run_script(&format!("noctis.apply({index}, {item})"));
            }
            Update::Reset(session) if Some(session) == current => self.render(),
            Update::State(session) if Some(session) == current => self.refresh_input_state(),
            Update::List => {
                // 表示中のセッションが消えていたら、何も選んでいない状態にする
                if let Some(session) = current
                    && !agent::sessions().iter().any(|s| s.id == session)
                {
                    self.ivars().session.set(None);
                    self.render();
                    self.refresh_input_state();
                }
                self.refresh_sessions();
            }
            _ => {}
        }
    }

    /// セッションの選択を作り直す
    fn refresh_sessions(&self) {
        let Some(popup) = self.ivars().popup.get() else {
            return;
        };
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let sessions = agent::sessions();
        let current = self.ivars().session.get();
        if sessions.is_empty() || current.is_none() {
            let item = menu_item(mtm, "新しいチャット", None, "");
            item.setTag(0);
            item.setEnabled(false);
            menu.addItem(&item);
        }
        for workspace in crate::workspace::all() {
            let in_workspace: Vec<_> = sessions
                .iter()
                .filter(|s| s.workspace == workspace.id)
                .collect();
            if in_workspace.is_empty() {
                continue;
            }
            menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
                &NSString::from_str(&workspace.name),
                mtm,
            ));
            for session in in_workspace.into_iter().rev() {
                let item = menu_item(
                    mtm,
                    &session_title(&session.title),
                    Some(sel!(selectSession:)),
                    "",
                );
                item.set_target_action(self, sel!(selectSession:));
                item.setTag(session.id.tag());
                item.setSubtitle(Some(&NSString::from_str(&agent_subtitle(
                    session.id,
                    session.kind,
                ))));
                menu.addItem(&item);
            }
        }
        popup.setMenu(Some(&menu));
        let tag = current.map_or(0, SessionId::tag);
        popup.selectItemWithTag(tag);
    }

    /// 新しいチャットのメニュー（ワークスペースごとに、エージェントを選ぶ）
    fn new_chat_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let current = self.window_workspace();
        let mut workspaces = crate::workspace::all();
        // ウィンドウで表示中のワークスペースを先頭に
        workspaces.sort_by_key(|w| Some(&w.id) != current.as_ref());
        for workspace in workspaces {
            menu.addItem(&NSMenuItem::sectionHeaderWithTitle(
                &NSString::from_str(&workspace.name),
                mtm,
            ));
            for kind in AgentKind::ALL {
                let item = menu_item(mtm, kind.title(), Some(sel!(newChat:)), "");
                item.set_target_action(self, sel!(newChat:));
                let spec = format!("{}{NEW_CHAT_SEPARATOR}{}", kind.key(), workspace.id);
                set_represented_object(&item, &NSString::from_str(&spec));
                menu.addItem(&item);
            }
        }
        menu
    }

    /// その他の操作のメニュー
    fn more_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        if let Some(session) = self.ivars().session.get()
            && let Some(kind) = agent::sessions()
                .into_iter()
                .find(|s| s.id == session)
                .map(|s| s.kind)
        {
            let settings = agent::model_settings(session);
            for (title, choices, current, action) in [
                (
                    "モデル",
                    kind.models(),
                    settings.model.as_deref(),
                    sel!(selectModel:),
                ),
                (
                    "思考の深さ",
                    kind.efforts(),
                    settings.effort.as_deref(),
                    sel!(selectEffort:),
                ),
            ] {
                let item = menu_item(mtm, title, None, "");
                item.setSubmenu(Some(&self.choice_menu(choices, current, action)));
                menu.addItem(&item);
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        for (title, action) in [
            ("ページの操作を確認しない", sel!(toggleAutoApprove:)),
            ("会話を消去（/clear）", sel!(clearChat:)),
            ("チャットを削除", sel!(deleteChat:)),
        ] {
            let item = menu_item(mtm, title, Some(action), "");
            item.set_target_action(self, action);
            menu.addItem(&item);
        }
        menu
    }

    /// モデルや思考の深さの選択肢のメニュー（先頭は「既定」。選んでいるものに印を付ける）
    fn choice_menu(
        &self,
        choices: &[Choice],
        current: Option<&str>,
        action: Sel,
    ) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let entries = std::iter::once(("", "既定")).chain(choices.iter().map(|c| (c.id, c.title)));
        for (id, title) in entries {
            let item = menu_item(mtm, title, Some(action), "");
            item.set_target_action(self, action);
            crate::cocoa::set_represented_object(&item, &NSString::from_str(id));
            let selected = current.unwrap_or_default() == id;
            item.setState(if selected {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            menu.addItem(&item);
        }
        menu
    }

    /// 確認のカードで答えた（`answer` は「確認の ID:allow」か「確認の ID:deny」）
    fn answer_approval(&self, answer: &str) {
        if let Some(session) = self.ivars().session.get()
            && let Some((approval, choice)) = answer.rsplit_once(':')
        {
            agent::resolve_approval(session, approval, choice == "allow");
        }
    }

    /// 会話をすべて描き直す
    fn render(&self) {
        let session = self.ivars().session.get();
        let items = session.map_or(Value::Array(Vec::new()), agent::transcript_json);
        let placeholder = Self::placeholder_text(session);
        self.run_script(&format!("noctis.render({items}, {})", json!(placeholder)));
        let busy = session.is_some_and(agent::is_busy);
        self.run_script(&format!("noctis.setBusy({busy})"));
    }

    /// 会話が空のときの案内
    fn placeholder_text(session: Option<SessionId>) -> String {
        let summary = session.and_then(|id| agent::sessions().into_iter().find(|s| s.id == id));
        match summary {
            Some(summary) => {
                let workspace = crate::workspace::all()
                    .into_iter()
                    .find(|w| w.id == summary.workspace)
                    .map_or(summary.workspace.clone(), |w| w.name);
                format!(
                    "{} が「{workspace}」のタブを読んだり操作したりできます。ほかのワークスペースには触れません。",
                    summary.kind.title()
                )
            }
            None => "メッセージを送ると、このワークスペースで Claude Code とのチャットを始めます。右上のボタンからエージェントを選んで始めることもできます。".to_owned(),
        }
    }

    /// 入力欄の案内と、送信・停止のボタンを今の状態に合わせる
    fn refresh_input_state(&self) {
        let ivars = self.ivars();
        let busy = ivars.session.get().is_some_and(agent::is_busy);
        if let Some(placeholder) = ivars.placeholder.get() {
            placeholder.setHidden(self.input().string().length() > 0);
        }
        if let Some(send) = ivars.send.get() {
            let (symbol, description) = if busy {
                ("stop.circle.fill", "停止")
            } else {
                ("arrow.up.circle.fill", "送信")
            };
            send.setImage(send_symbol(symbol, description).as_deref());
            send.setToolTip(Some(&NSString::from_str(if busy {
                "停止"
            } else {
                "送信（Enter）"
            })));
            let color = if busy || self.input().string().length() > 0 {
                NSColor::controlAccentColor()
            } else {
                NSColor::tertiaryLabelColor()
            };
            send.setContentTintColor(Some(&color));
        }
        if ivars.loaded.get() {
            self.run_script(&format!("noctis.setBusy({busy})"));
        }
    }

    fn run_script(&self, script: &str) {
        let ivars = self.ivars();
        if !ivars.loaded.get() {
            // 読み込み終えたら render で描く
            return;
        }
        if let Some(web_view) = ivars.web_view.get() {
            web_view.evaluate_script(script, None);
        }
    }

    /// 会話の中のリンクを、セッションのワークスペースの新しいタブで開く
    fn open_link(&self, url: &str) {
        let Ok(url) = url::Url::parse(url) else {
            return;
        };
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        let workspace = self
            .ivars()
            .session
            .get()
            .and_then(|id| agent::sessions().into_iter().find(|s| s.id == id))
            .map(|s| s.workspace);
        if let Some(controller) = controller_for_view(self.view()) {
            let workspace = workspace.or_else(|| controller.current_workspace());
            controller.add_tab(workspace, Some(&url));
        }
    }
}

/// 題名（長ければ切る。まだなければ「新しいチャット」）
fn session_title(title: &str) -> String {
    let title = title.lines().next().unwrap_or_default().trim();
    if title.is_empty() {
        return "新しいチャット".to_owned();
    }
    let mut chars = title.chars();
    let short: String = chars.by_ref().take(TITLE_MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

/// 区切り線
fn separator(mtm: MainThreadMarker) -> Retained<NSBox> {
    let line = NSBox::new(mtm);
    line.setBoxType(NSBoxType::Separator);
    line.setTranslatesAutoresizingMaskIntoConstraints(false);
    line
}

/// ボタンの下にメニューを出す
fn pop_up_below(menu: &NSMenu, button: &NSButton) {
    let bounds = button.bounds();
    menu.popUpMenuPositioningItem_atLocation_inView(
        None,
        NSPoint::new(0.0, bounds.size.height + 4.0),
        Some(button),
    );
}

/// 会話の表示に使う Web ビュー（保存しないデータストア。背景は透かす）
fn make_chat_web_view(mtm: MainThreadMarker) -> Retained<WKWebView> {
    // SAFETY: 設定のオブジェクトを作り、保存しないデータストアを入れるだけ
    let configuration = unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        configuration
    };
    // SAFETY: WKWebView の指定イニシャライザを呼ぶだけ
    let web_view = unsafe {
        WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), NSRect::ZERO, &configuration)
    };
    // SAFETY: WKWebView が受け付ける drawsBackground に NSNumber の false を入れるだけ（背景を透かす）
    unsafe {
        let _: () = msg_send![&web_view, setValue: &*NSNumber::new_bool(false), forKey: &*NSString::from_str("drawsBackground")];
    }
    web_view
}

/// メニュー項目に入れた選択肢の ID（空なら「既定」で None）
fn represented_choice(sender: Option<&NSMenuItem>) -> Option<String> {
    sender
        .and_then(NSMenuItem::representedObject)
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|s| s.to_string())
        .filter(|id| !id.is_empty())
}

/// セッションの選択に出す、エージェントの名前（モデルを選んでいれば「Claude Code · Haiku」）
fn agent_subtitle(session: SessionId, kind: AgentKind) -> String {
    let model = agent::model_settings(session).model;
    match model.and_then(|id| kind.models().iter().find(|c| c.id == id)) {
        Some(choice) => format!("{} · {}", kind.title(), choice.title),
        None => kind.title().to_owned(),
    }
}

/// 確認のカードの答えを返すリンクの頭
const APPROVAL_SCHEME: &str = "noctis-approval:";

/// 確認を待っているセッションを見せる。どこかのウィンドウで表示中なら何もしない。
/// なければセッションのワークスペースを表示中のウィンドウ（なければ手前の通常のウィンドウ）でチャットを開く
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
    let Some(workspace) = agent::sessions()
        .into_iter()
        .find(|s| s.id == session)
        .map(|s| s.workspace)
    else {
        return;
    };
    let controller = controllers
        .iter()
        .find(|c| c.current_workspace().as_deref() == Some(workspace.as_str()))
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

/// agent の変化を、すべてのウィンドウのチャットに届ける（起動したときに一度だけ呼ぶ）
pub(crate) fn install() {
    agent::set_observer(|update| {
        for controller in all_controllers() {
            if let Some(panel) = controller.chat_panel() {
                panel.handle(update);
            }
        }
    });
}

impl ChatPanel {
    /// ウィンドウがアクティブかどうかに合わせて、背面に重ねる色の濃さを変える
    pub(crate) fn set_active(&self, active: bool) {
        ui::set_work_area_backdrop_active(self.view(), active);
    }
}

impl WindowController {
    /// このウィンドウのチャット（まだ開いたことがなければ None）
    pub(crate) fn chat_panel(&self) -> Option<Retained<ChatPanel>> {
        self.chat_panel_cell().get().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_shortened() {
        assert_eq!(session_title(""), "新しいチャット", "empty");
        assert_eq!(session_title("hello\nworld"), "hello", "first line");
        let long = "あ".repeat(TITLE_MAX_CHARS + 5);
        assert_eq!(
            session_title(&long).chars().count(),
            TITLE_MAX_CHARS + 1,
            "shortened with ellipsis"
        );
    }
}

/// 送信・停止のボタンの画像（少し大きくする）
fn send_symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        SEND_SYMBOL_POINT_SIZE,
        // SAFETY: AppKit が定義する変更されない定数を読むだけ
        unsafe { objc2_app_kit::NSFontWeightRegular },
    );
    ui::symbol_image(name, description)?.imageWithSymbolConfiguration(&configuration)
}
