// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブの追加・切り替え・閉じる・開き直す。

use noctis_core::tabs::{self, Neighbor};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::NSAutoresizingMaskOptions;
use objc2_foundation::{
    NSData, NSError, NSKeyValueObservingOptions, NSObjectNSKeyValueObserverRegistration, NSString,
};
use objc2_web_kit::WKNavigation;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use url::Url;

use crate::app::save_all_sessions;
use crate::webkit::{load, set_obscured_top_inset, show_error_page};
use crate::window::{OBSERVED_KEYS, Tab, TabId, WindowController};
use crate::{notifications, session};

/// 新しく開くタブをすぐ表示するか
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activation {
    /// 開いたタブに切り替える
    Foreground,
    /// 今のタブのまま、後ろに開く
    Background,
}

/// 表示中のタブの情報を出し直すときに、アドレスバーの文字をどうするか
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AddressText {
    /// 入力中なら書き換えない
    KeepWhileEditing,
    /// 入力中でも表示中のページの URL にする（タブを切り替えたとき）
    Replace,
}

/// ⌘⇧T で開き直せる閉じたタブの数
pub(crate) const MAX_CLOSED_TABS: usize = 20;

/// タブを保存できる形にする。何も開いていないタブは None
pub(crate) fn snapshot_tab(tab: &Tab) -> Option<session::SavedTab> {
    if let Some(pending) = &tab.pending {
        return Some(session::SavedTab {
            url: pending.url.clone(),
            title: pending.title.clone(),
            state: pending.state.clone(),
        });
    }
    // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
    let url = unsafe { tab.web_view.URL() }
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string());
    if url.is_empty() || url == "about:blank" {
        return None;
    }
    Some(session::SavedTab {
        url,
        // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
        title: unsafe { tab.web_view.title() }.map_or_default(|t| t.to_string()),
        // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
        state: unsafe { tab.web_view.interactionState() }.and_then(|s| s.downcast::<NSData>().ok()),
    })
}

impl WindowController {
    /// 前回のタブを復元し、`url` を新しいタブで開く。何も開いていなければホームを開く
    pub(super) fn restore_tabs(
        &self,
        saved: Option<session::SavedWindow>,
        url: Option<Url>,
        configuration: &WKWebViewConfiguration,
    ) {
        // 前回のタブを復元する（表示中だったタブ以外は、表示するまで読み込まない）
        if let Some(saved) = saved {
            let active = saved.active;
            let ids: Vec<TabId> = saved
                .tabs
                .into_iter()
                .map(|tab| {
                    self.insert_tab(configuration, None, Some(tab), Activation::Background)
                        .0
                })
                .collect();
            if let Some(id) = ids.get(active) {
                self.activate_tab(*id);
            }
        }
        // URL は新しいタブで開く。何も開いていなければホームを開く
        if url.is_some() || self.ivars().tabs.borrow().is_empty() {
            let url = url.unwrap_or_else(|| {
                Url::parse(noctis_core::DEFAULT_HOME).expect("valid default URL")
            });
            self.add_tab(configuration, Some(&url));
        }
    }

    /// ターミナルで ⌘ クリックしたリンクなどを新しいタブで開く
    pub(crate) fn open_in_new_tab(&self, text: &str) {
        let Some(url) = noctis_core::resolve_location(text) else {
            return;
        };
        if let Some(configuration) = self.ivars().configuration.get().cloned() {
            self.add_tab(&configuration, Some(&url));
        }
    }

    /// 何も読み込まない新しいタブを前面に開く。
    pub(crate) fn open_blank_tab(&self) {
        if let Some(configuration) = self.ivars().configuration.get().cloned() {
            self.add_tab(&configuration, None);
        }
    }

    /// タブを追加して前面に出す。`url` が `None` なら何も読み込まない（ページ側から開かれたタブや新規タブ）。
    pub(crate) fn add_tab(
        &self,
        configuration: &WKWebViewConfiguration,
        url: Option<&Url>,
    ) -> Retained<WKWebView> {
        self.insert_tab(configuration, url, None, Activation::Foreground)
            .1
    }

    /// 表示中のタブのすぐ後ろに空のタブを追加する（リンクから開くタブ）
    pub(crate) fn insert_tab_after_active(
        &self,
        configuration: &WKWebViewConfiguration,
        activation: Activation,
    ) -> Retained<WKWebView> {
        let active_index = self.ivars().active_tab.get().and_then(|active| {
            self.ivars()
                .tabs
                .borrow()
                .iter()
                .position(|t| t.id == active)
        });
        let (id, web_view) = self.insert_tab(configuration, None, None, Activation::Background);
        if let Some(index) = active_index {
            let mut tabs = self.ivars().tabs.borrow_mut();
            if let Some(tab) = tabs.pop() {
                let index = (index + 1).min(tabs.len());
                tabs.insert(index, tab);
            }
        }
        match activation {
            Activation::Foreground => self.activate_tab(id),
            Activation::Background => {
                self.refresh_tab_list();
                save_all_sessions();
            }
        }
        web_view
    }

    /// タブを末尾に追加する。`pending` があれば、初めて表示するときにそのページを読み込む。
    pub(crate) fn insert_tab(
        &self,
        configuration: &WKWebViewConfiguration,
        url: Option<&Url>,
        pending: Option<session::SavedTab>,
        activation: Activation,
    ) -> (TabId, Retained<WKWebView>) {
        let mtm = self.mtm();
        let container = self.ivars().container.get().expect("window is open");
        // SAFETY: WKWebView の指定イニシャライザを、ウィンドウで共有する設定で呼ぶ
        let web_view = unsafe {
            WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                container.bounds(),
                configuration,
            )
        };
        web_view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        // SAFETY: デリゲートは弱参照で、タブを閉じるとき（detach_web_view）に外す。KVO も同じ self とキーで detach_web_view で解除する
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            // 2 本指スワイプで戻る / 進む、ピンチで拡大
            web_view.setAllowsBackForwardNavigationGestures(true);
            web_view.setAllowsMagnification(true);
            // Safari の「開発」メニューや showWebInspector から検査できるようにする
            web_view.setInspectable(true);
            notifications::install(&web_view);
            for key in OBSERVED_KEYS {
                web_view.addObserver_forKeyPath_options_context(
                    self,
                    &NSString::from_str(key),
                    NSKeyValueObservingOptions::New,
                    std::ptr::null_mut(),
                );
            }
        }
        web_view.setHidden(true);
        container.addSubview(&web_view);
        if let Some(window) = self.ivars().window.get()
            && let Some(root) = window.contentView()
        {
            let top = (root.bounds().size.height - window.contentLayoutRect().size.height).max(0.0);
            set_obscured_top_inset(&web_view, top);
        }

        let id = self.ivars().next_tab_id.get().next();
        self.ivars().next_tab_id.set(id);
        self.ivars().tabs.borrow_mut().push(Tab {
            id,
            web_view: web_view.clone(),
            favicon: None,
            pending,
        });
        if let Some(url) = url {
            load(&web_view, url);
        }
        match activation {
            Activation::Foreground => self.activate_tab(id),
            Activation::Background => self.refresh_tab_list(),
        }
        (id, web_view)
    }

    pub(crate) fn close_tab_by_id(&self, id: TabId) {
        let (index, tab) = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(index) = tabs.iter().position(|t| t.id == id) else {
                return;
            };
            (index, tabs.remove(index))
        };
        if let Some(saved) = snapshot_tab(&tab) {
            let mut closed = self.ivars().closed_tabs.borrow_mut();
            closed.push((index, saved));
            // 古いものから捨てる
            if closed.len() > MAX_CLOSED_TABS {
                closed.remove(0);
            }
        }
        self.detach_web_view(&tab.web_view);

        if self.ivars().active_tab.get() == Some(id) {
            self.ivars().active_tab.set(None);
            let next = {
                let tabs = self.ivars().tabs.borrow();
                tabs.get(index)
                    .or_else(|| tabs.get(index.wrapping_sub(1)))
                    .map(|t| t.id)
            };
            if let Some(next) = next {
                self.activate_tab(next);
            }
        }
        self.refresh_tab_list();
        save_all_sessions();

        // 最後のタブを閉じたらウィンドウを閉じる（アプリも終了する）
        if self.ivars().tabs.borrow().is_empty()
            && let Some(window) = self.ivars().window.get()
        {
            window.performClose(None);
        }
    }

    pub(crate) fn activate_tab(&self, id: TabId) {
        // 検索はタブごとなので、切り替えたら閉じる
        if let Some(find_bar) = self.ivars().find_bar.get() {
            find_bar.view.setHidden(true);
        }
        self.hide_suggestions();
        // 復元したまま読み込んでいないタブなら、ここで読み込む
        let pending = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
            .and_then(|t| t.pending.take().map(|p| (t.web_view.clone(), p)));
        if let Some((web_view, pending)) = pending {
            match &pending.state {
                // SAFETY: 保存しておいた interactionState（NSData）を、まだ読み込んでいない Web ビューに戻すだけ
                Some(state) => unsafe { web_view.setInteractionState(Some(state)) },
                None => {
                    if let Ok(url) = Url::parse(&pending.url) {
                        load(&web_view, &url);
                    }
                }
            }
        }
        let mut active = None;
        for tab in self.ivars().tabs.borrow().iter() {
            let is_active = tab.id == id;
            tab.web_view.setHidden(!is_active);
            if is_active {
                active = Some(tab.web_view.clone());
            }
        }
        let Some(web_view) = active else { return };
        self.ivars().active_tab.set(Some(id));
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&web_view));
        }
        self.refresh_tab_list();
        // タブを切り替えたら、入力中でもアドレスバーをそのタブの URL にする
        self.refresh_active_tab_info(AddressText::Replace);
        save_all_sessions();
    }

    pub(crate) fn activate_tab_at(&self, index: usize) {
        let id = self.ivars().tabs.borrow().get(index).map(|t| t.id);
        if let Some(id) = id {
            self.activate_tab(id);
        }
    }

    /// ⌘1〜⌘9 の番号のタブに切り替える（⌘9 は最後のタブ）
    pub(crate) fn activate_tab_number(&self, number: usize) {
        let count = self.ivars().tabs.borrow().len();
        if let Some(index) = tabs::index_for_number(number, count) {
            self.activate_tab_at(index);
        }
    }

    pub(crate) fn activate_neighbor_tab(&self, neighbor: Neighbor) {
        let index = {
            let tabs = self.ivars().tabs.borrow();
            self.ivars()
                .active_tab
                .get()
                .and_then(|id| tabs.iter().position(|t| t.id == id))
                .and_then(|current| tabs::neighbor_index(current, tabs.len(), neighbor))
        };
        if let Some(index) = index {
            self.activate_tab_at(index);
        }
    }

    pub(crate) fn tab_of(&self, web_view: &WKWebView) -> Option<TabId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| std::ptr::eq(&raw const *t.web_view, web_view))
            .map(|t| t.id)
    }

    pub(crate) fn active_web_view(&self) -> Option<Retained<WKWebView>> {
        let active = self.ivars().active_tab.get()?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == active)
            .map(|t| t.web_view.clone())
    }

    /// 表示中のタブの URL とタイトルをアドレスバーとウィンドウタイトルに反映する。
    /// `force` が false のときは、入力中のアドレスバーを上書きしない。
    pub(crate) fn refresh_active_tab_info(&self, address_text: AddressText) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
        let title = unsafe { web_view.title() }
            .map(|t| t.to_string())
            .filter(|t| !t.is_empty());
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(title.as_deref().unwrap_or("noctis")));
        }
        if let Some(address_bar) = self.ivars().address_bar.get()
            && (address_text == AddressText::Replace || address_bar.currentEditor().is_none())
        {
            // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
            let url = unsafe { web_view.URL() }
                .and_then(|u| u.absoluteString())
                .map(|s| s.to_string())
                .filter(|s| s != "about:blank")
                .unwrap_or_default();
            address_bar.setStringValue(&NSString::from_str(&url));
        }
        self.refresh_bookmark_button();
        self.refresh_security_button();
    }

    pub(crate) fn show_error_page(&self, web_view: &WKWebView, error: &NSError) {
        self.remember_error_page(show_error_page(web_view, error));
    }

    /// 読み込み中のエラーページを覚えておく（読み込みが終わっても履歴に残さないため）
    pub(crate) fn remember_error_page(&self, navigation: Option<Retained<WKNavigation>>) {
        if let Some(navigation) = navigation {
            let mut pages = self.ivars().error_pages.borrow_mut();
            // 読み込みが終わらなかったものが溜まらないようにする
            if pages.len() >= 16 {
                pages.remove(0);
            }
            pages.push(navigation);
        }
    }

    /// 表示中のページの URL とタイトル（何も開いていなければ None）
    pub(crate) fn current_page(&self) -> Option<(String, String)> {
        let web_view = self.active_web_view()?;
        // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
        let url = unsafe { web_view.URL() }?.absoluteString()?.to_string();
        // SAFETY: メインスレッドで、生きている WKWebView のプロパティを読むだけ（objc2 では unsafe と宣言されている）
        let title = unsafe { web_view.title() }.map_or_default(|t| t.to_string());
        Some((url, title))
    }
}
