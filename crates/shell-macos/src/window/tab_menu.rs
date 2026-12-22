// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page items at the top of a tab row's context menu: reload, duplicate, copy the URL, bookmark and
//! mute. Each item carries the tab in its tag.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{NSMenu, NSMenuItem, NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;
use objc2_web_kit::WKWebView;

use super::tabs::Activation;
use super::{TabId, WindowController};
use crate::cocoa::{TargetAction, WebViewExt, menu_item};
use crate::space::{DataScope, Scope};
use crate::webkit::{is_muted, load, set_muted};
use crate::{library, space};

impl WindowController {
    fn menu_tab_page(&self, id: TabId) -> Option<(Retained<WKWebView>, Scope)> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .map(|t| (t.web_view.clone(), t.scope.clone()))
    }

    /// The tab's URL, the saved one while it sleeps or has not loaded yet.
    fn menu_tab_url(&self, id: TabId) -> Option<String> {
        let tabs = self.ivars().tabs.borrow();
        let url = super::site_stacks::tab_url(tabs.iter().find(|t| t.id == id)?);
        (!url.is_empty()).then_some(url)
    }

    /// Adds the page items for tab `id`, followed by a separator.
    pub(super) fn add_tab_page_items(&self, menu: &NSMenu, id: TabId) {
        let mtm = self.mtm();
        let Some((web_view, scope)) = self.menu_tab_page(id) else {
            return;
        };
        let profile = space::data_scope(&scope)
            .as_ref()
            .and_then(DataScope::profile)
            .cloned();
        let url = self.menu_tab_url(id);
        let mut items: Vec<(String, Sel)> = vec![
            (tr!("window-tab-reload"), sel!(reloadTabMenuItem:)),
            (tr!("window-tab-duplicate"), sel!(duplicateTabMenuItem:)),
        ];
        if url.is_some() {
            items.push((tr!("window-tab-copy-url"), sel!(copyTabURLMenuItem:)));
        }
        if let (Some(url), Some(profile)) = (&url, &profile) {
            let title = if library::is_bookmarked(profile, url) {
                tr!("window-tab-remove-bookmark")
            } else {
                tr!("window-tab-add-bookmark")
            };
            items.push((title, sel!(bookmarkTabMenuItem:)));
        }
        let mute = if is_muted(&web_view) {
            tr!("sidebar-media-unmute")
        } else {
            tr!("sidebar-media-mute")
        };
        items.push((mute, sel!(muteTabMenuItem:)));
        for (title, action) in items {
            let item = menu_item(mtm, &title, Some(action), "");
            item.set_target_action(self, action);
            item.setTag(id.tag());
            menu.addItem(&item);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
    }

    pub(super) fn reload_tab(&self, id: TabId) {
        if let Some((web_view, _)) = self.menu_tab_page(id) {
            web_view.reload_page();
        }
    }

    /// Opens the tab's URL in a new tab right after it.
    pub(super) fn duplicate_tab(&self, id: TabId) {
        let (Some(url), Some((_, scope))) = (
            self.menu_tab_url(id).and_then(|u| url::Url::parse(&u).ok()),
            self.menu_tab_page(id),
        ) else {
            return;
        };
        self.activate_tab(id);
        let configuration = self.configuration_for(&scope);
        let web_view = self.insert_tab_after_active(scope, &configuration, Activation::Foreground);
        load(&web_view, &url);
    }

    pub(super) fn copy_tab_url(&self, id: TabId) {
        let Some(url) = self.menu_tab_url(id) else {
            return;
        };
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: Reads an AppKit-defined constant.
        pasteboard.setString_forType(&NSString::from_str(&url), unsafe { NSPasteboardTypeString });
    }

    pub(super) fn bookmark_tab(&self, id: TabId) {
        let (Some(url), Some((web_view, scope))) = (self.menu_tab_url(id), self.menu_tab_page(id))
        else {
            return;
        };
        let Some(DataScope::Profile(profile)) = space::data_scope(&scope) else {
            return;
        };
        let saved = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.pending.as_ref().map(|p| p.title.clone()));
        let title =
            saved.unwrap_or_else(|| web_view.page_title().map_or_default(|t| t.to_string()));
        library::toggle_bookmark(&profile, &url, &title);
    }

    pub(super) fn mute_tab(&self, id: TabId) {
        if let Some((web_view, _)) = self.menu_tab_page(id) {
            set_muted(&web_view, !is_muted(&web_view));
            self.refresh_tab_list();
        }
    }
}
