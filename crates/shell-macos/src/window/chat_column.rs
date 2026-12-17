// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ウィンドウの右側のチャットのカラムの開閉と幅（中身は `crate::chat`）。

use std::cell::OnceCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilitySplitterRole, NSAnimationContext, NSCursor, NSEvent, NSView,
};
use objc2_foundation::{NSString, NSUserDefaults};

use crate::agent::{self, SessionId};
use crate::chat::{
    CHAT_DEFAULT_WIDTH, CHAT_MAX_WIDTH, CHAT_MIN_WIDTH, ChatPanel, DEFAULTS_CHAT_WIDTH,
};
use crate::ui::{animation_duration, is_same_object};
use crate::window::layout::PanelChange;
use crate::window::{TabId, WindowController, controller_for_view};

/// 開閉のアニメーションの長さ（秒。サイドバーと同じ）
const CHAT_ANIMATION_DURATION: f64 = 0.25;

/// 左端の、幅を変えるためにつかむ部分の幅
pub(crate) const CHAT_DIVIDER_WIDTH: f64 = 6.0;

define_class!(
    /// チャットのカラムの左端の、幅を変えるためにつかむ部分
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
                NSUserDefaults::standardUserDefaults().setDouble_forKey(
                    app.ivars().chat_width.get(),
                    &NSString::from_str(DEFAULTS_CHAT_WIDTH),
                );
                crate::app::save_all_sessions();
            }
        }
    }
);

impl ChatDivider {
    /// ドラッグしているウィンドウと、カーソルの左端からの位置
    fn drag_target(&self, event: &NSEvent) -> Option<(Retained<WindowController>, f64)> {
        let root = self.window()?.contentView()?;
        let point = root.convertPoint_fromView(event.locationInWindow(), None);
        Some((controller_for_view(self)?, point.x))
    }

    fn make(mtm: MainThreadMarker) -> Retained<NSView> {
        // SAFETY: ChatDivider は NSView の子クラスで、init で使える状態になる
        let divider: Retained<ChatDivider> = unsafe { msg_send![ChatDivider::alloc(mtm), init] };
        divider.setAccessibilityElement(true);
        // SAFETY: AppKit が定義する定数を読むだけ
        divider.setAccessibilityRole(Some(unsafe { NSAccessibilitySplitterRole }));
        divider.setAccessibilityLabel(Some(&NSString::from_str("エージェントの幅")));
        Retained::into_super(divider)
    }
}

impl WindowController {
    pub(crate) fn chat_panel_cell(&self) -> &OnceCell<Retained<ChatPanel>> {
        &self.ivars().chat_panel
    }

    /// 保存しておいた幅を読む
    pub(crate) fn load_chat_width(&self) {
        let width = NSUserDefaults::standardUserDefaults()
            .doubleForKey(&NSString::from_str(DEFAULTS_CHAT_WIDTH));
        self.ivars().chat_width.set(if width > 0.0 {
            width.clamp(CHAT_MIN_WIDTH, CHAT_MAX_WIDTH)
        } else {
            CHAT_DEFAULT_WIDTH
        });
    }

    /// 開いているときのカラムの幅（閉じていれば 0）
    pub(crate) fn chat_column_width(&self) -> f64 {
        if self.ivars().chat_visible.get() {
            self.ivars().chat_width.get()
        } else {
            0.0
        }
    }

    /// 「表示」>「エージェント」。開いていれば閉じる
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

    /// 「表示」>「エージェント」。表示中のタブ（panel_tab）のカラムを開き、入力欄を入力の対象にする
    pub(crate) fn show_chat(&self) {
        self.open_chat(PanelChange::User);
    }

    /// panel_tab のカラムを開き、そのタブの会話を出す（初めてなら作る）。メニューなどで開くときは入力欄を入力の対象にして
    /// アニメーションで開き、タブを切り替えたときはすぐ開く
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
        // 消した会話なら、何も選んでいない状態（次の発言で新しく作る）
        let session = key.as_deref().and_then(agent::session_for_key);
        if ivars.chat_panel.get().is_none() {
            let panel = ChatPanel::new(self.mtm(), session);
            root.addSubview(panel.view());
            panel.set_active(window.isKeyWindow() || window.isMainWindow());
            let divider = ChatDivider::make(self.mtm());
            root.addSubview(&divider);
            let _ = ivars.chat_panel.set(panel);
            let _ = ivars.chat_divider.set(divider);
            // 閉じた状態（右の外）から開くアニメーションを始める
            self.layout_content();
        }
        let Some(panel) = ivars.chat_panel.get() else {
            return;
        };
        panel.show_tab_session(session);
        let was_visible = ivars.chat_visible.replace(true);
        self.refresh_chat_button();
        // 開閉の状態は次の起動のために保存する
        crate::app::save_all_sessions();
        panel.view().setHidden(false);
        if change == PanelChange::User {
            window.makeFirstResponder(Some(panel.input()));
        }
        if !was_visible {
            self.apply_chat(change == PanelChange::User);
        }
    }

    /// 「表示」>「エージェント」で閉じる（会話は続く。入力中ならページに戻す）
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

    /// カラムを閉じる（タブの開閉の状態は変えない）。`animate` でなければすぐ閉じる
    pub(crate) fn close_chat_column(&self, animate: bool) {
        let ivars = self.ivars();
        ivars.chat_visible.set(false);
        self.refresh_chat_button();
        crate::app::save_all_sessions();
        self.apply_chat(animate);
        let Some(window) = ivars.window.get() else {
            return;
        };
        let focused_chat = match (window.firstResponder(), ivars.chat_panel.get()) {
            (Some(responder), Some(panel)) => is_same_object(&*responder, panel.input()),
            _ => false,
        };
        if focused_chat {
            match self.active_web_view() {
                Some(web_view) => window.makeFirstResponder(Some(&web_view)),
                None => window.makeFirstResponder(None),
            };
        }
    }

    /// カラムで会話を切り替えた・新しく作った。panel_tab の会話として覚える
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

    /// 会話 `key` を持つタブ（なければ None）
    pub(crate) fn tab_with_chat_session(&self, key: &str) -> Option<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.chat_session.as_deref() == Some(key))
            .map(|t| t.id)
    }

    /// 開閉を反映する（`animate` ならアニメーションで。閉じたら隠す）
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

    /// 開閉をアニメーションで反映する。閉じ終わったら隠す
    fn animate_chat(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(CHAT_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.layout_content();
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            let ivars = this.ivars();
            if !ivars.chat_visible.get()
                && let Some(panel) = ivars.chat_panel.get()
            {
                panel.view().setHidden(true);
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }

    /// ドラッグ中の幅を、カーソルの位置 `x`（ウィンドウの左端から）に合わせる
    fn resize_chat(&self, x: f64) {
        let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) else {
            return;
        };
        let width = (root.bounds().size.width - x).clamp(CHAT_MIN_WIDTH, CHAT_MAX_WIDTH);
        self.ivars().chat_width.set(width);
        self.layout_content();
    }

    /// layout_content から: カラムと左端のつかむ部分を置く（`right` はカラムの右端（ウィンドウの右端から余白の分内側）、
    /// `bottom` は下部ターミナルの上端、`height` はそこからツールバーの下までの高さ）
    pub(crate) fn layout_chat(&self, right: f64, bottom: f64, height: f64) {
        let ivars = self.ivars();
        let width = ivars.chat_width.get();
        let visible = ivars.chat_visible.get();
        if let Some(panel) = ivars.chat_panel.get() {
            // 閉じるときは右へずらしてウィンドウの外に出す（`right` の右には余白がある）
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
                // 中の Web ビューは、アニメーションの中で大きさを変えると元に戻ることがある
                // （ターミナルを開いてもカラムの高さが縮まなかった）ので、大きさはアニメーションの外ですぐに変える
                NSAnimationContext::beginGrouping();
                let context = NSAnimationContext::currentContext();
                context.setDuration(0.0);
                context.setAllowsImplicitAnimation(false);
                view.setFrame(objc2_foundation::NSRect::new(current.origin, frame.size));
                NSAnimationContext::endGrouping();
            }
            // 位置（開閉で横に滑らせる）はアニメーションさせる
            view.setFrameOrigin(frame.origin);
        }
        if let Some(divider) = ivars.chat_divider.get() {
            divider.setHidden(!visible);
            divider.setFrame(objc2_foundation::NSRect::new(
                // ページとの間の余白の真ん中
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
