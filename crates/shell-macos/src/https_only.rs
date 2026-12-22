// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! HTTPS-only mode: top-level `http` loads are opened over `https`
//! (`noctis_core::https_only::upgrade`). When that fails, or the site sends the load back to
//! `http`, a warning page offers to continue over `http`; the window remembers that per space as
//! a site permission (in private windows, until the window closes). Agents operating a tab can't
//! continue; they are told the load stopped.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::NonNull;

use block2::RcBlock;

use objc2::rc::{Retained, Weak};
use objc2_foundation::{NSError, NSString, NSTimer, NSURL, NSURLErrorCancelled, NSUserDefaults};

use crate::site_permissions::{self, Permission};
use objc2_web_kit::{WKNavigation, WKNavigationAction, WKNavigationType, WKWebView};
use url::Url;

use crate::cocoa::{NavigationActionExt, WebViewExt};
use crate::prompts::forwarding_target;

/// Link target of "Continue with HTTP" on the warning page. Pages cannot open it; Noctis
/// intercepts it.
pub(crate) const CONTINUE_SCHEME: &str = "noctis-continue-http";

/// Absent means on.
const DEFAULTS_ENABLED: &str = "HttpsOnly";

/// Seconds an upgraded load may go without committing before it counts as failed; sites without
/// `https` often never answer on its port.
const UPGRADE_TIMEOUT: f64 = 10.0;

/// Hosts allowed over `http` before this was kept per space; moved into every space at launch.
const LEGACY_DEFAULTS_ALLOWED: &str = "HttpsOnlyAllowedHosts";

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
}

thread_local! {
    /// By web view, while the upgraded load is in progress.
    static UPGRADES: RefCell<HashMap<usize, Upgrade>> = RefCell::new(HashMap::new());
    /// By web view showing the warning page.
    static WARNINGS: RefCell<HashMap<usize, Warning>> = RefCell::new(HashMap::new());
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

/// Moves sites allowed over `http` from the old app-wide list into every space's permissions.
pub(crate) fn migrate_legacy_allowed() {
    if crate::profile::is_temporary() {
        return;
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(LEGACY_DEFAULTS_ALLOWED);
    let Some(hosts) = defaults.stringArrayForKey(&key) else {
        return;
    };
    for space in crate::space::all() {
        for host in &hosts {
            site_permissions::set(
                &space.id,
                Permission::InsecureHttp,
                &format!("http://{host}"),
                true,
            );
        }
    }
    defaults.removeObjectForKey(&key);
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
    if !is_get || http_origin(&url).is_some_and(|origin| allowed(&origin)) {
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
    show_warning(web_view, &http)
}

/// Loads the warning page for `http` (under that URL) in `web_view`.
pub(crate) fn show_warning(web_view: &WKWebView, http: &NSURL) -> Option<Retained<WKNavigation>> {
    UPGRADES.with(|u| u.borrow_mut().remove(&key(web_view)));
    let url = http.absoluteString()?.to_string();
    let host = Url::parse(&url).ok()?.host_str()?.to_owned();
    let text = noctis_core::page::CertificateErrorText {
        title: tr!("pages-https-only-title"),
        message: tr!("pages-https-only-message", host = host),
        warning: tr!("pages-https-only-warning"),
        back: tr!("pages-back"),
        proceed: tr!("pages-https-only-continue"),
    };
    let html = noctis_core::page::certificate_error_page(&text, &format!("{CONTINUE_SCHEME}:"));
    LOADING_WARNING.with(|l| l.borrow_mut().push(key(web_view)));
    let navigation = web_view.load_html(&html, Some(http));
    let warning = Warning {
        http: url,
        navigation: navigation
            .as_deref()
            .map(|n| std::ptr::from_ref(n) as usize),
    };
    WARNINGS.with(|w| w.borrow_mut().insert(key(web_view), warning));
    navigation
}

/// Handles "Continue with HTTP": `remember` keeps the site (by `http_origin`) and it loads over
/// `http`. Accepts only main-frame link clicks in the web view showing the warning page.
pub(crate) fn continue_http(
    web_view: &WKWebView,
    action: &WKNavigationAction,
    remember: impl FnOnce(&str),
) {
    let clicked = action.navigation_type() == WKNavigationType::LinkActivated
        // SAFETY: Reads targetFrame and calls isMainFrame on the WKFrameInfo that responds to it.
        && unsafe { action.targetFrame() }.is_some_and(|frame| unsafe {
            forwarding_target(&*frame, objc2::sel!(isMainFrame)).isMainFrame()
        });
    if !clicked {
        return;
    }
    let Some(url) = WARNINGS
        .with(|w| w.borrow_mut().remove(&key(web_view)))
        .map(|w| w.http)
    else {
        return;
    };
    // The warning page is shown under the `http` URL.
    let current = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|u| u.to_string());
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

/// Whether `url` is the warning page's "Continue with HTTP" link.
pub(crate) fn is_continue(url: &NSURL) -> bool {
    url.scheme()
        .is_some_and(|scheme| scheme.to_string() == CONTINUE_SCHEME)
}
