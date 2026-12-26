// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Adding, switching, closing and reopening tabs.

use crate::cocoa::WebViewExt;
use noctis_core::tab_layout::{self, Placement};
use noctis_core::tabs::Neighbor;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSAppearanceCustomization, NSAutoresizingMaskOptions, NSView};
use objc2_foundation::{
    NSData, NSError, NSKeyValueObservingOptions, NSObjectNSKeyValueObserverRegistration, NSString,
    NSURLRequest,
};
use objc2_web_kit::WKNavigation;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use url::Url;

use crate::app::save_all_sessions;
use crate::space::{DataScope, ProfileId, Scope, SpaceId, data_scope};
use crate::ui::tokens::radius;
use crate::webkit::{private_configuration, show_error_page, space_configuration, tab_label};
use crate::window::page_web_view::PageWebView;
use crate::window::{OBSERVED_KEYS, Tab, TabId, WindowController};
use crate::{notifications, session, space};

/// Why a tab is torn down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Teardown {
    /// Closed alone, or with its space.
    Closed,
    /// With its window, which drops the rest of its state.
    WindowClosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activation {
    Foreground,
    Background,
    /// Not selected and left out of the sidebar (see `Tab::hidden`).
    Hidden,
}

/// What to do with the address bar text when refreshing the active tab's info.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AddressText {
    /// Leave it alone while the user is editing.
    KeepWhileEditing,
    /// Always show the page URL (used on tab switch).
    Replace,
}

/// The per-tab container holding the tab's web view.
///
/// The Web Inspector sizes itself to the web view's superview, so wrapping each web view lets a
/// Split View pane keep its inspector within its half.
pub(super) fn tab_host(web_view: &WKWebView) -> Option<Retained<NSView>> {
    // SAFETY: Only reads the superview.
    unsafe { web_view.superview() }
}

/// Shows or hides the tab together with its container.
pub(super) fn set_tab_hidden(web_view: &WKWebView, hidden: bool) {
    if let Some(host) = tab_host(web_view) {
        host.setHidden(hidden);
    }
}

/// Moves the tab to the back of the page area, below the active tab, without moving the active tab.
fn send_to_back(web_view: &WKWebView) {
    if let Some(host) = tab_host(web_view)
        // SAFETY: Only reads the superview.
        && let Some(container) = unsafe { host.superview() }
    {
        container.addSubview_positioned_relativeTo(
            &host,
            objc2_app_kit::NSWindowOrderingMode::Below,
            None,
        );
    }
}

pub(crate) struct AgentTab {
    pub(crate) id: TabId,
    pub(crate) web_view: Retained<WKWebView>,
    pub(crate) scope: Scope,
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) active: bool,
    pub(crate) pending: bool,
    pub(crate) hidden: bool,
}

/// Number of closed tabs kept for ⌘⇧T.
pub(crate) const MAX_CLOSED_TABS: usize = 20;

/// The page's title, or the saved one of an unloaded tab.
pub(super) fn tab_title(tab: &Tab) -> String {
    match &tab.pending {
        Some(pending) => pending.title.clone(),
        None => tab_label(&tab.web_view),
    }
}

/// Saveable form of a tab; `None` for a tab with nothing open.
pub(crate) fn snapshot_tab(tab: &Tab) -> Option<session::SavedTab> {
    if let Some(pending) = &tab.pending {
        return Some(session::SavedTab {
            url: pending.url.clone(),
            title: pending.title.clone(),
            space: tab.scope.space().cloned(),
            state: pending.state.clone(),
            pinned: tab.pinned,
            folder: tab.folder.clone(),
            chat: tab.chat_open,
            chat_session: tab.chat_session.clone(),
            legacy_terminal: None,
        });
    }
    let committed = crate::page_url::committed(&tab.web_view);
    let loading = tab
        .web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|u| crate::https_only::display_url(u.to_string()));
    let page_title = || tab.web_view.page_title().map_or_default(|t| t.to_string());
    let (url, title, state) = match crate::page_url::save_from(
        tab.restoring.is_some(),
        committed.as_deref(),
        loading.as_deref(),
    ) {
        crate::page_url::SaveFrom::Restoring => {
            let restoring = tab.restoring.as_ref()?;
            (
                restoring.url.clone(),
                restoring.title.clone(),
                restoring.state.clone(),
            )
        }
        crate::page_url::SaveFrom::Committed => (
            committed?,
            page_title(),
            tab.web_view
                .interaction_state()
                .and_then(|s| s.downcast::<NSData>().ok()),
        ),
        crate::page_url::SaveFrom::Loading => (loading?, page_title(), None),
        crate::page_url::SaveFrom::Nothing => return None,
    };
    Some(session::SavedTab {
        url,
        title,
        space: tab.scope.space().cloned(),
        state,
        pinned: tab.pinned,
        folder: tab.folder.clone(),
        chat: tab.chat_open,
        chat_session: tab.chat_session.clone(),
        legacy_terminal: None,
    })
}

impl WindowController {
    pub(super) fn restore_tabs(&self, saved: Option<session::SavedWindow>, url: Option<Url>) {
        if let Some(saved) = saved {
            let splits = saved.splits;
            for space in &saved.collapsed {
                self.ivars().tabs.borrow_mut().set_collapsed(space, true);
            }
            self.restore_terminals(&saved.terminals, &saved.open_terminals);
            let ids: Vec<TabId> = saved
                .tabs
                .into_iter()
                .map(|mut tab| {
                    if let Some(terminal) = tab.legacy_terminal.take() {
                        crate::terminal_restore::remember_restored(&terminal, tab.space.as_ref());
                    }
                    // Tabs of deleted spaces (or saved without a space) go to the first space.
                    let scope = self.scope_for_new_tab(tab.space.as_ref());
                    let configuration = self.configuration_for(&scope);
                    self.insert_tab(
                        scope,
                        &configuration,
                        None,
                        Some(tab),
                        Activation::Background,
                        Placement::End,
                    )
                    .0
                })
                .collect();
            // A Split View pair appears when one of its tabs becomes active.
            for pair in splits {
                if let (Some(left), Some(right)) = (ids.get(pair.left), ids.get(pair.right))
                    && self.can_pair(*left, *right)
                {
                    self.ivars().splits.borrow_mut().join(*left, *right);
                    self.set_split_ratio(*left, pair.ratio);
                }
            }
            let current = Scope::Space(
                saved
                    .current
                    .filter(|space| space::get(space).is_some())
                    .unwrap_or_else(space::first_id),
            );
            let mut active = None;
            for id in saved.selected.iter().filter_map(|index| ids.get(*index)) {
                let mut tabs = self.ivars().tabs.borrow_mut();
                if tabs.find(*id).is_some_and(|t| t.scope == current) {
                    active = Some(*id);
                } else {
                    tabs.select_in_space(*id);
                }
            }
            let recent: Vec<Scope> = saved
                .recent
                .iter()
                .filter(|space| space::get(space).is_some())
                .map(|space| Scope::Space(space.clone()))
                .collect();
            let mut tabs = self.ivars().tabs.borrow_mut();
            tabs.restore_recent(&recent);
            tabs.set_current(&current);
            drop(tabs);
            if let Some(id) = active {
                self.activate_tab(id);
            }
        }
        if let Some(url) = url {
            self.add_tab(self.current_scope(), Some(&url));
        } else if self.active_tab().is_none() {
            self.open_space_page();
        }
    }

    /// The current space's selected tab.
    pub(crate) fn active_tab(&self) -> Option<TabId> {
        self.ivars().tabs.borrow().active()
    }

    /// The window's current space; the first space before one is chosen.
    pub(crate) fn current_scope(&self) -> Scope {
        if self.is_private() {
            return Scope::Private;
        }
        let current = self.ivars().tabs.borrow().layout().current().cloned();
        current.unwrap_or_else(|| Scope::Space(space::first_id()))
    }

    /// Space of the active tab; `None` in private windows.
    pub(crate) fn current_space(&self) -> Option<SpaceId> {
        self.current_scope().space().cloned()
    }

    /// Space whose history and bookmarks the window's lists show (the first space in private
    /// windows).
    pub(crate) fn library_space(&self) -> SpaceId {
        self.current_space().unwrap_or_else(space::first_id)
    }

    /// Profile whose history and bookmarks the window shows.
    pub(crate) fn library_profile(&self) -> Option<ProfileId> {
        space::profile_of(&self.library_space())
    }

    /// Scope for a new tab: `requested`, or the first space if it no longer exists.
    pub(crate) fn scope_for_new_tab(&self, requested: Option<&SpaceId>) -> Scope {
        if self.is_private() {
            return Scope::Private;
        }
        Scope::Space(
            requested
                .filter(|id| space::get(id).is_some())
                .map_or_else(space::first_id, Clone::clone),
        )
    }

    /// Space of `web_view`'s tab, falling back to the active tab's space.
    pub(crate) fn is_agent_operated(&self, web_view: &WKWebView) -> bool {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .any(|t| std::ptr::eq(&raw const *t.web_view, web_view) && t.agent_operated)
    }

    /// HTTPS-only: whether the user chose to open `origin` over `http` in this tab's profile (in
    /// this window, for private windows).
    pub(crate) fn is_http_allowed(&self, web_view: &WKWebView, origin: &str) -> bool {
        if self.is_private() {
            return self
                .ivars()
                .http_allowed
                .borrow()
                .iter()
                .any(|o| o == origin);
        }
        self.data_scope_of(web_view)
            .as_ref()
            .and_then(DataScope::profile)
            .is_some_and(|profile| {
                crate::site_permissions::get(
                    profile,
                    crate::site_permissions::Permission::InsecureHttp,
                    origin,
                ) == Some(true)
            })
    }

    pub(crate) fn allow_http(&self, web_view: &WKWebView, origin: &str) {
        if self.is_private() {
            self.ivars()
                .http_allowed
                .borrow_mut()
                .push(origin.to_owned());
        } else if let Some(DataScope::Profile(profile)) = self.data_scope_of(web_view) {
            let permission = crate::site_permissions::Permission::InsecureHttp;
            crate::site_permissions::set(&profile, permission, origin, true);
            crate::site_permissions::touch(&profile, origin);
        }
    }

    /// Scope of `web_view`'s tab, falling back to the active tab's.
    pub(crate) fn scope_of(&self, web_view: &WKWebView) -> Scope {
        let found = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| std::ptr::eq(&raw const *t.web_view, web_view))
            .map(|t| t.scope.clone());
        found.unwrap_or_else(|| self.current_scope())
    }

    /// Space of `web_view`'s tab; `None` in private windows.
    pub(crate) fn space_of(&self, web_view: &WKWebView) -> Option<SpaceId> {
        self.scope_of(web_view).space().cloned()
    }

    /// Whose site data a download from `web_view` uses: its profile's, or its own store in
    /// private windows and tabs of deleted spaces.
    pub(crate) fn download_scope(&self, web_view: &WKWebView) -> crate::downloads::DownloadScope {
        match self.data_scope_of(web_view) {
            Some(DataScope::Profile(profile)) if !self.is_private() => {
                crate::downloads::DownloadScope::Profile(profile)
            }
            _ => {
                // SAFETY: Reads the configuration and data store of a web view on the main thread.
                let store = unsafe { web_view.configuration().websiteDataStore() };
                crate::downloads::DownloadScope::Store(objc2::rc::Weak::from_retained(&store))
            }
        }
    }

    /// Whose site data, history and permissions `web_view`'s tab uses.
    /// `None` once the tab's space is deleted.
    pub(crate) fn data_scope_of(&self, web_view: &WKWebView) -> Option<DataScope> {
        data_scope(&self.scope_of(web_view))
    }

    pub(crate) fn configuration_for(&self, scope: &Scope) -> Retained<WKWebViewConfiguration> {
        let private = || {
            self.ivars()
                .configuration
                .get()
                .cloned()
                .unwrap_or_else(|| private_configuration(self.mtm()))
        };
        match scope {
            // A deleted space's tab gets a fresh non-persistent store rather than another
            // profile's.
            Scope::Space(id) => space_configuration(self.mtm(), id).unwrap_or_else(private),
            Scope::Private => private(),
        }
    }

    /// Follows changes to the order of spaces and folders.
    pub(crate) fn sync_spaces(&self) {
        self.ivars().tabs.borrow_mut().sync_spaces();
    }

    pub(crate) fn open_in_new_tab(&self, text: &str) {
        let Some(url) = noctis_core::resolve_location(text, crate::window::search_engine()) else {
            return;
        };
        self.add_tab(self.current_scope(), Some(&url));
    }

    /// Opens in a new tab what a page asked for (a window or redirect from the link preview, a
    /// download's address): only web addresses, never Noctis's pages, files or a search.
    /// A GET request loads as it is, so that the page stays its initiator; anything else opens
    /// its address with a new GET request. Returns whether a tab opened.
    pub(crate) fn open_from_page(&self, request: &NSURLRequest) -> bool {
        let Some(url) = request.URL() else {
            return false;
        };
        if url
            .absoluteString()
            .and_then(|u| url_a_page_may_open(&u.to_string()))
            .is_none()
        {
            return false;
        }
        let web_view = self.add_tab(self.current_scope(), None);
        if crate::page_url::is_plain_get(request) {
            crate::page_url::load_request_for_user(&web_view, request);
        } else {
            crate::page_url::load_for_user(&web_view, &url);
        }
        true
    }

    pub(crate) fn open_blank_tab(&self) {
        self.add_tab(self.current_scope(), None);
    }

    pub(crate) fn add_tab(&self, scope: Scope, url: Option<&Url>) -> Retained<WKWebView> {
        let configuration = self.configuration_for(&scope);
        self.insert_tab(
            scope,
            &configuration,
            url,
            None,
            Activation::Foreground,
            Placement::End,
        )
        .1
    }

    /// Adds an empty tab in `scope` right after the active tab (for links). `configuration` may be
    /// the one WebKit passed for window.open.
    pub(crate) fn insert_tab_after_active(
        &self,
        scope: Scope,
        configuration: &WKWebViewConfiguration,
        activation: Activation,
    ) -> Retained<WKWebView> {
        let placement = self.active_tab().map_or(Placement::End, Placement::After);
        let (id, web_view) = self.insert_tab(
            scope,
            configuration,
            None,
            None,
            Activation::Background,
            placement,
        );
        match activation {
            Activation::Foreground => self.activate_tab(id),
            Activation::Background | Activation::Hidden => {
                self.refresh_tab_list();
                save_all_sessions();
            }
        }
        web_view
    }

    pub(crate) fn insert_tab(
        &self,
        scope: Scope,
        configuration: &WKWebViewConfiguration,
        url: Option<&Url>,
        pending: Option<session::SavedTab>,
        activation: Activation,
        placement: Placement<TabId>,
    ) -> (TabId, Retained<WKWebView>) {
        let mtm = self.mtm();
        let container = self.ivars().container.get().expect("window is open");
        let web_view = PageWebView::make(mtm, container.bounds(), configuration);
        web_view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        // SAFETY: Delegates are weak and removed in detach_web_view on close; KVO with the same observer and key is removed there too.
        unsafe {
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(self)));
            web_view.setAllowsBackForwardNavigationGestures(true);
            crate::swipe::observe_rendering_progress(&web_view, 0);
            web_view.setAllowsMagnification(true);
            // Allow inspection via showWebInspector and remote Web Inspector.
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
        crate::content_blocker::install(&web_view, data_scope(&scope).as_ref());
        let host = NSView::initWithFrame(NSView::alloc(mtm), container.bounds());
        host.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        host.setHidden(true);
        let slot = super::inspector_slot::InspectorSlot::new(mtm, host.bounds());
        host.addSubview(&slot);
        crate::webkit::set_inspector_attachment_view(&web_view, &slot);
        host.addSubview(&web_view);
        container.addSubview(&host);

        let id = TabId::allocate();
        let pinned = pending.as_ref().is_some_and(|p| p.pinned);
        let folder = pending.as_ref().and_then(|p| p.folder.clone());
        // Also restore the agent column and conversation. New tabs follow the "new tab" setting
        // (agents are unavailable in private windows).
        let hidden = activation == Activation::Hidden;
        let (chat_open, chat_session) = pending.as_ref().map_or_else(
            || {
                (
                    !hidden
                        && !self.is_private()
                        && super::settings::new_tab_opens_agent_in(scope.space()),
                    None,
                )
            },
            |p| (p.chat, p.chat_session.clone()),
        );
        let tab = Tab {
            id,
            web_view: web_view.clone(),
            favicon: pending
                .as_ref()
                .zip(data_scope(&scope).as_ref().and_then(DataScope::profile))
                .and_then(|(p, profile)| crate::favicon_cache::icon(profile, &p.url)),
            favicon_href: None,
            pending,
            restoring: None,
            translation: crate::window::translation::Translation::default(),
            translation_follow: crate::window::translation::Follow::default(),
            language_check: crate::window::page_language::Check::default(),
            ad_record: crate::window::ad_blocks::Record::default(),
            scope,
            agent_operated: false,
            hidden,
            responsive: None,
            pinned,
            folder,
            last_active: std::time::Instant::now(),
            has_password_field: false,
            blocked_popups: None,
            chat_open,
            chat_session,
        };
        self.ivars().tabs.borrow_mut().add(tab, placement);
        self.notify_extension_tab_opened(id);
        if let Some(url) = url {
            crate::webkit::load_for_user(&web_view, url);
        }
        match activation {
            Activation::Foreground => self.activate_tab(id),
            Activation::Background | Activation::Hidden => self.refresh_tab_list(),
        }
        (id, web_view)
    }

    /// Tells extensions tab `id` closes and removes it from the list; pass the tab to
    /// `release_tab` afterwards.
    pub(super) fn take_tab(&self, id: TabId) -> Option<(usize, Tab)> {
        self.ivars().tabs.borrow().find(id)?;
        self.notify_extension_tab_closing(id, false);
        self.ivars().tabs.borrow_mut().take(id)
    }

    /// Releases what a removed tab holds: its web view, cached translations and, unless the
    /// window closed, its terminal shell and Split View.
    pub(super) fn release_tab(&self, tab: &Tab, teardown: Teardown) {
        self.detach_web_view(&tab.web_view);
        self.cancel_swift_tab_drag(super::sidebar_swift::tab_key(tab.id));
        crate::agent::translate::forget_page(tab.id.raw());
        super::favicon::forget_tab(tab.id);
        if teardown == Teardown::WindowClosed {
            return;
        }
        self.forget_split_tab(tab.id);
    }

    pub(crate) fn close_tab_by_id(&self, id: TabId) {
        let index_in_space = {
            let tabs = self.ivars().tabs.borrow();
            let scope = tabs.find(id).map(|t| t.scope.clone());
            scope.and_then(|scope| tabs.layout().tabs_in(&scope).iter().position(|t| *t == id))
        };
        let Some((index, tab)) = self.take_tab(id) else {
            return;
        };
        if let Some(saved) = snapshot_tab(&tab) {
            let mut closed = self.ivars().closed_tabs.borrow_mut();
            closed.push(super::recently_closed::ClosedTab {
                id: super::recently_closed::next_id(),
                index,
                saved,
                favicon: tab.favicon.clone(),
                closed_at: objc2_foundation::NSDate::now(),
            });
            if closed.len() > MAX_CLOSED_TABS {
                closed.remove(0);
            }
        }
        // The terminal shell exits with the tab; the conversation is kept and can be reopened from the chat list.
        self.release_tab(&tab, Teardown::Closed);

        // The space stays current: its next tab, else a new tab page if the window keeps tabs.
        if self.active_tab().is_none() {
            let next = self
                .ivars()
                .tabs
                .borrow()
                .layout()
                .successor_in(&self.current_scope(), index_in_space.unwrap_or(0));
            if let Some(next) = next {
                self.activate_tab(next);
            } else if self.shown_tab_count() > 0 {
                self.open_space_page();
            }
        }
        // Closing the left Split View tab changes which tab owns the terminal and column even if the active tab doesn't change.
        self.sync_tab_panels();
        self.refresh_tab_list();
        // Lists the tab among the recently closed ones if a new tab page is shown.
        self.refresh_new_tab_page();
        save_all_sessions();

        self.close_if_no_tabs();
    }

    /// Closes the window if no tab is listed. AppKit refuses while a sheet is on it, so it is
    /// then closed once the last sheet ends.
    pub(crate) fn close_if_no_tabs(&self) {
        self.ivars().close_after_sheet.set(false);
        if self.shown_tab_count() > 0 {
            return;
        }
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if window.attachedSheet().is_some() {
            self.ivars().close_after_sheet.set(true);
        } else {
            window.performClose(None);
        }
    }

    /// Tabs listed in the sidebar; hidden tabs come after them.
    pub(crate) fn shown_tab_count(&self) -> usize {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| !t.hidden)
            .count()
    }

    pub(crate) fn is_tab_hidden(&self, id: TabId) -> bool {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .any(|t| t.id == id && t.hidden)
    }

    pub(crate) fn hidden_tab_count(&self) -> usize {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| t.hidden)
            .count()
    }

    /// Hidden tabs, as ID, title and URL.
    pub(crate) fn hidden_tabs(&self) -> Vec<(TabId, String, String)> {
        self.agent_tabs()
            .into_iter()
            .filter(|t| t.hidden)
            .map(|t| (t.id, t.title, t.url))
            .collect()
    }

    /// Moves a hidden tab into the sidebar; activating the tab does this too.
    fn show_hidden_tab(&self, id: TabId) {
        let changed = self.ivars().tabs.borrow_mut().show(id);
        if changed {
            self.refresh_tab_list();
            save_all_sessions();
        }
    }

    pub(crate) fn load_pending_tab(&self, id: TabId) {
        let pending = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
            .and_then(|t| {
                let pending = t.pending.take()?;
                t.restoring = Some(super::Restoring {
                    url: pending.url.clone(),
                    title: pending.title.clone(),
                    state: pending.state.clone(),
                });
                Some((t.web_view.clone(), pending))
            });
        if let Some((web_view, pending)) = pending {
            hide_background_until_drawn(&web_view);
            match &pending.state {
                Some(state) => {
                    crate::page_url::restoring(&web_view, &pending.url);
                    super::downloads_page::expect_app_load(&web_view, &pending.url);
                    // SAFETY: Restores the saved interactionState (NSData) into a web view that has not loaded yet.
                    unsafe { web_view.setInteractionState(Some(state)) };
                }
                None => {
                    if let Some(url) =
                        objc2_foundation::NSURL::URLWithString(&NSString::from_str(&pending.url))
                    {
                        crate::page_url::load_restored(&web_view, &url);
                    }
                }
            }
        }
    }

    /// Opens `url` without selecting it; a `hidden` tab is also left out of the sidebar.
    /// Adds an empty tab for an agent, which loads the page itself.
    pub(crate) fn open_background_tab(
        &self,
        space: &SpaceId,
        hidden: bool,
    ) -> (TabId, Retained<WKWebView>) {
        let scope = Scope::Space(space.clone());
        let configuration = self.configuration_for(&scope);
        // An agent's load, not shown before it commits.
        let (id, web_view) = self.insert_tab(
            scope,
            &configuration,
            None,
            None,
            if hidden {
                Activation::Hidden
            } else {
                Activation::Background
            },
            Placement::End,
        );
        (id, web_view)
    }

    /// Marks a tab as operated by the agent. While operated, it stays layered under the active tab so it
    /// isn't throttled when hidden, and focus changes in the page don't steal the user's input focus.
    pub(crate) fn set_agent_operating(&self, id: TabId, operating: bool) {
        let active = self.active_tab();
        let web_view = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            if tab.agent_operated == operating {
                return;
            }
            tab.agent_operated = operating;
            tab.web_view.clone()
        };
        crate::webkit::set_agent_operating(&web_view, operating);
        if Some(id) != active {
            if operating {
                send_to_back(&web_view);
            }
            set_tab_hidden(&web_view, !operating);
        }
        self.refresh_busy_dots();
    }

    pub(crate) fn agent_tabs(&self) -> Vec<AgentTab> {
        let active = self.active_tab();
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
                            .map_or_default(|u| crate::https_only::display_url(u.to_string())),
                        tab.web_view.page_title().map_or_default(|t| t.to_string()),
                    ),
                };
                AgentTab {
                    id: tab.id,
                    web_view: tab.web_view.clone(),
                    scope: tab.scope.clone(),
                    url,
                    title,
                    active: Some(tab.id) == active,
                    pending: tab.pending.is_some(),
                    hidden: tab.hidden,
                }
            })
            .collect()
    }

    pub(crate) fn activate_tab(&self, id: TabId) {
        // A tab closed meanwhile (e.g. while ⌃⇥ was held) must not hide every page.
        if self.ivars().tabs.borrow().find(id).is_none() {
            return;
        }
        self.show_hidden_tab(id);
        let old_scope = self.current_scope();
        // Switching tabs while settings are open closes settings to show the tab.
        if self.active_tab() != Some(id) {
            self.close_settings();
        }
        self.set_find_bar_open(false);
        self.hide_suggestions();
        self.close_peek();
        self.show_link_status(None);
        self.load_pending_tab(id);
        let partner = self.split_partner_of(id);
        if let Some(partner) = partner {
            self.load_pending_tab(partner);
        }
        let tabs: Vec<_> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .map(|tab| (tab.id, tab.web_view.clone(), tab.agent_operated))
            .collect();
        let mut active = None;
        for (tab, web_view, agent_operated) in tabs {
            let is_active = tab == id;
            let shown = is_active || Some(tab) == partner;
            // Agent-operated tabs would be throttled if hidden, so keep them layered under the active tab.
            set_tab_hidden(&web_view, !shown && !agent_operated);
            if is_active {
                active = Some(web_view);
            } else if agent_operated {
                send_to_back(&web_view);
            }
        }
        let Some(web_view) = active else { return };
        // The previous tab's sleep timer starts when it stops being shown.
        let previous = self.active_tab();
        if let Some(previous) = previous {
            self.touch_tab(previous);
            if previous != id {
                self.picture_in_picture_on_leave(previous);
            }
        }
        self.picture_in_picture_on_return(id);
        self.ivars().tabs.borrow_mut().select(id);
        if self.current_scope() != old_scope {
            self.left_space(&old_scope);
        }
        self.touch_tab(id);
        self.notify_extension_tab_activated(id, previous);
        self.refresh_extension_buttons();
        let space = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.scope.space().cloned());
        if let Some(space) = space {
            self.ivars().tabs.borrow_mut().set_collapsed(&space, false);
        }
        // Expand a collapsed folder or Split View group containing the tab, except on the first
        // activation after restore, which keeps the saved collapse state.
        if previous.is_some() {
            self.reveal_tab_group(id);
        }
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&web_view));
        }
        self.sync_tab_panels();
        self.refresh_tab_list();
        self.refresh_active_tab_info(AddressText::Replace);
        if !self.ivars().splits.borrow().all().is_empty() {
            self.layout_content();
        }
        self.present_held_dialogs();
        save_all_sessions();
    }

    pub(crate) fn activate_tab_number(&self, number: usize) {
        if let Some(id) = tab_layout::numbered(&self.visible_tabs(), number) {
            self.activate_tab(id);
        }
    }

    pub(crate) fn activate_neighbor_tab(&self, neighbor: Neighbor) {
        let id = self
            .active_tab()
            .and_then(|active| tab_layout::neighbor(&self.visible_tabs(), active, neighbor));
        if let Some(id) = id {
            self.activate_tab(id);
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

    pub(crate) fn active_host(&self) -> Option<String> {
        let url = self.active_web_view()?.url()?.absoluteString()?.to_string();
        let url = Url::parse(&crate::https_only::display_url(url)).ok()?;
        matches!(url.scheme(), "http" | "https")
            .then(|| url.host_str().map(str::to_owned))
            .flatten()
    }

    pub(crate) fn active_web_view(&self) -> Option<Retained<WKWebView>> {
        let active = self.active_tab()?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == active)
            .map(|t| t.web_view.clone())
    }

    /// Shows the active tab's URL and title in the address bar and window title.
    pub(crate) fn refresh_active_tab_info(&self, address_text: AddressText) {
        self.refresh_new_tab_page();
        self.refresh_responsive_bar();
        if let Some(tab) = self.active_tab() {
            self.check_page_language(tab);
        }
        self.refresh_extension_buttons();
        self.refresh_approval_bar();
        let Some(web_view) = self.active_web_view() else {
            // The parts that don't need a page.
            self.refresh_blocker_button();
            self.refresh_translate_button();
            self.refresh_password_button();
            self.refresh_popup_button();
            self.refresh_store_button();
            self.refresh_window_title();
            return;
        };
        if let Some(snapshot) = self.toolbar_snapshot() {
            self.draw_toolbar(self.ivars().snapshots.next(), snapshot);
        }
        if self.settings_visible() {
            self.show_settings_address();
        } else if address_text == AddressText::Replace {
            self.set_address_text(&web_view);
        } else {
            self.show_page_address();
        }
        self.refresh_split_address();
    }

    /// Shows the active page's address in the address bar unless it is being edited (editing
    /// ended without loading puts the page's address back).
    pub(crate) fn show_page_address(&self) {
        if self.settings_visible()
            || self
                .ivars()
                .address_bar
                .get()
                .is_none_or(|bar| bar.currentEditor().is_some())
        {
            return;
        }
        if let Some(web_view) = self.active_web_view() {
            self.set_address_text(&web_view);
        }
    }

    fn set_address_text(&self, web_view: &WKWebView) {
        let Some(address_bar) = self.ivars().address_bar.get() else {
            return;
        };
        let url = crate::page_url::address(web_view);
        address_bar.setStringValue(&NSString::from_str(&crate::ui::display_text(&url)));
    }

    pub(crate) fn show_error_page(&self, web_view: &WKWebView, error: &NSError) {
        let navigation = show_error_page(web_view, error);
        crate::security::warning_page_loading(web_view, navigation.as_deref());
        self.remember_error_page(navigation);
    }

    /// Remembers an error page navigation so it is not recorded in history when it finishes.
    pub(crate) fn remember_error_page(&self, navigation: Option<Retained<WKNavigation>>) {
        if let Some(navigation) = navigation {
            let mut pages = self.ivars().error_pages.borrow_mut();
            // Bound the set in case navigations never finish.
            if pages.len() >= 16 {
                pages.remove(0);
            }
            pages.push(navigation);
        }
    }

    pub(crate) fn current_page(&self) -> Option<(String, String)> {
        let web_view = self.active_web_view()?;
        let url = crate::https_only::display_url(web_view.url()?.absoluteString()?.to_string());
        let title = web_view.page_title().map_or_default(|t| t.to_string());
        Some((url, title))
    }
}

/// `_WKRenderingProgressEventFirstVisuallyNonEmptyLayout`.
const FIRST_VISUAL_LAYOUT: usize = 1 << 1;

fn set_draws_background(web_view: &WKWebView, draws: bool) {
    // SAFETY: Sets the drawsBackground key, which WKWebView accepts, to an NSNumber.
    unsafe {
        let _: () = objc2::msg_send![web_view, setValue: &*objc2_foundation::NSNumber::new_bool(draws), forKey: &*objc2_foundation::NSString::from_str("drawsBackground")];
    }
}

/// A tab loading its saved page (restored at launch, woken from sleep) or leaving the new tab page
/// shows that page's backdrop instead of a white page until its page draws something, in the
/// dark appearance.
pub(super) fn hide_background_until_drawn(web_view: &WKWebView) {
    // SAFETY: Only reads the parent view.
    let Some(host) = (unsafe { web_view.superview() }) else {
        return;
    };
    if !crate::ui::is_dark(&web_view.effectiveAppearance()) {
        return;
    }
    let backdrop = crate::ui::chrome_backdrop(web_view.mtm());
    crate::ui::round_corners(&backdrop, radius::PANEL);
    let active = web_view
        .window()
        .is_some_and(|w| w.isKeyWindow() || w.isMainWindow());
    crate::ui::set_new_tab_page_backdrop_active(&backdrop, active);
    backdrop.setFrame(host.bounds());
    backdrop.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    host.addSubview_positioned_relativeTo(
        &backdrop,
        objc2_app_kit::NSWindowOrderingMode::Below,
        Some(web_view),
    );
    set_draws_background(web_view, false);
    crate::swipe::observe_rendering_progress(web_view, FIRST_VISUAL_LAYOUT);
}

/// Undoes `hide_background_until_drawn` once the page has drawn, finished or failed.
pub(crate) fn restore_background(web_view: &WKWebView) {
    // SAFETY: Reads the drawsBackground key, which WKWebView answers with an NSNumber.
    let draws: Option<Retained<objc2_foundation::NSNumber>> = unsafe {
        objc2::msg_send![web_view, valueForKey: &*objc2_foundation::NSString::from_str("drawsBackground")]
    };
    if draws.is_none_or(|d| d.as_bool()) {
        return;
    }
    set_draws_background(web_view, true);
    crate::swipe::observe_rendering_progress(web_view, 0);
    // SAFETY: Only reads the parent view.
    if let Some(host) = unsafe { web_view.superview() } {
        for view in host.subviews() {
            if view.isKindOfClass(objc2_app_kit::NSVisualEffectView::class()) {
                view.removeFromSuperview();
            }
        }
    }
}

/// `text` as an address a page may have opened in a tab: http and https only.
pub(crate) fn url_a_page_may_open(text: &str) -> Option<Url> {
    Url::parse(text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(test)]
mod page_url_tests {
    use super::url_a_page_may_open;

    #[test]
    fn pages_open_only_web_addresses() {
        assert!(url_a_page_may_open("https://example.com/a").is_some());
        assert!(url_a_page_may_open("HTTP://example.com/").is_some());
        for text in [
            "noctis://downloads",
            "file:///etc/passwd",
            "mailto:a@example.com",
            "com.example.app:/callback?code=1",
            "javascript:alert(1)",
            "about:blank",
            "example.com",
            "search words",
        ] {
            assert!(url_a_page_may_open(text).is_none(), "{text}");
        }
    }
}
