// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pop-up blocking: windows a page opens without a click or key press (or more than a few seconds
//! after one) are not opened. The address
//! bar shows a button listing them, to open one or to always allow the site (a site permission).

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadOnly, msg_send, sel};
use objc2_app_kit::{NSMenu, NSMenuItem, NSView};
use objc2_foundation::{NSString, NSURLRequest};
use objc2_web_kit::{WKNavigationAction, WKWebView};

use super::{TabId, WindowController};
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::site_permissions::{self, Permission};

pub(super) const POPUP_BLOCKED_SYMBOL: &str = "rectangle.on.rectangle.slash";

/// Blocked pop-ups listed in the menu.
const MAX_LISTED: usize = 5;

/// Characters of a URL shown in a menu item.
const MENU_URL_LENGTH: usize = 60;

/// Pop-ups blocked on a tab's current page.
#[derive(Default)]
pub(super) struct BlockedPopups {
    /// Origin of the page that tried to open them.
    origin: String,
    /// Empty for windows opened without a URL.
    urls: Vec<String>,
    /// The page's requests for `urls`, opened as they are so that WebKit still sees the page as
    /// their initiator (cross-site requests keep SameSite=Strict cookies out).
    requests: Vec<Retained<NSURLRequest>>,
}

/// Whether WebKit counts the action as coming from a click or key press; scripts Noctis runs (such
/// as agent actions) count as one. Private API; treated as user-initiated if missing.
fn is_user_initiated(action: &WKNavigationAction) -> bool {
    if !action.respondsToSelector(sel!(_isUserInitiated)) {
        return true;
    }
    // SAFETY: The action responds to this BOOL getter, which takes no arguments.
    let initiated: Bool = unsafe { msg_send![action, _isUserInitiated] };
    initiated.as_bool()
}

impl WindowController {
    /// Whether to open the window `opener` asks for. Blocked pop-ups are recorded for the address bar
    /// unless the site's pop-ups are set to Don't Allow.
    pub(super) fn allows_popup(&self, opener: &WKWebView, action: &WKNavigationAction) -> bool {
        // Also opens windows a page opens a moment after a click or key press, once a request
        // finishes (sign-in windows).
        if is_user_initiated(action) || super::user_activity::recently_used(opener) {
            return true;
        }
        // SAFETY: sourceFrame, securityOrigin, request and URL are getters without arguments.
        let (origin, request) = unsafe {
            (
                action.sourceFrame().map(|f| f.securityOrigin()),
                action.request(),
            )
        };
        let url = request.URL();
        let origin = origin.map_or_default(|o| site_permissions::origin_key(&o));
        let decision = self
            .data_scope_of(opener)
            .as_ref()
            .and_then(crate::space::DataScope::profile)
            .and_then(|profile| site_permissions::get(profile, Permission::Popups, &origin));
        if let Some(allowed) = decision {
            return allowed;
        }
        let url = url
            .and_then(|u| u.absoluteString())
            .map_or_default(|u| u.to_string());
        if let Some(tab) = self.tab_of(opener) {
            self.with_blocked_popups(tab, |blocked| {
                let blocked = blocked.get_or_insert_with(BlockedPopups::default);
                origin.clone_into(&mut blocked.origin);
                if !blocked.urls.contains(&url) {
                    blocked.urls.push(url);
                    blocked.requests.push(request);
                }
            });
        }
        false
    }

    /// The tab for a window `opener` asks for (`createWebView`), in the opener's space and made
    /// from `configuration`; WebKit loads it.
    pub(super) fn new_tab_for_window(
        &self,
        opener: &WKWebView,
        configuration: &objc2_web_kit::WKWebViewConfiguration,
        action: &WKNavigationAction,
        activation: super::Activation,
    ) -> Retained<WKWebView> {
        let scope = self.scope_of(opener);
        let created = self.insert_tab_after_active(scope, configuration, activation);
        // SAFETY: sourceFrame and securityOrigin are getters without arguments.
        let origin = unsafe { action.sourceFrame().map(|f| f.securityOrigin()) };
        if let Some(origin) = origin {
            crate::page_url::set_opener(&created, site_permissions::origin_key(&origin));
        }
        created
    }

    /// Forgets the tab's blocked pop-ups (a new page was committed).
    pub(super) fn clear_blocked_popups(&self, tab: TabId) {
        self.with_blocked_popups(tab, |blocked| *blocked = None);
    }

    fn with_blocked_popups(&self, tab: TabId, change: impl FnOnce(&mut Option<BlockedPopups>)) {
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
        {
            change(&mut tab.blocked_popups);
        }
        self.refresh_popup_button();
    }

    /// The active tab's blocked pop-ups: the origin and the URLs.
    fn active_blocked_popups(&self) -> Option<(String, Vec<String>)> {
        let active = self.active_tab()?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == active)?
            .blocked_popups
            .as_ref()
            .map(|b| (b.origin.clone(), b.urls.clone()))
    }

    pub(crate) fn refresh_popup_button(&self) {
        let shown = self.popup_button_shown();
        self.draw_popup_button(shown);
        self.note_toolbar_drawn(|s| s.popup = shown);
    }

    pub(super) fn popup_button_shown(&self) -> bool {
        self.active_blocked_popups().is_some() && !self.settings_visible()
    }

    pub(super) fn draw_popup_button(&self, shown: bool) {
        if let Some(button) = self.ivars().popup_button.get() {
            button.setHidden(!shown);
        }
    }

    pub(super) fn show_blocked_popups(&self, sender: &NSView) {
        let Some((origin, urls)) = self.active_blocked_popups() else {
            return;
        };
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let title = menu_item(mtm, &tr!("window-popups-blocked"), None, "");
        title.setEnabled(false);
        menu.addItem(&title);
        for url in urls.iter().filter(|u| !u.is_empty()).take(MAX_LISTED) {
            let shown: String = if url.chars().count() > MENU_URL_LENGTH {
                url.chars()
                    .take(MENU_URL_LENGTH)
                    .chain(std::iter::once('…'))
                    .collect()
            } else {
                url.clone()
            };
            let item = menu_item(
                mtm,
                &tr!("window-popups-open", url = shown),
                Some(sel!(openBlockedPopup:)),
                "",
            );
            item.set_target_action(self, sel!(openBlockedPopup:));
            set_represented_object(&item, &NSString::from_str(url));
            menu.addItem(&item);
        }
        if !self.is_private() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            let site = url::Url::parse(&origin)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or(origin);
            let item = menu_item(
                mtm,
                &tr!("window-popups-always-allow", site = site),
                Some(sel!(allowPopupsOnSite:)),
                "",
            );
            item.set_target_action(self, sel!(allowPopupsOnSite:));
            menu.addItem(&item);
        }
        let bounds = sender.bounds();
        let below = objc2_foundation::NSPoint::new(
            bounds.origin.x,
            if sender.isFlipped() {
                bounds.size.height
            } else {
                0.0
            },
        );
        menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(sender));
    }

    /// Opens a blocked pop-up's URL in a new tab and removes it from the list.
    pub(super) fn open_blocked_popup(&self, sender: &NSMenuItem) {
        let Some(url) = sender
            .representedObject()
            .and_then(|o| o.downcast::<NSString>().ok())
            .map(|u| u.to_string())
        else {
            return;
        };
        let Some(active) = self.active_tab() else {
            return;
        };
        let mut request = None;
        self.with_blocked_popups(active, |blocked| {
            if let Some(list) = blocked {
                if let Some(index) = list.urls.iter().position(|u| *u == url) {
                    list.urls.remove(index);
                    request = Some(list.requests.remove(index));
                }
                if list.urls.iter().all(String::is_empty) {
                    *blocked = None;
                }
            }
        });
        let Some(request) = request else {
            return;
        };
        let scope = self.current_scope();
        let configuration = self.configuration_for(&scope);
        let (_, web_view) = self.insert_tab(
            scope,
            &configuration,
            None,
            None,
            super::Activation::Foreground,
            noctis_core::tab_layout::Placement::End,
        );
        crate::page_url::load_request_for_user(&web_view, &request);
    }

    /// Allows the active page's site to open pop-ups from now on.
    pub(super) fn allow_popups_on_site(&self, _sender: Option<&AnyObject>) {
        let profile = crate::space::data_scope(&self.current_scope())
            .as_ref()
            .and_then(crate::space::DataScope::profile)
            .cloned();
        let (Some((origin, _)), Some(profile)) = (self.active_blocked_popups(), profile) else {
            return;
        };
        site_permissions::set(&profile, Permission::Popups, &origin, true);
        if let Some(active) = self.active_tab() {
            self.clear_blocked_popups(active);
        }
    }
}
