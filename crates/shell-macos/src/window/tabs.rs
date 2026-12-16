// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブの追加・切り替え・閉じる・開き直す。

use crate::cocoa::WebViewExt;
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
use crate::webkit::{
    load, private_configuration, set_obscured_top_inset, show_error_page, workspace_configuration,
};
use crate::window::{OBSERVED_KEYS, Tab, TabId, WindowController};
use crate::{notifications, session, workspace};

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

/// Web ビューを、同じ親の中でいちばん奥に置く（表示中のタブより下にする。表示中のタブは動かさない）
fn send_to_back(web_view: &WKWebView) {
    // SAFETY: 親のビューを読むだけ
    if let Some(container) = unsafe { web_view.superview() } {
        container.addSubview_positioned_relativeTo(
            web_view,
            objc2_app_kit::NSWindowOrderingMode::Below,
            None,
        );
    }
}

/// エージェントに見せるタブの情報
pub(crate) struct AgentTab {
    pub(crate) id: TabId,
    pub(crate) web_view: Retained<WKWebView>,
    /// プライベートウィンドウのタブは None
    pub(crate) workspace: Option<String>,
    pub(crate) url: String,
    pub(crate) title: String,
    /// ウィンドウで表示中のタブか
    pub(crate) active: bool,
    /// 復元したまま読み込んでいないか
    pub(crate) pending: bool,
}

/// ⌘⇧T で開き直せる閉じたタブの数
pub(crate) const MAX_CLOSED_TABS: usize = 20;

/// タブを保存できる形にする。何も開いていないタブは None
pub(crate) fn snapshot_tab(tab: &Tab) -> Option<session::SavedTab> {
    if let Some(pending) = &tab.pending {
        return Some(session::SavedTab {
            url: pending.url.clone(),
            title: pending.title.clone(),
            workspace: tab.workspace.clone(),
            state: pending.state.clone(),
        });
    }
    let url = tab
        .web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string());
    if url.is_empty() || url == "about:blank" {
        return None;
    }
    Some(session::SavedTab {
        url,
        title: tab.web_view.page_title().map_or_default(|t| t.to_string()),
        workspace: tab.workspace.clone(),
        state: tab
            .web_view
            .interaction_state()
            .and_then(|s| s.downcast::<NSData>().ok()),
    })
}

impl WindowController {
    /// 前回のタブを復元し、`url` を新しいタブで開く。何も開いていなければホームを開く
    pub(super) fn restore_tabs(&self, saved: Option<session::SavedWindow>, url: Option<Url>) {
        // 前回のタブを復元する（表示中だったタブ以外は、表示するまで読み込まない）
        if let Some(saved) = saved {
            let active = saved.active;
            self.ivars()
                .collapsed_workspaces
                .borrow_mut()
                .extend(saved.collapsed);
            let ids: Vec<TabId> = saved
                .tabs
                .into_iter()
                .map(|tab| {
                    // 消したワークスペースのタブ（と、ワークスペースを入れる前のタブ）は最初のワークスペースに入れる
                    let workspace = self.workspace_for_new_tab(tab.workspace.as_deref());
                    let configuration = self.configuration_for(workspace.as_deref());
                    self.insert_tab(
                        workspace,
                        &configuration,
                        None,
                        Some(tab),
                        Activation::Background,
                    )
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
            self.add_tab(self.current_workspace(), Some(&url));
        }
    }

    /// 表示中のタブのワークスペース（プライベートウィンドウなら None）
    pub(crate) fn current_workspace(&self) -> Option<String> {
        if self.is_private() {
            return None;
        }
        let active = self.ivars().active_tab.get();
        let workspace = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| Some(t.id) == active)
            .and_then(|t| t.workspace.clone());
        Some(workspace.unwrap_or_else(workspace::first_id))
    }

    /// 履歴とブックマークに使うワークスペース（プライベートウィンドウは最初のワークスペース）
    pub(crate) fn library_workspace(&self) -> String {
        self.current_workspace().unwrap_or_else(workspace::first_id)
    }

    /// 新しく開くタブのワークスペース。`requested` がなくなっていれば最初のワークスペース。
    /// プライベートウィンドウなら None
    pub(crate) fn workspace_for_new_tab(&self, requested: Option<&str>) -> Option<String> {
        if self.is_private() {
            return None;
        }
        Some(
            requested
                .filter(|id| workspace::get(id).is_some())
                .map_or_else(workspace::first_id, ToOwned::to_owned),
        )
    }

    /// `web_view` のタブのワークスペース（見つからなければ表示中のタブのワークスペース）
    pub(crate) fn workspace_of(&self, web_view: &WKWebView) -> Option<String> {
        let found = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| std::ptr::eq(&raw const *t.web_view, web_view))
            .map(|t| t.workspace.clone());
        found.unwrap_or_else(|| self.current_workspace())
    }

    /// ワークスペースの Web ビューの設定（None はプライベートウィンドウの設定）
    pub(crate) fn configuration_for(
        &self,
        workspace: Option<&str>,
    ) -> Retained<WKWebViewConfiguration> {
        match workspace {
            Some(id) => workspace_configuration(self.mtm(), id),
            None => self
                .ivars()
                .configuration
                .get()
                .cloned()
                .unwrap_or_else(|| private_configuration(self.mtm())),
        }
    }

    /// タブを、サイドバーのワークスペースの並びの順にそろえる（同じワークスペースの中の順は変えない）
    pub(crate) fn sort_tabs_by_workspace(&self) {
        let order: Vec<String> = workspace::all().into_iter().map(|w| w.id).collect();
        let rank = |tab: &Tab| {
            tab.workspace
                .as_ref()
                .and_then(|id| order.iter().position(|o| o == id))
                .unwrap_or(0)
        };
        self.ivars().tabs.borrow_mut().sort_by_key(rank);
    }

    /// タブ `id` を、表示中のタブのすぐ後ろへ移す
    fn move_tab_after_active(&self, id: TabId) {
        let mut tabs = self.ivars().tabs.borrow_mut();
        let active = self.ivars().active_tab.get();
        let Some(from) = tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let tab = tabs.remove(from);
        let to = active
            .and_then(|active| tabs.iter().position(|t| t.id == active))
            .map_or(tabs.len(), |index| index + 1);
        tabs.insert(to, tab);
    }

    /// ターミナルで ⌘ クリックしたリンクなどを新しいタブで開く
    pub(crate) fn open_in_new_tab(&self, text: &str) {
        let Some(url) = noctis_core::resolve_location(text) else {
            return;
        };
        self.add_tab(self.current_workspace(), Some(&url));
    }

    /// 何も読み込まない新しいタブを前面に開く。
    pub(crate) fn open_blank_tab(&self) {
        self.add_tab(self.current_workspace(), None);
    }

    /// タブを追加して前面に出す。`url` が `None` なら何も読み込まない（ページ側から開かれたタブや新規タブ）。
    pub(crate) fn add_tab(
        &self,
        workspace: Option<String>,
        url: Option<&Url>,
    ) -> Retained<WKWebView> {
        let configuration = self.configuration_for(workspace.as_deref());
        self.insert_tab(workspace, &configuration, url, None, Activation::Foreground)
            .1
    }

    /// 表示中のタブのすぐ後ろに空のタブを追加する（リンクから開くタブ）
    /// `workspace` のタブにする。`configuration` は WebKit が渡したもの（window.open）を使うこともある
    pub(crate) fn insert_tab_after_active(
        &self,
        workspace: Option<String>,
        configuration: &WKWebViewConfiguration,
        activation: Activation,
    ) -> Retained<WKWebView> {
        let (id, web_view) =
            self.insert_tab(workspace, configuration, None, None, Activation::Background);
        self.move_tab_after_active(id);
        self.sort_tabs_by_workspace();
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
        workspace: Option<String>,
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

        let id = TabId::allocate();
        self.ivars().tabs.borrow_mut().push(Tab {
            id,
            web_view: web_view.clone(),
            favicon: None,
            pending,
            translation: crate::window::translation::Translation::default(),
            workspace,
            agent_operated: false,
        });
        self.sort_tabs_by_workspace();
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

    /// 復元したまま読み込んでいないタブを読み込む（前面には出さない）
    pub(crate) fn load_pending_tab(&self, id: TabId) {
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
    }

    /// エージェントが開くタブを、裏（表示中のタブはそのまま）に開く
    pub(crate) fn open_background_tab(&self, workspace: &str, url: &Url) -> TabId {
        let configuration = self.configuration_for(Some(workspace));
        let (id, _) = self.insert_tab(
            Some(workspace.to_owned()),
            &configuration,
            Some(url),
            None,
            Activation::Background,
        );
        save_all_sessions();
        id
    }

    /// エージェントが操作を始めた・終えたタブ。操作中は、表示中でなくても表示中のタブの下に重ね、
    /// 隠れても処理を絞られず、ページの中でフォーカスが動いてもユーザーの入力の対象を奪わないようにする
    pub(crate) fn set_agent_operating(&self, id: TabId, operating: bool) {
        let active = self.ivars().active_tab.get();
        let mut tabs = self.ivars().tabs.borrow_mut();
        let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if tab.agent_operated == operating {
            return;
        }
        tab.agent_operated = operating;
        crate::webkit::set_agent_operating(&tab.web_view, operating);
        if Some(id) != active {
            if operating {
                send_to_back(&tab.web_view);
            }
            tab.web_view.setHidden(!operating);
        }
    }

    /// エージェントに見せるタブの情報（このウィンドウのすべてのタブ）
    pub(crate) fn agent_tabs(&self) -> Vec<AgentTab> {
        let active = self.ivars().active_tab.get();
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .map(|tab| {
                let (url, title) = match &tab.pending {
                    Some(pending) => (pending.url.clone(), pending.title.clone()),
                    None => (
                        tab.web_view
                            .url()
                            .and_then(|u| u.absoluteString())
                            .map_or_default(|u| u.to_string()),
                        tab.web_view.page_title().map_or_default(|t| t.to_string()),
                    ),
                };
                AgentTab {
                    id: tab.id,
                    web_view: tab.web_view.clone(),
                    workspace: tab.workspace.clone(),
                    url,
                    title,
                    active: Some(tab.id) == active,
                    pending: tab.pending.is_some(),
                }
            })
            .collect()
    }

    pub(crate) fn activate_tab(&self, id: TabId) {
        // 検索はタブごとなので、切り替えたら閉じる
        if let Some(find_bar) = self.ivars().find_bar.get() {
            find_bar.view.setHidden(true);
        }
        self.hide_suggestions();
        // リンクの URL は前のタブのものなので隠す
        self.show_link_status(None);
        // 復元したまま読み込んでいないタブなら、ここで読み込む
        self.load_pending_tab(id);
        let mut active = None;
        for tab in self.ivars().tabs.borrow().iter() {
            let is_active = tab.id == id;
            // エージェントが操作中のタブは、隠すと処理を絞られるので、表示中のタブの下に重ねておく
            tab.web_view.setHidden(!is_active && !tab.agent_operated);
            if is_active {
                active = Some(tab.web_view.clone());
            } else if tab.agent_operated {
                send_to_back(&tab.web_view);
            }
        }
        let Some(web_view) = active else { return };
        self.ivars().active_tab.set(Some(id));
        // たたんだワークスペースのタブに切り替えたら（⌘1 など）、そのワークスペースを開く
        let workspace = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.workspace.clone());
        if let Some(workspace) = workspace {
            self.ivars()
                .collapsed_workspaces
                .borrow_mut()
                .remove(&workspace);
        }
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
        let title = web_view
            .page_title()
            .map(|t| t.to_string())
            .filter(|t| !t.is_empty());
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(title.as_deref().unwrap_or("noctis")));
        }
        if let Some(address_bar) = self.ivars().address_bar.get()
            && (address_text == AddressText::Replace || address_bar.currentEditor().is_none())
        {
            let url = web_view
                .url()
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
        let url = web_view.url()?.absoluteString()?.to_string();
        let title = web_view.page_title().map_or_default(|t| t.to_string());
        Some((url, title))
    }
}
