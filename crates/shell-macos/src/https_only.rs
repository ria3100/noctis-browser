// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! HTTPS-only mode: top-level `http` loads are opened over `https`
//! (`noctis_core::https_only::upgrade`). When that fails, or the site sends the load back to
//! `http`, a warning page offers to continue over `http`; doing so remembers the site (only for
//! this session in private windows).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::NonNull;

use block2::RcBlock;

use objc2::rc::{Retained, Weak};
use objc2_foundation::{
    NSArray, NSError, NSString, NSTimer, NSURL, NSURLErrorCancelled, NSUserDefaults,
};
use objc2_web_kit::{WKNavigation, WKNavigationAction, WKNavigationType, WKWebView};
use url::Url;

use crate::cocoa::{NavigationActionExt, WebViewExt};
use crate::prompts::forwarding_target;

/// Link target of "Continue with HTTP" on the warning page. Pages cannot open it; noctis
/// intercepts it.
pub(crate) const CONTINUE_SCHEME: &str = "noctis-continue-http";

/// Absent means on.
const DEFAULTS_ENABLED: &str = "HttpsOnly";

/// Seconds an upgraded load may go without committing before it counts as failed; sites without
/// `https` often never answer on its port.
const UPGRADE_TIMEOUT: f64 = 10.0;

/// Hosts the user chose to open over `http`.
const DEFAULTS_ALLOWED: &str = "HttpsOnlyAllowedHosts";

/// A load this mode moved to `https`.
struct Upgrade {
    http: String,
    host: String,
    /// Tells this upgrade from later ones in the same web view.
    serial: u64,
}

thread_local! {
    /// By web view, while the upgraded load is in progress.
    static UPGRADES: RefCell<HashMap<usize, Upgrade>> = RefCell::new(HashMap::new());
    /// By web view showing the warning page: the `http` URL to continue with.
    static WARNINGS: RefCell<HashMap<usize, String>> = RefCell::new(HashMap::new());
    /// Hosts allowed over `http` in private windows (or with a temporary profile).
    static SESSION_ALLOWED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static NEXT_SERIAL: Cell<u64> = const { Cell::new(0) };
    /// Web views loading the warning page, whose load (under the `http` URL) goes ahead once.
    static LOADING_WARNING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(crate) enum Decision {
    Allow,
    /// Cancel and load this `https` URL instead.
    Upgrade(Retained<NSURL>),
    /// The upgraded load was sent back to `http`: cancel and show the warning for this URL.
    Warn(Retained<NSURL>),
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

fn saved_allowed() -> Vec<String> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str(DEFAULTS_ALLOWED))
        .map_or_else(Vec::new, |hosts| {
            hosts.iter().map(|h| h.to_string()).collect()
        })
}

fn is_allowed(host: &str) -> bool {
    SESSION_ALLOWED.with(|a| a.borrow().iter().any(|h| h == host))
        || saved_allowed().iter().any(|h| h == host)
}

fn allow(host: &str, private: bool) {
    if private || crate::profile::is_temporary() {
        SESSION_ALLOWED.with(|a| a.borrow_mut().push(host.to_owned()));
        return;
    }
    let mut hosts = saved_allowed();
    if !hosts.iter().any(|h| h == host) {
        hosts.push(host.to_owned());
    }
    let array = NSArray::from_retained_slice(
        &hosts
            .iter()
            .map(|h| NSString::from_str(h))
            .collect::<Vec<_>>(),
    );
    // SAFETY: An array of NSString is a valid property list value.
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_ALLOWED));
    }
}

/// Whether a navigation goes ahead, moves to `https`, or ends on the warning page.
pub(crate) fn decide(web_view: &WKWebView, action: &WKNavigationAction) -> Decision {
    if !enabled() || !action.targets_main_frame() {
        return Decision::Allow;
    }
    let is_warning_page = LOADING_WARNING.with(|l| {
        let mut loading = l.borrow_mut();
        let found = loading.iter().position(|k| *k == key(web_view));
        found.map(|index| loading.swap_remove(index)).is_some()
    });
    if is_warning_page {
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
    if !is_get || is_allowed(&host) {
        return Decision::Allow;
    }
    let redirected_back = UPGRADES.with(|u| {
        u.borrow()
            .get(&key(web_view))
            .is_some_and(|up| up.host == host)
    });
    if redirected_back {
        return match NSURL::URLWithString(&NSString::from_str(url.as_str())) {
            Some(http) => Decision::Warn(http),
            None => Decision::Allow,
        };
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
            let navigation = show_warning(&web_view, &http);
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

/// A load committed: the upgrade, if any, worked.
pub(crate) fn committed(web_view: &WKWebView) {
    UPGRADES.with(|u| u.borrow_mut().remove(&key(web_view)));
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
    show_warning(web_view, &http)
}

/// Loads the warning page for `http` (under that URL) in `web_view`.
pub(crate) fn show_warning(web_view: &WKWebView, http: &NSURL) -> Option<Retained<WKNavigation>> {
    UPGRADES.with(|u| u.borrow_mut().remove(&key(web_view)));
    let url = http.absoluteString()?.to_string();
    let host = Url::parse(&url).ok()?.host_str()?.to_owned();
    WARNINGS.with(|w| w.borrow_mut().insert(key(web_view), url));
    let text = noctis_core::page::CertificateErrorText {
        title: tr!("pages-https-only-title"),
        message: tr!("pages-https-only-message", host = host),
        warning: tr!("pages-https-only-warning"),
        back: tr!("pages-back"),
        proceed: tr!("pages-https-only-continue"),
    };
    let html = noctis_core::page::certificate_error_page(&text, &format!("{CONTINUE_SCHEME}:"));
    LOADING_WARNING.with(|l| l.borrow_mut().push(key(web_view)));
    web_view.load_html(&html, Some(http))
}

/// Handles "Continue with HTTP": remembers the site and loads it over `http`. Accepts only
/// main-frame link clicks in the web view showing the warning page.
pub(crate) fn continue_http(web_view: &WKWebView, action: &WKNavigationAction, private: bool) {
    let clicked = action.navigation_type() == WKNavigationType::LinkActivated
        // SAFETY: Reads targetFrame and calls isMainFrame on the WKFrameInfo that responds to it.
        && unsafe { action.targetFrame() }.is_some_and(|frame| unsafe {
            forwarding_target(&*frame, objc2::sel!(isMainFrame)).isMainFrame()
        });
    if !clicked {
        return;
    }
    let Some(url) = WARNINGS.with(|w| w.borrow_mut().remove(&key(web_view))) else {
        return;
    };
    let Some(host) = Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
    else {
        return;
    };
    allow(&host, private);
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&url)) {
        web_view.load_url(&url);
    }
}

/// Whether `url` is the warning page's "Continue with HTTP" link.
pub(crate) fn is_continue(url: &NSURL) -> bool {
    url.scheme()
        .is_some_and(|scheme| scheme.to_string() == CONTINUE_SCHEME)
}
