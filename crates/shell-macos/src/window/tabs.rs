// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Adding, switching, closing and reopening tabs.

use crate::cocoa::WebViewExt;
use noctis_core::tabs::{self, Neighbor};
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSAppearanceCustomization, NSAutoresizingMaskOptions, NSView};
use objc2_foundation::{
    NSData, NSError, NSKeyValueObservingOptions, NSObjectNSKeyValueObserverRegistration, NSString,
};
use objc2_web_kit::WKNavigation;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use url::Url;

use crate::app::save_all_sessions;
use crate::space::{DataScope, ProfileId, Scope, SpaceId, data_scope};
use crate::webkit::{load, private_configuration, show_error_page, space_configuration};
use crate::window::page_web_view::PageWebView;
use crate::window::{OBSERVED_KEYS, Tab, TabId, WindowController};
use crate::{notifications, session, space};

/// Why a tab is torn down, which decides what is kept of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Teardown {
    /// Closed by the user: its terminal goes to Recently Closed Terminals.
    Closed,
    /// Its space was deleted: nothing is kept.
    SpaceDeleted,
    /// Its window closed: the terminal is left to end with the window.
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

/// The tab terminal's content, only while saving at quit.
fn saved_tab_terminal(tab: &Tab) -> Option<session::SavedTerminal> {
    if !crate::terminal_restore::capturing() {
        return None;
    }
    match &tab.terminal {
        Some(view) if view.has_surface() || view.pending_restore().is_some() => {
            crate::terminal_restore::save(view)
        }
        _ => tab
            .terminal_restore
            .as_ref()
            .map(crate::terminal_restore::save_restore),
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
            terminal: tab.terminal_open,
            chat_session: tab.chat_session.clone(),
            terminal_restore: saved_tab_terminal(tab),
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
        space: tab.scope.space().cloned(),
        state: tab
            .web_view
            .interaction_state()
            .and_then(|s| s.downcast::<NSData>().ok()),
        pinned: tab.pinned,
        folder: tab.folder.clone(),
        chat: tab.chat_open,
        terminal: tab.terminal_open,
        chat_session: tab.chat_session.clone(),
        terminal_restore: saved_tab_terminal(tab),
    })
}

impl WindowController {
    pub(super) fn restore_tabs(&self, saved: Option<session::SavedWindow>, url: Option<Url>) {
        if let Some(saved) = saved {
            let active = saved.active;
            let split = saved.split;
            if let Some(ratio) = saved.split_ratio {
                self.set_split_ratio(ratio);
            }
            self.ivars()
                .collapsed_spaces
                .borrow_mut()
                .extend(saved.collapsed);
            for (space, terminal) in &saved.space_terminals {
                self.restore_space_terminal(space, crate::terminal_restore::load(terminal));
            }
            let ids: Vec<TabId> = saved
                .tabs
                .into_iter()
                .map(|tab| {
                    // Tabs of deleted spaces (or saved without a space) go to the first space.
                    let scope = self.scope_for_new_tab(tab.space.as_ref());
                    let configuration = self.configuration_for(&scope);
                    self.insert_tab(
                        scope,
                        &configuration,
                        None,
                        Some(tab),
                        Activation::Background,
                    )
                    .0
                })
                .collect();
            // Restore the Split View pair; it appears when one of its tabs becomes active.
            if let Some((left, right)) = split
                && let (Some(left), Some(right)) = (ids.get(left), ids.get(right))
            {
                self.ivars().split.set(Some((*left, *right)));
            }
            if let Some(id) = ids.get(active) {
                self.activate_tab(*id);
            }
        }
        if let Some(url) = url {
            self.add_tab(self.current_scope(), Some(&url));
        } else if self.ivars().tabs.borrow().is_empty() {
            self.add_tab(self.current_scope(), None);
        }
    }

    /// Scope of the active tab; the first space when there is none.
    pub(crate) fn current_scope(&self) -> Scope {
        if self.is_private() {
            return Scope::Private;
        }
        let active = self.ivars().active_tab.get();
        let scope = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| Some(t.id) == active)
            .map(|t| t.scope.clone());
        scope.unwrap_or_else(|| Scope::Space(space::first_id()))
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

    /// HTTPS-only: whether the user chose to open `origin` over `http` in this tab's space (in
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

    pub(crate) fn sort_tabs_by_space(&self) {
        let order: Vec<SpaceId> = space::all().into_iter().map(|w| w.id).collect();
        // Within a space: pinned, folders (in folder order), then the rest, as in the sidebar.
        let folders: std::collections::HashMap<SpaceId, Vec<String>> = order
            .iter()
            .map(|space| {
                let ids = super::tab_groups::folders(Some(space))
                    .into_iter()
                    .map(|f| f.id)
                    .collect();
                (space.clone(), ids)
            })
            .collect();
        let rank = |tab: &Tab| {
            let space = tab
                .scope
                .space()
                .and_then(|id| order.iter().position(|o| o == id))
                .unwrap_or(0);
            let group = if tab.pinned {
                0
            } else {
                tab.folder
                    .as_ref()
                    .and_then(|folder| {
                        let ids = folders.get(tab.scope.space()?)?;
                        ids.iter().position(|id| id == folder)
                    })
                    .map_or(usize::MAX, |index| index + 1)
            };
            (tab.hidden, space, group)
        };
        self.ivars().tabs.borrow_mut().sort_by_key(rank);
    }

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

    pub(crate) fn open_in_new_tab(&self, text: &str) {
        let Some(url) = noctis_core::resolve_location(text, crate::window::search_engine()) else {
            return;
        };
        self.add_tab(self.current_scope(), Some(&url));
    }

    pub(crate) fn open_blank_tab(&self) {
        self.add_tab(self.current_scope(), None);
    }

    pub(crate) fn add_tab(&self, scope: Scope, url: Option<&Url>) -> Retained<WKWebView> {
        let configuration = self.configuration_for(&scope);
        self.insert_tab(scope, &configuration, url, None, Activation::Foreground)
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
        let (id, web_view) =
            self.insert_tab(scope, configuration, None, None, Activation::Background);
        self.move_tab_after_active(id);
        self.sort_tabs_by_space();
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
        // Also restore the agent column, terminal and conversation. New tabs follow the "new tab"
        // setting (agents are unavailable in private windows).
        let terminal_restore = pending
            .as_ref()
            .and_then(|p| p.terminal_restore.as_ref())
            .map(crate::terminal_restore::load);
        let hidden = activation == Activation::Hidden;
        let (chat_open, terminal_open, chat_session) = pending.as_ref().map_or_else(
            || {
                (
                    !hidden && !self.is_private() && super::settings::new_tab_opens_agent(),
                    !hidden
                        && super::settings::new_tab_opens_terminal()
                        && super::settings::terminal_enabled(),
                    None,
                )
            },
            |p| (p.chat, p.terminal, p.chat_session.clone()),
        );
        self.ivars().tabs.borrow_mut().push(Tab {
            id,
            web_view: web_view.clone(),
            favicon: pending
                .as_ref()
                .zip(data_scope(&scope).as_ref().and_then(DataScope::profile))
                .and_then(|(p, profile)| crate::favicon_cache::icon(profile, &p.url)),
            favicon_href: None,
            pending,
            translation: crate::window::translation::Translation::default(),
            translation_follow: crate::window::translation::Follow::default(),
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
            terminal_open,
            chat_session,
            terminal: None,
            terminal_restore,
        });
        self.sort_tabs_by_space();
        self.notify_extension_tab_opened(id);
        if let Some(url) = url {
            load(&web_view, url);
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
        if !self.ivars().tabs.borrow().iter().any(|t| t.id == id) {
            return None;
        }
        self.notify_extension_tab_closing(id, false);
        let index = self.ivars().tabs.borrow().iter().position(|t| t.id == id)?;
        Some((index, self.ivars().tabs.borrow_mut().remove(index)))
    }

    /// Releases what a removed tab holds: its web view, cached translations and, unless the
    /// window closed, its terminal shell and Split View.
    pub(super) fn release_tab(&self, tab: &Tab, teardown: Teardown) {
        self.detach_web_view(&tab.web_view);
        crate::agent::translate::forget_page(tab.id.raw());
        super::favicon::forget_tab(tab.id);
        if teardown == Teardown::WindowClosed {
            return;
        }
        if let Some(view) = &tab.terminal {
            if teardown == Teardown::Closed {
                self.discard_tab_terminal(view, tab.scope.space());
            } else {
                self.drop_tab_terminal(view);
            }
        }
        self.forget_split_tab(tab.id);
    }

    /// Ends a tab terminal's shell without keeping it for reopening.
    fn drop_tab_terminal(&self, view: &crate::terminal::TerminalView) {
        view.destroy_surface();
        view.removeFromSuperview();
        let mut shown = self.ivars().terminal_view.borrow_mut();
        if shown
            .as_ref()
            .is_some_and(|s| crate::ui::is_same_object(&**s, view))
        {
            *shown = None;
        }
    }

    pub(crate) fn close_tab_by_id(&self, id: TabId) {
        let Some((index, tab)) = self.take_tab(id) else {
            return;
        };
        if let Some(saved) = snapshot_tab(&tab) {
            let mut closed = self.ivars().closed_tabs.borrow_mut();
            closed.push(super::recently_closed::ClosedTab {
                index,
                saved,
                favicon: tab.favicon.clone(),
            });
            if closed.len() > MAX_CLOSED_TABS {
                closed.remove(0);
            }
        }
        // The terminal shell exits with the tab; the conversation is kept and can be reopened from the chat list.
        self.release_tab(&tab, Teardown::Closed);

        if self.ivars().active_tab.get() == Some(id) {
            self.ivars().active_tab.set(None);
            let next = {
                let tabs = self.ivars().tabs.borrow();
                tabs.get(index)
                    .or_else(|| tabs.get(index.wrapping_sub(1)))
                    .filter(|t| !t.hidden)
                    .or_else(|| tabs.iter().rfind(|t| !t.hidden))
                    .map(|t| t.id)
            };
            if let Some(next) = next {
                self.activate_tab(next);
            }
        }
        // Closing the left Split View tab changes which tab owns the terminal and column even if the active tab doesn't change.
        self.sync_tab_panels();
        self.refresh_tab_list();
        save_all_sessions();

        if self.shown_tab_count() == 0
            && let Some(window) = self.ivars().window.get()
        {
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
        let changed = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let tab = tabs.iter_mut().find(|t| t.id == id && t.hidden);
            tab.map(|t| t.hidden = false).is_some()
        };
        if changed {
            self.sort_tabs_by_space();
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
            .and_then(|t| t.pending.take().map(|p| (t.web_view.clone(), p)));
        if let Some((web_view, pending)) = pending {
            hide_background_until_drawn(&web_view);
            match &pending.state {
                // SAFETY: Restores the saved interactionState (NSData) into a web view that has not loaded yet.
                Some(state) => unsafe { web_view.setInteractionState(Some(state)) },
                None => {
                    if let Ok(url) = Url::parse(&pending.url) {
                        load(&web_view, &url);
                    }
                }
            }
        }
    }

    /// Opens `url` without selecting it; a `hidden` tab is also left out of the sidebar.
    pub(crate) fn open_background_tab(&self, space: &SpaceId, url: &Url, hidden: bool) -> TabId {
        let scope = Scope::Space(space.clone());
        let configuration = self.configuration_for(&scope);
        let (id, _) = self.insert_tab(
            scope,
            &configuration,
            Some(url),
            None,
            if hidden {
                Activation::Hidden
            } else {
                Activation::Background
            },
        );
        save_all_sessions();
        id
    }

    /// Marks a tab as operated by the agent. While operated, it stays layered under the active tab so it
    /// isn't throttled when hidden, and focus changes in the page don't steal the user's input focus.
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
            set_tab_hidden(&tab.web_view, !operating);
        }
        drop(tabs);
        self.refresh_busy_dots();
    }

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
        if !self.ivars().tabs.borrow().iter().any(|t| t.id == id) {
            return;
        }
        self.show_hidden_tab(id);
        // Switching tabs while settings are open closes settings to show the tab.
        if self.ivars().active_tab.get() != Some(id) {
            self.close_settings();
        }
        if let Some(find_bar) = self.ivars().find_bar.get() {
            find_bar.view.setHidden(true);
        }
        self.hide_suggestions();
        self.close_peek();
        self.show_link_status(None);
        self.load_pending_tab(id);
        let partner = self.split_partner_of(id);
        if let Some(partner) = partner {
            self.load_pending_tab(partner);
        }
        let mut active = None;
        for tab in self.ivars().tabs.borrow().iter() {
            let is_active = tab.id == id;
            let shown = is_active || Some(tab.id) == partner;
            // Agent-operated tabs would be throttled if hidden, so keep them layered under the active tab.
            set_tab_hidden(&tab.web_view, !shown && !tab.agent_operated);
            if is_active {
                active = Some(tab.web_view.clone());
            } else if tab.agent_operated {
                send_to_back(&tab.web_view);
            }
        }
        let Some(web_view) = active else { return };
        // The previous tab's sleep timer starts when it stops being shown.
        let previous = self.ivars().active_tab.get();
        if let Some(previous) = previous {
            self.touch_tab(previous);
            if previous != id {
                self.picture_in_picture_on_leave(previous);
            }
        }
        self.picture_in_picture_on_return(id);
        self.ivars().active_tab.set(Some(id));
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
            self.ivars().collapsed_spaces.borrow_mut().remove(&space);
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
        if self.ivars().split.get().is_some() {
            self.layout_content();
        }
        save_all_sessions();
    }

    pub(crate) fn activate_tab_at(&self, index: usize) {
        let id = self.ivars().tabs.borrow().get(index).map(|t| t.id);
        if let Some(id) = id {
            self.activate_tab(id);
        }
    }

    pub(crate) fn activate_tab_number(&self, number: usize) {
        let count = self.shown_tab_count();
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
                .and_then(|current| {
                    let count = tabs.iter().filter(|t| !t.hidden).count();
                    tabs::neighbor_index(current, count, neighbor)
                })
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

    pub(crate) fn active_host(&self) -> Option<String> {
        let url = self.active_web_view()?.url()?.absoluteString()?.to_string();
        let url = Url::parse(&url).ok()?;
        matches!(url.scheme(), "http" | "https")
            .then(|| url.host_str().map(str::to_owned))
            .flatten()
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

    /// Shows the active tab's URL and title in the address bar and window title.
    pub(crate) fn refresh_active_tab_info(&self, address_text: AddressText) {
        self.refresh_new_tab_page();
        self.refresh_responsive_bar();
        self.refresh_blocker_button();
        self.refresh_translate_button();
        self.refresh_password_button();
        self.refresh_popup_button();
        self.refresh_store_button();
        self.refresh_extension_site_mark();
        self.refresh_approval_bar();
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let title = web_view
            .page_title()
            .map(|t| t.to_string())
            .filter(|t| !t.is_empty());
        if let Some(window) = self.ivars().window.get() {
            window.setTitle(&NSString::from_str(
                title.as_deref().unwrap_or(crate::app::APP_NAME),
            ));
        }
        if self.settings_visible() {
            self.show_settings_address();
        } else if let Some(address_bar) = self.ivars().address_bar.get()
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
        self.refresh_split_address();
    }

    pub(crate) fn show_error_page(&self, web_view: &WKWebView, error: &NSError) {
        self.remember_error_page(show_error_page(web_view, error));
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
        let url = web_view.url()?.absoluteString()?.to_string();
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

fn set_observed_rendering_progress(web_view: &WKWebView, events: usize) {
    if web_view.respondsToSelector(objc2::sel!(_setObservedRenderingProgressEvents:)) {
        // SAFETY: Private WKWebView setter taking `_WKRenderingProgressEvents` (NSUInteger); checked with respondsToSelector.
        unsafe {
            let _: () = objc2::msg_send![web_view, _setObservedRenderingProgressEvents: events];
        }
    }
}

/// A tab loading its saved page (restored at launch, woken from sleep) shows the new tab page's
/// backdrop instead of a white page until the page draws something, in the dark appearance.
fn hide_background_until_drawn(web_view: &WKWebView) {
    // SAFETY: Only reads the parent view.
    let Some(host) = (unsafe { web_view.superview() }) else {
        return;
    };
    if !crate::ui::is_dark(&web_view.effectiveAppearance()) {
        return;
    }
    let backdrop = crate::ui::chrome_backdrop(web_view.mtm());
    crate::ui::round_corners(&backdrop, super::layout::PAGE_CORNER_RADIUS);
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
    set_observed_rendering_progress(web_view, FIRST_VISUAL_LAYOUT);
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
    set_observed_rendering_progress(web_view, 0);
    // SAFETY: Only reads the parent view.
    if let Some(host) = unsafe { web_view.superview() } {
        for view in host.subviews() {
            if view.isKindOfClass(objc2_app_kit::NSVisualEffectView::class()) {
                view.removeFromSuperview();
            }
        }
    }
}
