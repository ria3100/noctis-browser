// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! HTTPS-only mode: top-level `http` loads are opened over `https`
//! (`noctis_core::https_only::upgrade`). When that fails, or the site sends the load back to
//! `http`, a warning page offers to continue over `http`; the window remembers that per profile as
//! a site permission (in private windows, until the window closes). Other main-frame requests
//! to such sites (form posts) are not sent and show the warning instead; continuing then opens
//! the page without sending them. Agents operating a tab can't continue; they are told the load
//! stopped.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::NonNull;

use block2::RcBlock;

use objc2::rc::{Retained, Weak};
use objc2_foundation::{
    NSError, NSMutableCopying, NSString, NSTimer, NSURL, NSURLErrorCancelled, NSURLRequest,
    NSURLRequestCachePolicy, NSUserDefaults,
};

use objc2_web_kit::{WKFrameInfo, WKNavigation, WKNavigationAction, WKNavigationType, WKWebView};
use url::Url;

use crate::cocoa::{NavigationActionExt, WebViewExt};
use crate::prompts::forwarding_target;
use crate::ui::is_same_object;

/// Link target of "Continue with HTTP" on the warning page. Pages cannot open it; Noctis
/// intercepts it.
pub(crate) const CONTINUE_SCHEME: &str = "noctis-continue-http";

/// Scheme of the warning page's own URL, `noctis-warning://<token>/?u=<http URL>`. Its origin is
/// not the site's, so pages of the site (frames, windows that opened it) can't reach into it.
/// Nothing serves the scheme: the page is loaded as HTML under it, and any other load of such a
/// URL (reload, back and forward, restoring the tab) loads the `http` URL again instead.
const WARNING_SCHEME: &str = "noctis-warning";

/// Absent means on.
const DEFAULTS_ENABLED: &str = "HttpsOnly";

/// Seconds an upgraded load may go without committing before it counts as failed; sites without
/// `https` often never answer on its port.
const UPGRADE_TIMEOUT: f64 = 10.0;

/// A load this mode moved to `https`.
struct Upgrade {
    http: String,
    host: String,
    /// Tells this upgrade from later ones in the same web view.
    serial: u64,
}

/// The warning page shown in a web view.
struct Warning {
    /// The `http` URL to continue with; the page is shown under it.
    http: String,
    /// The load of the page itself, by address.
    navigation: Option<usize>,
    /// Unguessable part of this page's "Continue with HTTP" link, so other documents can't
    /// follow it.
    token: String,
}

/// Why the warning page is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WarningKind {
    /// The site could not be opened over `https`.
    Unavailable,
    /// A form or other non-GET request to the site was not sent.
    NotSent,
}

thread_local! {
    /// By web view, while the upgraded load is in progress.
    static UPGRADES: RefCell<HashMap<usize, Upgrade>> = RefCell::new(HashMap::new());
    /// By web view showing the warning page.
    static WARNINGS: RefCell<HashMap<usize, Warning>> = RefCell::new(HashMap::new());
    static NEXT_SERIAL: Cell<u64> = const { Cell::new(0) };
    /// Web views loading the warning page, whose load goes ahead once.
    static LOADING_WARNING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(crate) enum Decision {
    Allow,
    /// Cancel and load this `https` URL instead.
    Upgrade(Retained<NSURL>),
    /// Cancel and show the warning for this `http` URL.
    Warn(Retained<NSURL>, WarningKind),
}

/// What happens to a main-frame request to an `http` URL this mode applies to.
#[derive(Debug, PartialEq, Eq)]
enum Plan {
    Allow,
    Upgrade,
    Warn(WarningKind),
}

/// What is known of a site a request goes to.
#[derive(Clone, Copy)]
enum Site {
    /// The user chose `http` for it.
    Allowed,
    /// It sent an upgraded load back to `http`.
    RedirectedBack,
    Other,
}

fn plan(is_get: bool, site: Site) -> Plan {
    match (site, is_get) {
        (Site::Allowed, _) => Plan::Allow,
        (_, false) => Plan::Warn(WarningKind::NotSent),
        (Site::RedirectedBack, true) => Plan::Warn(WarningKind::Unavailable),
        (Site::Other, true) => Plan::Upgrade,
    }
}

/// The "Continue with HTTP" link of a warning page with `token`.
fn continue_href(token: &str) -> String {
    format!("{CONTINUE_SCHEME}:{token}")
}

/// Whether `url` is the "Continue with HTTP" link of the warning page with `token`.
fn is_continue_of(url: &str, token: &str) -> bool {
    !token.is_empty()
        && url
            .strip_prefix(CONTINUE_SCHEME)
            .and_then(|rest| rest.strip_prefix(':'))
            .is_some_and(|given| {
                // Compared in full, without stopping at the first difference.
                given.len() == token.len()
                    && given
                        .bytes()
                        .zip(token.bytes())
                        .fold(0, |diff, (a, b)| diff | (a ^ b))
                        == 0
            })
}

pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_ENABLED));
}

fn key(web_view: &WKWebView) -> usize {
    std::ptr::from_ref(web_view) as usize
}

/// The site permission key of an `http` URL, e.g. `http://example.com:8080`.
pub(crate) fn http_origin(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("http://{host}:{port}"),
        None => format!("http://{host}"),
    })
}

/// Drops the state of a closing web view, so a new one at the same address starts clean.
pub(crate) fn forget(web_view: &WKWebView) {
    let key = key(web_view);
    UPGRADES.with(|u| u.borrow_mut().remove(&key));
    WARNINGS.with(|w| w.borrow_mut().remove(&key));
    LOADING_WARNING.with(|l| l.borrow_mut().retain(|k| *k != key));
}

/// Whether the agent's load in `web_view` ended on the warning page.
pub(crate) fn is_warning(web_view: &WKWebView) -> bool {
    WARNINGS.with(|w| w.borrow().contains_key(&key(web_view)))
}

/// Whether a navigation goes ahead, moves to `https`, or ends on the warning page. `allowed`
/// says whether the user chose `http` for a site (by `http_origin`).
pub(crate) fn decide(
    web_view: &WKWebView,
    action: &WKNavigationAction,
    allowed: impl Fn(&str) -> bool,
) -> Decision {
    if !enabled() || !action.targets_main_frame() {
        return Decision::Allow;
    }
    let request = action.url_request();
    let is_get = request
        .HTTPMethod()
        .is_none_or(|method| method.to_string().eq_ignore_ascii_case("GET"));
    let Some(url) = request
        .URL()
        .and_then(|u| u.absoluteString())
        .and_then(|u| Url::parse(&u.to_string()).ok())
    else {
        return Decision::Allow;
    };
    let Some(host) = url.host_str().map(str::to_owned) else {
        return Decision::Allow;
    };
    let Some(upgraded) = noctis_core::https_only::upgrade(&url) else {
        return Decision::Allow;
    };
    let redirected_back = UPGRADES.with(|u| {
        u.borrow()
            .get(&key(web_view))
            .is_some_and(|up| up.host == host)
    });
    let site = if http_origin(&url).is_some_and(|origin| allowed(&origin)) {
        Site::Allowed
    } else if redirected_back {
        Site::RedirectedBack
    } else {
        Site::Other
    };
    match plan(is_get, site) {
        Plan::Allow => return Decision::Allow,
        Plan::Warn(kind) => {
            return match NSURL::URLWithString(&NSString::from_str(url.as_str())) {
                Some(http) => Decision::Warn(http, kind),
                None => Decision::Allow,
            };
        }
        Plan::Upgrade => {}
    }
    let Some(https) = NSURL::URLWithString(&NSString::from_str(upgraded.as_str())) else {
        return Decision::Allow;
    };
    let serial = NEXT_SERIAL.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    UPGRADES.with(|u| {
        u.borrow_mut().insert(
            key(web_view),
            Upgrade {
                http: url.to_string(),
                host,
                serial,
            },
        )
    });
    give_up_later(web_view, serial);
    Decision::Upgrade(https)
}

/// The request that loads `https` for `action`: a copy of the action's own request with only the
/// URL (and the main document URL, which is the same for a page) changed, so that WebKit still
/// knows which page started it and keeps cross-site cookies out. Headers such as Referer stay, as
/// in WebKit's own upgrade. Only GET requests without a body are upgraded (`plan`); anything else
/// gets a new GET request for `https`.
pub(crate) fn upgraded_request(
    action: &WKNavigationAction,
    https: &NSURL,
) -> Retained<NSURLRequest> {
    let original = action.url_request();
    let is_get = original
        .HTTPMethod()
        .is_none_or(|method| method.to_string().eq_ignore_ascii_case("GET"));
    if !is_get || original.HTTPBody().is_some() || original.HTTPBodyStream().is_some() {
        return NSURLRequest::requestWithURL(https);
    }
    let request = original.mutableCopy();
    let was_main_document = original
        .URL()
        .zip(original.mainDocumentURL())
        .is_some_and(|(url, main)| url.absoluteString() == main.absoluteString());
    request.setURL(Some(https));
    // The cache policies of back/forward and reload do not carry over to the new load.
    request.setCachePolicy(NSURLRequestCachePolicy::UseProtocolCachePolicy);
    if was_main_document {
        request.setMainDocumentURL(Some(https));
    }
    objc2::rc::Retained::into_super(request)
}

/// Shows the warning if upgrade `serial` has not committed after `UPGRADE_TIMEOUT`.
fn give_up_later(web_view: &WKWebView, serial: u64) {
    let web_view = Weak::from(web_view);
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        let Some(web_view) = web_view.load() else {
            return;
        };
        let http = UPGRADES.with(|u| {
            u.borrow()
                .get(&key(&web_view))
                .filter(|up| up.serial == serial)
                .map(|up| up.http.clone())
        });
        if let Some(http) = http.and_then(|h| NSURL::URLWithString(&NSString::from_str(&h))) {
            UPGRADES.with(|u| u.borrow_mut().remove(&key(&web_view)));
            web_view.stop_loading();
            let navigation = show_warning(&web_view, &http, WarningKind::Unavailable);
            for controller in crate::window::all_controllers() {
                if controller.tab_of(&web_view).is_some() {
                    controller.remember_error_page(navigation.clone());
                }
            }
        }
    });
    // SAFETY: The block only touches main-thread state; the timer runs on the main run loop.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(UPGRADE_TIMEOUT, false, &block);
    }
}

/// A load committed: the upgrade, if any, worked, and any other page replaced the warning page.
pub(crate) fn committed(web_view: &WKWebView, navigation: Option<&WKNavigation>) {
    UPGRADES.with(|u| u.borrow_mut().remove(&key(web_view)));
    let navigation = navigation.map(|n| std::ptr::from_ref(n) as usize);
    WARNINGS.with(|w| {
        let mut warnings = w.borrow_mut();
        if warnings
            .get(&key(web_view))
            .is_some_and(|warning| navigation.is_none() || warning.navigation != navigation)
        {
            warnings.remove(&key(web_view));
        }
    });
}

/// Shows the warning page if `error` ended an upgraded load.
pub(crate) fn show_failure(
    web_view: &WKWebView,
    error: &NSError,
) -> Option<Retained<WKNavigation>> {
    let upgrade = UPGRADES.with(|u| u.borrow_mut().remove(&key(web_view)))?;
    if error.code() == NSURLErrorCancelled {
        return None;
    }
    let http = NSURL::URLWithString(&NSString::from_str(&upgrade.http))?;
    show_warning(web_view, &http, WarningKind::Unavailable)
}

/// Loads the warning page for `http` (under that URL) in `web_view`.
pub(crate) fn show_warning(
    web_view: &WKWebView,
    http: &NSURL,
    kind: WarningKind,
) -> Option<Retained<WKNavigation>> {
    UPGRADES.with(|u| u.borrow_mut().remove(&key(web_view)));
    let url = http.absoluteString()?.to_string();
    let host = Url::parse(&url).ok()?.host_str()?.to_owned();
    let token = crate::agent::random_token()?;
    let text = match kind {
        WarningKind::Unavailable => noctis_core::page::CertificateErrorText {
            title: tr!("pages-https-only-title"),
            message: tr!("pages-https-only-message", host = host),
            warning: tr!("pages-https-only-warning"),
            back: tr!("pages-back"),
            proceed: tr!("pages-https-only-continue"),
        },
        WarningKind::NotSent => noctis_core::page::CertificateErrorText {
            title: tr!("pages-https-only-not-sent-title"),
            message: tr!("pages-https-only-not-sent-message", host = host),
            warning: tr!("pages-https-only-not-sent-warning"),
            back: tr!("pages-back"),
            proceed: tr!("pages-https-only-continue"),
        },
    };
    let html = noctis_core::page::certificate_error_page(&text, &continue_href(&token));
    let base = NSURL::URLWithString(&NSString::from_str(&warning_url(&token, &url)?))?;
    LOADING_WARNING.with(|l| l.borrow_mut().push(key(web_view)));
    let navigation = web_view.load_html(&html, Some(&base));
    let warning = Warning {
        http: url,
        navigation: navigation
            .as_deref()
            .map(|n| std::ptr::from_ref(n) as usize),
        token,
    };
    WARNINGS.with(|w| w.borrow_mut().insert(key(web_view), warning));
    navigation
}

/// Whether `frame` is the main frame of `web_view`.
fn is_main_frame_of(frame: &WKFrameInfo, web_view: &WKWebView) -> bool {
    let frame = forwarding_target(frame, objc2::sel!(isMainFrame));
    // SAFETY: No-argument getters on a WKFrameInfo that responds to them.
    unsafe {
        frame.isMainFrame()
            && frame
                .webView()
                .is_some_and(|w| is_same_object(&*w, web_view))
    }
}

/// Handles "Continue with HTTP": `remember` keeps the site (by `http_origin`) and it loads over
/// `http`. Accepts only clicks on the link of the warning page shown in `web_view`, made in that
/// page's own main frame.
pub(crate) fn continue_http(
    web_view: &WKWebView,
    action: &WKNavigationAction,
    remember: impl FnOnce(&str),
) {
    // SAFETY: No-argument getters.
    let (target, source) = unsafe { (action.targetFrame(), action.sourceFrame()) };
    let clicked = action.navigation_type() == WKNavigationType::LinkActivated
        && target.is_some_and(|frame| is_main_frame_of(&frame, web_view))
        && source.is_some_and(|frame| is_main_frame_of(&frame, web_view));
    let link = action
        .request_url()
        .and_then(|u| u.absoluteString())
        .map(|u| u.to_string());
    let matches = |warning: &Warning| {
        link.as_deref()
            .is_some_and(|link| is_continue_of(link, &warning.token))
    };
    if !clicked || !WARNINGS.with(|w| w.borrow().get(&key(web_view)).is_some_and(matches)) {
        return;
    }
    let Some(url) = WARNINGS
        .with(|w| w.borrow_mut().remove(&key(web_view)))
        .map(|w| w.http)
    else {
        return;
    };
    let current = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .and_then(|u| http_of_warning(&u.to_string()));
    if current.as_deref() != Some(url.as_str()) {
        return;
    }
    let Some(origin) = Url::parse(&url).ok().and_then(|u| http_origin(&u)) else {
        return;
    };
    remember(&origin);
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&url)) {
        web_view.load_url(&url);
    }
}

/// The warning page's own URL for `token` and the `http` URL it is about.
fn warning_url(token: &str, http: &str) -> Option<String> {
    let mut url = Url::parse(&format!("{WARNING_SCHEME}://{token}/")).ok()?;
    url.query_pairs_mut().append_pair("u", http);
    Some(url.into())
}

/// The `http` URL a warning page's own URL is about.
fn http_of_warning(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    if url.scheme() != WARNING_SCHEME {
        return None;
    }
    let (_, http) = url.query_pairs().find(|(key, _)| key == "u")?;
    Url::parse(&http)
        .ok()
        .filter(|http| http.scheme() == "http")
        .map(String::from)
}

/// `url` as the user knows it: the `http` URL for the warning page, else unchanged.
pub(crate) fn display_url(url: String) -> String {
    http_of_warning(&url).unwrap_or(url)
}

/// What to do with a navigation to a warning page's own URL.
pub(crate) enum WarningNavigation {
    /// The warning page Noctis is loading.
    Allow,
    Cancel,
    /// Cancel, and load this `http` URL instead (it is checked again like any load).
    Load(Retained<NSURL>),
}

/// `None` unless the navigation goes to a warning page's own URL.
pub(crate) fn warning_navigation(
    web_view: &WKWebView,
    action: &WKNavigationAction,
) -> Option<WarningNavigation> {
    let url = action.request_url()?.absoluteString()?.to_string();
    if !url
        .get(..=WARNING_SCHEME.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&format!("{WARNING_SCHEME}:")))
    {
        return None;
    }
    if !action.targets_main_frame() {
        return Some(WarningNavigation::Cancel);
    }
    let loading = LOADING_WARNING.with(|l| {
        let mut loading = l.borrow_mut();
        let found = loading.iter().position(|k| *k == key(web_view));
        found.map(|index| loading.swap_remove(index)).is_some()
    });
    if loading {
        return Some(WarningNavigation::Allow);
    }
    Some(
        http_of_warning(&url)
            .and_then(|http| NSURL::URLWithString(&NSString::from_str(&http)))
            .map_or(WarningNavigation::Cancel, WarningNavigation::Load),
    )
}

/// Whether `url` is the warning page's "Continue with HTTP" link.
pub(crate) fn is_continue(url: &NSURL) -> bool {
    url.scheme()
        .is_some_and(|scheme| scheme.to_string() == CONTINUE_SCHEME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_get_requests_are_upgraded_and_others_are_not_sent() {
        let unavailable = Plan::Warn(WarningKind::Unavailable);
        let not_sent = Plan::Warn(WarningKind::NotSent);
        assert_eq!(plan(true, Site::Other), Plan::Upgrade);
        assert_eq!(plan(true, Site::RedirectedBack), unavailable);
        assert_eq!(plan(false, Site::Other), not_sent);
        assert_eq!(plan(false, Site::RedirectedBack), not_sent);
        assert_eq!(
            plan(false, Site::Allowed),
            Plan::Allow,
            "site allowed over http"
        );
        assert_eq!(plan(true, Site::Allowed), Plan::Allow);
    }

    #[test]
    fn warning_page_urls_name_the_http_url() {
        let http = "http://shop.test/a?b=c&d=e#f";
        let own = warning_url("0123abcd", http).unwrap();
        assert!(own.starts_with("noctis-warning://0123abcd/?u="));
        assert_eq!(http_of_warning(&own).as_deref(), Some(http));
        assert_eq!(display_url(own), http);
        assert_eq!(display_url(http.to_owned()), http);
        assert_eq!(
            http_of_warning("noctis-warning://x/?u=https%3A%2F%2Fa.test%2F"),
            None
        );
        assert_eq!(
            http_of_warning("noctis-warning://x/?u=file%3A%2F%2F%2Fetc"),
            None
        );
        assert_eq!(
            http_of_warning("https://a.test/?u=http%3A%2F%2Fb.test%2F"),
            None
        );
    }

    #[test]
    fn continue_link_needs_the_page_token() {
        let token = "0123abcd";
        assert!(is_continue_of(&continue_href(token), token));
        assert!(!is_continue_of(&format!("{CONTINUE_SCHEME}:"), token));
        assert!(!is_continue_of(
            &format!("{CONTINUE_SCHEME}:0123abce"),
            token
        ));
        assert!(!is_continue_of(
            &format!("{CONTINUE_SCHEME}:0123abcd0"),
            token
        ));
        assert!(!is_continue_of(&format!("{CONTINUE_SCHEME}:"), ""));
        assert!(!is_continue_of("https://example.com/0123abcd", token));
    }
}
