// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ウィンドウの中の配置と、サイドバー・下部ターミナルの開閉。

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSUserDefaults};

use super::terminal_strip::STRIP_HEIGHT;
use crate::ui::animation_duration;
use crate::ui::is_same_object;
use crate::window::sidebar::{SIDEBAR_COMPACT_WIDTH, SIDEBAR_DIVIDER_WIDTH};
use crate::window::{TabId, WindowController};
use crate::{find_bar, terminal};

/// ページの板とウィンドウの端・チャット・ターミナルの間の余白
pub(crate) const PAGE_MARGIN: f64 = 8.0;

/// ページ・チャット・ターミナルの板の角の丸み
pub(crate) const PAGE_CORNER_RADIUS: f64 = 10.0;

/// ターミナルの板の内側の余白（角丸に文字がかからないように）
const TERMINAL_INSET: f64 = 6.0;

pub(crate) const TERMINAL_DEFAULT_HEIGHT: f64 = 280.0;

pub(crate) const TERMINAL_MIN_HEIGHT: f64 = 80.0;

pub(crate) const TERMINAL_ANIMATION_DURATION: f64 = 0.25;

/// ターミナルを広げても、ページの表示に最低限残す高さ
pub(crate) const TERMINAL_MIN_PAGE_HEIGHT: f64 = 120.0;

/// サイドバーの切り替えアニメーションの長さ（秒）
pub(crate) const SIDEBAR_ANIMATION_DURATION: f64 = 0.25;

/// 下部ターミナルの高さ（NSUserDefaults のキー）
pub(crate) const DEFAULTS_TERMINAL_HEIGHT: &str = "TerminalHeight";

/// ターミナルの高さを、最小の高さとページに残す高さの間に収める（`available` はツールバーの下の高さ）。
/// ウィンドウが低すぎて両方を満たせないときは最小の高さにする（clamp は下限が上限を超えると panic する）
fn clamped_terminal_height(height: f64, available: f64) -> f64 {
    height
        .min(available - TERMINAL_MIN_PAGE_HEIGHT)
        .max(TERMINAL_MIN_HEIGHT)
}

/// 下部ターミナルとエージェントのカラムを開く理由
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PanelChange {
    /// メニュー・ボタン・ショートカットで開く（入力の対象にし、アニメーションで開く）
    User,
    /// タブを切り替えた（入力の対象はページのまま、アニメーションせずにすぐ開く）
    TabSwitch,
}

impl WindowController {
    /// サイドバーとページの領域を、ツールバーの高さとサイドバーの表示状態に合わせて配置する。
    pub(crate) fn layout_content(&self) {
        let ivars = self.ivars();
        let Some(window) = ivars.window.get() else {
            return;
        };
        let Some(root) = window.contentView() else {
            return;
        };
        let bounds = root.bounds();
        // ツールバーに隠れる上端の高さ
        let top = (bounds.size.height - window.contentLayoutRect().size.height).max(0.0);
        if let Some(backdrop) = ivars.toolbar_backdrop.get() {
            backdrop.setFrame(NSRect::new(
                NSPoint::new(0.0, bounds.size.height - top),
                NSSize::new(bounds.size.width, top),
            ));
        }
        self.layout_settings_overlay(bounds.size.width, bounds.size.height - top);
        // コンパクト表示と隠しているときは、ウィジェットを出さない
        self.refresh_sidebar_widgets();
        let hidden = ivars.sidebar_hidden.get();
        let full_width = if ivars.sidebar_compact.get() {
            SIDEBAR_COMPACT_WIDTH
        } else {
            ivars.sidebar_width.get()
        };
        let sidebar_width = if hidden { 0.0 } else { full_width };
        // 右側のチャットのカラム（閉じていれば 0）。下部ターミナルの上に置く
        let chat_width = self.chat_column_width();
        if let Some(sidebar) = ivars.sidebar.get() {
            // 隠すときは左へずらしてウィンドウの外に出す（アニメーションで滑らせるため）
            sidebar.setFrame(NSRect::new(
                NSPoint::new(if hidden { -full_width } else { 0.0 }, 0.0),
                NSSize::new(full_width, bounds.size.height - top),
            ));
            sidebar.layoutSubtreeIfNeeded();
        }
        if let Some(divider) = ivars.sidebar_divider.get() {
            // 境目をはさんで左右に半分ずつ。隠しているときはつかめないようにする
            divider.setHidden(hidden);
            divider.setFrame(NSRect::new(
                NSPoint::new(full_width - SIDEBAR_DIVIDER_WIDTH / 2.0, 0.0),
                NSSize::new(SIDEBAR_DIVIDER_WIDTH, bounds.size.height - top),
            ));
            if let Some(window) = ivars.window.get() {
                window.invalidateCursorRectsForView(divider);
            }
        }
        // 開いているときの高さ。閉じているときは枠の高さを 0 にする（開閉はこの高さのアニメーション）
        let full_terminal_height =
            clamped_terminal_height(ivars.terminal_height.get(), bounds.size.height - top);
        let terminal_height = if ivars.terminal_visible.get() {
            full_terminal_height
        } else {
            0.0
        };
        // ページ・チャット・ターミナルは、それぞれ角丸の板にして、ウィンドウの端と互いの間に余白を空ける。
        // サイドバーとの間はサイドバーの中の余白で足りるので、サイドバーを隠したときだけ空ける
        let left = sidebar_width + if hidden { PAGE_MARGIN } else { 0.0 };
        let right = bounds.size.width - PAGE_MARGIN;
        // ターミナルの上の余白は、開閉のアニメーションで高さと一緒に増減させる
        let above_terminal = PAGE_MARGIN + terminal_height + terminal_height.min(PAGE_MARGIN);
        let upper_height = (bounds.size.height - top - above_terminal).max(0.0);
        self.layout_chat(right, above_terminal, upper_height);
        self.layout_terminal(left, right, terminal_height, full_terminal_height);
        let page_right = if chat_width > 0.0 {
            right - chat_width - PAGE_MARGIN
        } else {
            right
        };
        let page = NSRect::new(
            NSPoint::new(left, above_terminal),
            NSSize::new((page_right - left).max(0.0), upper_height),
        );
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
            // ページの右上（ツールバーの下）に浮かべる
            find_bar.view.setFrame(NSRect::new(
                NSPoint::new(
                    page.origin.x + page.size.width - find_bar::WIDTH - find_bar::MARGIN,
                    page.origin.y + page.size.height - find_bar::HEIGHT - find_bar::MARGIN,
                ),
                NSSize::new(find_bar::WIDTH, find_bar::HEIGHT),
            ));
        }
    }

    /// タブの入れ物と Web ビューを、ページの板（大きさ `page`）に合わせて置く。
    /// 板の大きさが変わっても、Web ビューの autoresizing が効かないことがある（起動時に復元したタブで、
    /// 上がはみ出して切れた）ので、毎回合わせ直す。インスペクタを開いているタブ（入れ物に Web ビュー以外の
    /// ビューがあるとき）は、WebKit が Web ビューの大きさを決めるので、入れ物だけを置く
    fn layout_tab_views(&self, page: NSSize) {
        let tabs = self.ivars().tabs.borrow();
        // container.bounds() はアニメーション中（チャットの開閉など）は動く前の大きさを返すので、行き先の大きさを使う。
        // Web ビューの大きさはアニメーションさせると元に戻ることがあるので、アニメーションの外ですぐに変える
        // レスポンシブデザインモードのタブは、端末の大きさにして中央に置く
        NSAnimationContext::beginGrouping();
        let context = NSAnimationContext::currentContext();
        context.setDuration(0.0);
        context.setAllowsImplicitAnimation(false);
        for tab in tabs.iter() {
            // 並べているタブは、入れ物を板の左右の半分に置く
            let host_frame = self
                .split_frame(tab.id, page)
                .unwrap_or(NSRect::new(NSPoint::new(0.0, 0.0), page));
            let (frame, fit) = Self::web_view_frame(tab.responsive, host_frame.size);
            if let Some(host) = super::tabs::tab_host(&tab.web_view) {
                host.setFrame(host_frame);
                if !super::reader::has_inspector(&tab.web_view) {
                    tab.web_view.setFrame(frame);
                }
            }
            super::responsive::set_fit_scale(&tab.web_view, tab.responsive, fit);
        }
        NSAnimationContext::endGrouping();
    }

    /// ターミナルの板を置く（`terminal_height` はいまの高さ、`full_height` は開いたときの高さ）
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
            // ターミナルはチャットのカラムの下まで広げる
            panel.setFrame(NSRect::new(
                NSPoint::new(left, PAGE_MARGIN),
                NSSize::new(terminal_width, terminal_height),
            ));
        }
        // 上端に、タブのターミナルとスペースのターミナルを切り替える帯を置く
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
            // ターミナルは常に開いたときの大きさで、帯の下に付ける（角丸に文字がかからないよう内側に余白を空ける）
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

    /// ページ・チャット・ターミナルの板のまわりのぼかしを置く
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

    /// ページを並べる領域（サイドバーの右、ターミナルの上）
    /// ページの領域（page）の上に重ねるもの（並べて表示・プレビュー・新しいタブのページ・レスポンシブ）を置く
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

    /// カーソルを乗せたリンクの URL をページの左下に出す（None なら隠す）
    pub(crate) fn show_link_status(&self, url: Option<&str>) {
        if let Some(link_status) = self.ivars().link_status.get() {
            link_status.set_url(url);
            link_status.layout(self.page_area());
        }
    }

    /// 下部ターミナルとエージェントのカラムを持つタブ（Split View で表示中なら左のタブ、そうでなければ表示中のタブ）
    pub(crate) fn panel_tab(&self) -> Option<TabId> {
        let active = self.ivars().active_tab.get()?;
        Some(
            self.ivars()
                .split
                .get()
                .filter(|(left, right)| active == *left || active == *right)
                .map_or(active, |(left, _)| left),
        )
    }

    /// 「表示」>「ターミナル」。表示中のタブ（panel_tab）のターミナルを開き、入力の対象にする
    /// （スペースのターミナルを選んでいたら、それを出す）
    pub(crate) fn show_terminal(&self) {
        self.reopen_space_terminal();
        self.open_terminal(PanelChange::User);
    }

    /// 下部ターミナルの枠（初めてなら作る）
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
        // サイドバーより奥（サイドバーを出し入れするアニメーションで上に重ならないように）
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

    /// panel_tab のターミナルを開く（初めてなら作り、シェルが終了していれば起動し直す）。
    /// いまのスペースのターミナルを選んでいたら、そちらを出す。
    /// メニューなどで開くときは入力の対象にしてアニメーションで開き、タブを切り替えて開き直すときは
    /// ページを入力の対象にしたまま、すぐ開く
    fn open_terminal(&self, change: PanelChange) {
        if let Some(view) = self.shown_space_terminal() {
            self.present_terminal(&view, change);
            return;
        }
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let Some(panel) = self.ensure_terminal_panel() else {
            return;
        };
        // タブのターミナル（なければ作る）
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
        // シェルを起動する前なら、スペースの作業フォルダで起動し、noctis につなぐ鍵を渡すようにする
        // （プライベートウィンドウはスペースがないのでホーム）
        if !view.has_surface() {
            self.prepare_tab_terminal(&view);
        }
        self.present_terminal(&view, change);
    }

    /// 枠に `view` を出して開く（ほかのターミナルは隠す。シェルが終了していれば起動し直す）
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
        for other in self.all_terminal_views() {
            other.setHidden(!is_same_object(&*other, &**view));
        }
        ivars.terminal_view.replace(Some(view.clone()));
        self.refresh_terminal_strip();
        self.space_terminal_presented(view);
        // 閉じた状態から開くアニメーションを始める（ターミナルを開いたときの大きさに置いてから）
        self.layout_content();
        ivars.terminal_visible.set(true);
        // 開閉の状態は次の起動のために保存する
        crate::app::save_all_sessions();
        panel.setHidden(false);
        // シェルの起動（libghostty の描画の準備）はアニメーションの前に済ませる。
        // アニメーション中に作ると、初回に描画されないため
        let started = view.ensure_surface();
        self.apply_terminal(change == PanelChange::User);
        if change == PanelChange::User && started {
            window.makeFirstResponder(Some(&**view));
        }
    }

    /// panel_tab でターミナルを開いているか
    pub(crate) fn panel_tab_terminal_open(&self) -> bool {
        let Some(owner) = self.panel_tab() else {
            return false;
        };
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .any(|t| t.id == owner && t.terminal_open)
    }

    /// 「表示」>「ターミナル」で閉じる（シェルは動かしたままにし、次に開いたときに続きから使える）。
    pub(crate) fn hide_terminal(&self) {
        // スペースのターミナルを出していたら、タブの開閉の状態は変えない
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

    /// 下部ターミナルの枠を閉じる（タブの開閉の状態は変えない）。`animate` でなければすぐ閉じる
    pub(crate) fn close_terminal_panel(&self, animate: bool) {
        let ivars = self.ivars();
        ivars.terminal_visible.set(false);
        crate::app::save_all_sessions();
        self.apply_terminal(animate);
        let Some(window) = ivars.window.get() else {
            return;
        };
        // ターミナルに入力中だったら、表示中のページに戻す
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

    /// タブを切り替えた・Split View の組が変わった。下部ターミナルとエージェントのカラムを、
    /// panel_tab で開いていたとおりにし、そのタブのターミナルと会話に切り替える
    /// （ページの大きさが変わるのをアニメーションで見せないよう、すぐ切り替える）
    pub(crate) fn sync_tab_panels(&self) {
        let Some(owner) = self.panel_tab() else {
            return;
        };
        let (chat_open, terminal_open, view) = {
            let tabs = self.ivars().tabs.borrow();
            let Some(tab) = tabs.iter().find(|t| t.id == owner) else {
                return;
            };
            (tab.chat_open, tab.terminal_open, tab.terminal.clone())
        };
        let ivars = self.ivars();
        // スペースのターミナルを選んでいるスペースなら、タブによらず開いたままにする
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
        // 帯の「Page」を、切り替えたタブのものにする
        self.refresh_terminal_strip();
        if chat_open {
            self.open_chat(PanelChange::TabSwitch);
        } else if self.chat_visible() {
            self.close_chat_column(false);
        }
    }

    /// タブを閉じた。そのタブのシェルを終了してターミナルを捨てる
    pub(crate) fn discard_tab_terminal(&self, view: &terminal::TerminalView) {
        view.destroy_surface();
        view.removeFromSuperview();
        let mut shown = self.ivars().terminal_view.borrow_mut();
        if shown.as_ref().is_some_and(|s| is_same_object(&**s, view)) {
            *shown = None;
        }
    }

    /// ターミナルの開閉を反映する（`animate` ならアニメーションで。閉じたら枠を隠す）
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

    /// ターミナルの開閉をアニメーションで反映する。閉じ終わったら枠を隠す（描画を止める）
    pub(crate) fn animate_terminal(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(TERMINAL_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.layout_content();
        });
        let this = self.retain();
        let completion = RcBlock::new(move || {
            let app = &this;
            let ivars = app.ivars();
            // 閉じている途中で開き直していなければ隠す
            if !ivars.terminal_visible.get()
                && let Some(panel) = ivars.terminal_panel.get()
            {
                panel.setHidden(true);
            }
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
    }

    /// 境界線のドラッグで高さを変える（`bottom_to_top` はウィンドウの下端から境界線までの高さ）。
    /// 合わせた高さを返す（ウィンドウがなければ None）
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

    /// ドラッグし終えた。高さを合わせ、次に開くときのために保存する
    pub(crate) fn finish_terminal_resize(&self, bottom_to_top: f64) {
        if let Some(height) = self.resize_terminal(bottom_to_top) {
            NSUserDefaults::standardUserDefaults()
                .setDouble_forKey(height, &NSString::from_str(DEFAULTS_TERMINAL_HEIGHT));
            crate::app::save_all_sessions();
        }
    }

    /// `view` のシェルが終了した（そのタブのターミナルを閉じる。次に開くと新しいシェルを起動する）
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

    /// サイドバーの幅・位置と文字の表示を、アニメーションで切り替える。
    pub(crate) fn animate_sidebar(&self) {
        let this = self.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(SIDEBAR_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            this.refresh_tab_list();
        });
        NSAnimationContext::runAnimationGroup(&changes);
    }
}
