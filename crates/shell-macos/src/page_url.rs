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

use objc2::Message;
use objc2::rc::{Retained, Weak};
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_web_kit::{WKNavigation, WKWebView};

use crate::cocoa::WebViewExt;

/// A `WKNavigation`, held so that no other load can take its address while it is compared
/// against, and equal only to itself.
#[derive(Clone)]
struct Navigation(Retained<WKNavigation>);

impl Navigation {
    fn of(navigation: Option<&WKNavigation>) -> Option<Self> {
        navigation.map(|n| Self(n.retain()))
    }
}

impl PartialEq for Navigation {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(&raw const *self.0, &raw const *other.0)
    }
}

impl std::fmt::Debug for Navigation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Navigation({:p})", &raw const *self.0)
    }
}

/// A load the user started, shown until it commits or ends.
#[derive(Clone, Debug, PartialEq)]
struct Requested<N> {
    url: String,
    /// `None` for a load whose navigation is not known (restoring a saved tab into a web view
    /// that has never shown a page).
    navigation: Option<N>,
}

/// URL state of one web view. `N` identifies a load (`Navigation`; plain numbers in tests).
#[derive(Clone, Debug, PartialEq)]
struct PageUrl<N = Navigation> {
    committed: Option<String>,
    requested: Option<Requested<N>>,
}

impl<N> Default for PageUrl<N> {
    fn default() -> Self {
        Self {
            committed: None,
            requested: None,
        }
    }
}

impl<N: PartialEq> PageUrl<N> {
    /// The user started loading `url` with `navigation`.
    fn user_load(&mut self, url: String, navigation: Option<N>) {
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
    fn failed(&mut self, navigation: Option<&N>) {
        if self
            .requested
            .as_ref()
            .is_some_and(|r| r.navigation.is_none() || r.navigation.as_ref() == navigation)
        {
            self.requested = None;
        }
    }

    /// The user's load of `from` was replaced by Noctis with a load of `url` (an HTTPS upgrade).
    fn replace_request(&mut self, from: &str, url: String, navigation: Option<N>) {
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
    /// The origin of the page that opened each web view (window.open, target=_blank).
    static OPENERS: RefCell<Vec<(Weak<WKWebView>, String)>> = const { RefCell::new(Vec::new()) };
}

/// Records the origin of the page that opened `web_view`, which can write into its blank page.
pub(crate) fn set_opener(web_view: &WKWebView, origin: String) {
    OPENERS.with(|openers| {
        let mut openers = openers.borrow_mut();
        openers.retain(|(view, _)| view.load().is_some());
        openers.push((Weak::new(web_view), origin));
    });
}

/// The origin of the page that opened `web_view`, if a page did.
pub(crate) fn opener(web_view: &WKWebView) -> Option<String> {
    OPENERS.with(|openers| {
        openers.borrow().iter().find_map(|(view, origin)| {
            view.load()
                .is_some_and(|v| std::ptr::eq(&raw const *v, web_view))
                .then(|| origin.clone())
        })
    })
}

/// The web view's URL as the user knows it (the `http` URL for the HTTPS-only warning page).
fn url_string(web_view: &WKWebView) -> Option<String> {
    web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|s| crate::https_only::display_url(s.to_string()))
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
    load_request_for_user(web_view, &NSURLRequest::requestWithURL(url));
}

/// Whether `request` is a GET without a body, which can be sent again elsewhere as it is.
pub(crate) fn is_plain_get(request: &NSURLRequest) -> bool {
    request
        .HTTPMethod()
        .is_none_or(|method| method.to_string().eq_ignore_ascii_case("GET"))
        && request.HTTPBody().is_none()
        && request.HTTPBodyStream().is_none()
}

/// [`load_for_user`] with a given request.
pub(crate) fn load_request_for_user(web_view: &WKWebView, request: &NSURLRequest) {
    let navigation = web_view.load_request(request);
    let text = request
        .URL()
        .and_then(|url| url.absoluteString())
        .map(|s| s.to_string());
    if let Some(text) = text {
        with_state(web_view, |state| {
            state.user_load(text, Navigation::of(navigation.as_deref()));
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
    with_state(web_view, |state| {
        state.failed(Navigation::of(navigation).as_ref());
    });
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
            Navigation::of(navigation),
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

/// What the address bar shows for `web_view`: nothing for a blank page Noctis opened (the new tab
/// page), but `about:blank` for one a page opened, which that page can still write into.
pub(crate) fn address(web_view: &WKWebView) -> String {
    address_of(shown(web_view), opener(web_view).is_some())
}

fn address_of(shown: Option<String>, opened_by_page: bool) -> String {
    match shown {
        Some(url) if opened_by_page || url != "about:blank" => url,
        _ if opened_by_page => "about:blank".to_owned(),
        _ => String::new(),
    }
}

/// Where a tab's saved form takes its page from.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SaveFrom {
    /// The saved page a restored or woken tab is loading again, until a page of its own commits.
    Restoring,
    Committed,
    /// The URL being loaded, for a tab that never showed a page.
    Loading,
    Nothing,
}

pub(crate) fn is_blank(url: &str) -> bool {
    url.is_empty() || url == "about:blank"
}

/// For saving only; what is shown and site checks use `committed` / `shown`.
pub(crate) fn save_from(
    restoring: bool,
    committed: Option<&str>,
    loading: Option<&str>,
) -> SaveFrom {
    if restoring {
        SaveFrom::Restoring
    } else if committed.is_some_and(|url| !is_blank(url)) {
        SaveFrom::Committed
    } else if loading.is_some_and(|url| !is_blank(url)) {
        SaveFrom::Loading
    } else {
        SaveFrom::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_the_committed_page() {
        let page = Some("https://a.example/");
        assert_eq!(
            save_from(false, page, Some("https://b.example/")),
            SaveFrom::Committed
        );
        assert_eq!(save_from(false, page, page), SaveFrom::Committed);
    }

    #[test]
    fn a_new_tab_loading_saves_its_url() {
        assert_eq!(
            save_from(false, None, Some("https://a.example/")),
            SaveFrom::Loading
        );
    }

    #[test]
    fn a_restored_or_woken_tab_saves_its_saved_page_until_it_commits() {
        // Restoring at launch: nothing committed yet.
        assert_eq!(
            save_from(true, None, Some("https://a.example/")),
            SaveFrom::Restoring
        );
        // Waking from sleep: about:blank committed, then a load that fails or hangs.
        assert_eq!(
            save_from(true, Some("about:blank"), None),
            SaveFrom::Restoring
        );
        assert_eq!(
            save_from(true, Some("about:blank"), Some("https://a.example/")),
            SaveFrom::Restoring
        );
    }

    #[test]
    fn a_tab_that_opened_nothing_is_not_saved() {
        assert_eq!(save_from(false, None, None), SaveFrom::Nothing);
        assert_eq!(
            save_from(false, Some("about:blank"), Some("about:blank")),
            SaveFrom::Nothing
        );
        assert_eq!(
            save_from(false, Some("about:blank"), Some("")),
            SaveFrom::Nothing
        );
    }

    #[test]
    fn a_page_opened_tab_loading_after_about_blank_saves_its_url() {
        assert_eq!(
            save_from(false, Some("about:blank"), Some("https://a.example/")),
            SaveFrom::Loading
        );
    }

    #[test]
    fn a_blank_page_another_page_opened_is_not_the_new_tab_page() {
        let blank = || Some("about:blank".to_owned());
        assert_eq!(address_of(blank(), true), "about:blank");
        assert_eq!(address_of(None, true), "about:blank");
        assert_eq!(address_of(blank(), false), "");
        assert_eq!(address_of(None, false), "");
        let page = || Some("https://a.example/".to_owned());
        assert_eq!(address_of(page(), true), "https://a.example/");
        assert_eq!(address_of(page(), false), "https://a.example/");
    }

    #[test]
    fn only_empty_and_about_blank_are_blank() {
        assert!(is_blank(""));
        assert!(is_blank("about:blank"));
        assert!(!is_blank("about:blank#x"));
        assert!(!is_blank("about:srcdoc"));
        assert!(!is_blank("https://a.example/"));
    }

    fn committed_at(url: &str) -> PageUrl<usize> {
        let mut state = PageUrl::<usize>::default();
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
        state.failed(Some(&2));
        assert_eq!(state.shown(), Some("https://b.example/landing"));
    }

    #[test]
    fn other_loads_do_not_end_the_user_load() {
        let mut state = committed_at("https://a.example/");
        state.user_load("https://b.example/".into(), Some(1));
        state.failed(Some(&7));
        assert_eq!(state.shown(), Some("https://b.example/"));
    }

    #[test]
    fn a_page_load_that_replaces_the_user_load_is_not_shown() {
        let mut state = committed_at("https://attacker.example/");
        state.user_load("https://b.example/".into(), Some(1));
        // The page starts its own load; WebKit cancels the user's.
        state.failed(Some(&1));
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
        state.failed(Some(&1));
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
        let mut state = PageUrl::<usize>::default();
        assert!(!state.has_committed());
        state.user_load("https://saved.example/".into(), None);
        assert_eq!(state.shown(), Some("https://saved.example/"));
        state.failed(Some(&5));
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
