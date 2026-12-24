// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which URL a web view's page is at, for showing it and for decisions about its site.
//!
//! `WKWebView.URL` turns to the target of a load as soon as the load starts, before anything from
//! it is on screen, so a page could start a load to another site and keep its own content up
//! under that address. Here the committed URL changes only when a page commits (or the page
//! changes its own URL within the document), and the URL of a load in flight is shown only for a
//! load the user started from Noctis, tracked by its navigation so that another load does not
//! take its place.

use std::cell::RefCell;

use objc2::rc::{Retained, Weak};
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::{WKNavigation, WKWebView};

use crate::cocoa::WebViewExt;

/// Identity of a `WKNavigation`.
type NavigationId = usize;

/// A load the user started, shown until it commits or ends.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Requested {
    url: String,
    /// `None` for a load whose navigation is not known (restoring a saved tab into a web view
    /// that has never shown a page).
    navigation: Option<NavigationId>,
}

/// URL state of one web view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PageUrl {
    committed: Option<String>,
    requested: Option<Requested>,
}

impl PageUrl {
    /// The user started loading `url` with `navigation`.
    fn user_load(&mut self, url: String, navigation: Option<NavigationId>) {
        self.requested = Some(Requested { url, navigation });
    }

    /// A page committed at `url`; whichever load it came from, the user's load is over.
    fn committed(&mut self, url: Option<String>) {
        self.committed = url;
        self.requested = None;
    }

    /// The page changed its URL without loading another document (history API, fragment).
    fn same_document(&mut self, url: Option<String>) {
        self.committed = url;
    }

    /// The load `navigation` failed or was cancelled before committing.
    fn failed(&mut self, navigation: Option<NavigationId>) {
        if self
            .requested
            .as_ref()
            .is_some_and(|r| r.navigation.is_none() || r.navigation == navigation)
        {
            self.requested = None;
        }
    }

    /// The user's load of `from` was replaced by Noctis with a load of `url` (an HTTPS upgrade).
    fn replace_request(&mut self, from: &str, url: String, navigation: Option<NavigationId>) {
        if self.requested.as_ref().is_some_and(|r| r.url == from) {
            self.user_load(url, navigation);
        }
    }

    fn forget_request(&mut self) {
        self.requested = None;
    }

    /// The URL to show: the user's load in flight, or else the committed page.
    fn shown(&self) -> Option<&str> {
        self.requested
            .as_ref()
            .map(|r| r.url.as_str())
            .or(self.committed.as_deref())
    }

    fn has_committed(&self) -> bool {
        self.committed.is_some()
    }
}

thread_local! {
    static STATES: RefCell<Vec<(Weak<WKWebView>, PageUrl)>> = const { RefCell::new(Vec::new()) };
}

fn navigation_id(navigation: Option<&WKNavigation>) -> Option<NavigationId> {
    navigation.map(|n| std::ptr::from_ref(n) as usize)
}

fn url_string(web_view: &WKWebView) -> Option<String> {
    web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string())
}

fn with_state<R>(web_view: &WKWebView, f: impl FnOnce(&mut PageUrl) -> R) -> R {
    STATES.with(|states| {
        let mut states = states.borrow_mut();
        states.retain(|(view, _)| view.load().is_some());
        let index = states
            .iter()
            .position(|(view, _)| {
                view.load()
                    .is_some_and(|v| std::ptr::eq(&raw const *v, web_view))
            })
            .unwrap_or_else(|| {
                states.push((Weak::new(web_view), PageUrl::default()));
                states.len() - 1
            });
        f(&mut states[index].1)
    })
}

/// Loads `url` in `web_view` and shows it until the load commits or ends.
pub(crate) fn load_for_user(web_view: &WKWebView, url: &NSURL) {
    let navigation = web_view.load_url(url);
    let text = url.absoluteString().map(|s| s.to_string());
    if let Some(text) = text {
        with_state(web_view, |state| {
            state.user_load(text, navigation_id(navigation.as_deref()));
        });
    }
}

/// Shows `url` for the load of a saved tab whose navigation is not known (`setInteractionState`),
/// unless the web view has shown a page before (a sleeping tab's blank page counts).
pub(crate) fn restoring(web_view: &WKWebView, url: &str) {
    with_state(web_view, |state| {
        if !state.has_committed() {
            state.user_load(url.to_owned(), None);
        }
    });
}

/// Loads a saved tab's `url`, shown as the user's load only if the web view has not shown a page.
pub(crate) fn load_restored(web_view: &WKWebView, url: &NSURL) {
    if with_state(web_view, |state| state.has_committed()) {
        web_view.load_url(url);
    } else {
        load_for_user(web_view, url);
    }
}

/// Main frame commit (`webView:didCommitNavigation:`).
pub(crate) fn did_commit(web_view: &WKWebView) {
    let url = url_string(web_view);
    with_state(web_view, |state| state.committed(url));
}

/// `_webView:navigation:didSameDocumentNavigation:`.
pub(crate) fn did_same_document(web_view: &WKWebView) {
    let url = url_string(web_view);
    with_state(web_view, |state| state.same_document(url));
}

/// A main frame load failed before committing, or was cancelled.
pub(crate) fn did_fail(web_view: &WKWebView, navigation: Option<&WKNavigation>) {
    with_state(web_view, |state| state.failed(navigation_id(navigation)));
}

/// Noctis replaced the user's load of `from` with a load of `url` (`navigation`).
pub(crate) fn replaced(
    web_view: &WKWebView,
    from: &NSURL,
    url: &NSURL,
    navigation: Option<&WKNavigation>,
) {
    let (Some(from), Some(url)) = (from.absoluteString(), url.absoluteString()) else {
        return;
    };
    with_state(web_view, |state| {
        state.replace_request(
            &from.to_string(),
            url.to_string(),
            navigation_id(navigation),
        );
    });
}

/// The load became a download, so no page follows.
pub(crate) fn forget_request(web_view: &WKWebView) {
    with_state(web_view, PageUrl::forget_request);
}

/// URL of the page on screen.
pub(crate) fn committed(web_view: &WKWebView) -> Option<String> {
    with_state(web_view, |state| state.committed.clone())
}

pub(crate) fn committed_url(web_view: &WKWebView) -> Option<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(&committed(web_view)?))
}

/// URL for the address bar and other places that name the page: the user's load in flight, or the
/// page on screen.
pub(crate) fn shown(web_view: &WKWebView) -> Option<String> {
    with_state(web_view, |state| state.shown().map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn committed_at(url: &str) -> PageUrl {
        let mut state = PageUrl::default();
        state.committed(Some(url.into()));
        state
    }

    #[test]
    fn page_loads_keep_the_committed_url() {
        let state = committed_at("https://attacker.example/");
        assert_eq!(state.shown(), Some("https://attacker.example/"));
    }

    #[test]
    fn user_loads_show_at_once_until_they_end() {
        let mut state = committed_at("https://a.example/");
        state.user_load("https://b.example/".into(), Some(1));
        assert_eq!(state.shown(), Some("https://b.example/"));
        assert_eq!(state.committed.as_deref(), Some("https://a.example/"));
        state.committed(Some("https://b.example/landing".into()));
        assert_eq!(state.shown(), Some("https://b.example/landing"));

        state.user_load("https://c.example/".into(), Some(2));
        state.failed(Some(2));
        assert_eq!(state.shown(), Some("https://b.example/landing"));
    }

    #[test]
    fn other_loads_do_not_end_the_user_load() {
        let mut state = committed_at("https://a.example/");
        state.user_load("https://b.example/".into(), Some(1));
        state.failed(Some(7));
        assert_eq!(state.shown(), Some("https://b.example/"));
    }

    #[test]
    fn a_page_load_that_replaces_the_user_load_is_not_shown() {
        let mut state = committed_at("https://attacker.example/");
        state.user_load("https://b.example/".into(), Some(1));
        // The page starts its own load; WebKit cancels the user's.
        state.failed(Some(1));
        assert_eq!(state.shown(), Some("https://attacker.example/"));
    }

    #[test]
    fn same_document_changes_update_the_page() {
        let mut state = committed_at("https://a.example/");
        state.same_document(Some("https://a.example/#part".into()));
        assert_eq!(state.shown(), Some("https://a.example/#part"));
        state.user_load("https://b.example/".into(), Some(1));
        state.same_document(Some("https://a.example/pushed".into()));
        assert_eq!(state.shown(), Some("https://b.example/"));
        assert_eq!(state.committed.as_deref(), Some("https://a.example/pushed"));
    }

    #[test]
    fn upgrades_keep_showing_the_user_load() {
        let mut state = committed_at("https://a.example/");
        state.user_load("http://b.example/".into(), Some(1));
        state.replace_request("http://b.example/", "https://b.example/".into(), Some(2));
        assert_eq!(state.shown(), Some("https://b.example/"));
        state.failed(Some(1));
        assert_eq!(state.shown(), Some("https://b.example/"));
        state.replace_request(
            "http://other.example/",
            "https://x.example/".into(),
            Some(3),
        );
        assert_eq!(state.shown(), Some("https://b.example/"));
    }

    #[test]
    fn restored_tabs_show_their_url_until_the_first_page() {
        let mut state = PageUrl::default();
        assert!(!state.has_committed());
        state.user_load("https://saved.example/".into(), None);
        assert_eq!(state.shown(), Some("https://saved.example/"));
        state.failed(Some(5));
        assert_eq!(state.shown(), None);
    }

    #[test]
    fn downloads_end_the_user_load() {
        let mut state = committed_at("https://a.example/");
        state.user_load("https://a.example/file.zip".into(), Some(1));
        state.forget_request();
        assert_eq!(state.shown(), Some("https://a.example/"));
    }
}
