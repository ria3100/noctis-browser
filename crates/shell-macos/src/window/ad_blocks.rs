// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Whether ad blocking blocked an ad on a tab's page, which shows the shield in the address bar.
//!
//! WebKit reports each load a rule list blocked (a private navigation delegate method, with the
//! list's identifier and the load's URL). Only ads count: EasyList and AdGuard Japanese are ad
//! lists, EasyPrivacy tracks and EasyList Cookie hides banners, and the built-in list is told
//! apart by the blocked host. A new main-frame page starts with nothing blocked, except a page
//! reached by back or forward, which WebKit may restore without loading anything again: it starts
//! with what was blocked when it was shown last.

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, sel};
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::{WKBackForwardListItem, WKWebView};

use super::{TabId, WindowController};

/// History items whose result is remembered per tab, the oldest dropped first.
const REMEMBERED_ITEMS: usize = 50;

/// Filter lists by storage name (`content_filters`), as identified to WebKit.
const AD_FILTER_LISTS: [&str; 2] = ["noctis-filter.easylist", "noctis-filter.japanese"];

/// A tab's record.
#[derive(Default)]
pub(crate) struct Record {
    /// An ad was blocked on the page shown now.
    blocked: bool,
    /// The main-frame navigation under way goes back or forward.
    back_forward: bool,
    /// What was blocked on pages of the tab's history.
    items: Vec<(Weak<WKBackForwardListItem>, bool)>,
}

impl Record {
    fn remembered(&self, item: &WKBackForwardListItem) -> Option<bool> {
        self.items.iter().find_map(|(weak, blocked)| {
            weak.load()
                .filter(|kept| std::ptr::eq(&raw const **kept, item))
                .map(|_| *blocked)
        })
    }

    fn remember(&mut self, item: &WKBackForwardListItem, blocked: bool) {
        self.items.retain(|(weak, _)| {
            weak.load()
                .is_some_and(|kept| !std::ptr::eq(&raw const *kept, item))
        });
        if self.items.len() >= REMEMBERED_ITEMS {
            self.items.remove(0);
        }
        self.items.push((Weak::from(item), blocked));
    }
}

/// Whether a load blocked by list `identifier` at `host` was an ad.
fn is_ad(identifier: &str, host: Option<&str>) -> bool {
    if AD_FILTER_LISTS.contains(&identifier) {
        return true;
    }
    crate::content_blocker::is_builtin_list(identifier)
        && host.is_some_and(crate::content_blocker::is_ad_host)
}

/// Whether WebKit's action object says the load was blocked; false when it can't tell.
fn blocked_load(action: &AnyObject) -> bool {
    if !action.class().responds_to(sel!(blockedLoad)) {
        return false;
    }
    // SAFETY: `_WKContentRuleListAction` answers `blockedLoad` with a BOOL, checked above.
    unsafe { objc2::msg_send![action, blockedLoad] }
}

fn current_item(web_view: &WKWebView) -> Option<Retained<WKBackForwardListItem>> {
    // SAFETY: Reads the web view's history; both getters take no arguments.
    unsafe { web_view.backForwardList().currentItem() }
}

impl WindowController {
    fn with_ad_record<R>(&self, tab: TabId, f: impl FnOnce(&mut Record) -> R) -> Option<R> {
        self.ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == tab)
            .map(|t| f(&mut t.ad_record))
    }

    pub(crate) fn active_page_blocked_ads(&self) -> bool {
        self.active_tab()
            .and_then(|tab| self.with_ad_record(tab, |record| record.blocked))
            .unwrap_or(false)
    }

    /// Notes whether the main-frame navigation about to start goes back or forward.
    pub(super) fn ad_navigation_started(&self, tab: TabId, back_forward: bool) {
        self.with_ad_record(tab, |record| record.back_forward = back_forward);
    }

    /// A new main-frame page committed: nothing is blocked on it yet, unless it was reached by back
    /// or forward and something was blocked when it was shown last.
    pub(super) fn ad_page_committed(&self, tab: TabId, web_view: &WKWebView) {
        let item = current_item(web_view);
        let changed = self.with_ad_record(tab, |record| {
            let before = record.blocked;
            let restored = item
                .as_deref()
                .filter(|_| record.back_forward)
                .and_then(|item| record.remembered(item));
            record.blocked = restored.unwrap_or(false);
            record.back_forward = false;
            if let Some(item) = item.as_deref() {
                record.remember(item, record.blocked);
            }
            before != record.blocked
        });
        if changed == Some(true) && self.active_tab() == Some(tab) {
            self.refresh_blocker_button();
        }
    }

    /// A rule list acted on a load in `tab`'s page.
    pub(super) fn rule_list_acted(
        &self,
        tab: TabId,
        web_view: &WKWebView,
        identifier: &NSString,
        action: &AnyObject,
        url: &NSURL,
    ) {
        let host = url.host().map(|host| host.to_string().to_ascii_lowercase());
        if !blocked_load(action) || !is_ad(&identifier.to_string(), host.as_deref()) {
            return;
        }
        let item = current_item(web_view);
        let newly = self.with_ad_record(tab, |record| {
            if record.blocked {
                return false;
            }
            record.blocked = true;
            if let Some(item) = item.as_deref() {
                record.remember(item, true);
            }
            true
        });
        if newly == Some(true) && self.active_tab() == Some(tab) {
            self.refresh_blocker_button();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_ad;

    #[test]
    fn only_ads_count() {
        assert!(is_ad("noctis-filter.easylist", Some("cdn.example.com")));
        assert!(is_ad("noctis-filter.japanese", None));
        assert!(!is_ad("noctis-filter.easyprivacy", Some("doubleclick.net")));
        assert!(!is_ad("noctis-filter.cookie", Some("consent.example.com")));
        assert!(is_ad(
            "noctis-content-blocker.main",
            Some("securepubads.g.doubleclick.net")
        ));
        assert!(!is_ad(
            "noctis-content-blocker.main",
            Some("www.google-analytics.com")
        ));
        assert!(!is_ad("noctis-content-blocker.main", None));
        assert!(!is_ad("another-list", Some("doubleclick.net")));
    }
}
