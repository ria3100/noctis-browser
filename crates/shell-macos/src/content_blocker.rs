// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ad and tracker blocking with WebKit's WKContentRuleList.
//!
//! Blocks third-party loads from well-known ad/tracker domains. Per-site exceptions are stored
//! per profile (in memory only for temporary profiles, and for private windows until the last
//! one closes; their list is compiled in a folder deleted right after); each profile gets its
//! own compiled rule list. Filter-list rules (EasyList etc.) are built separately in
//! `crate::content_filters` and installed in every tab.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{NSError, NSString, NSURL, NSUserDefaults};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};

use crate::space::{DataScope, ProfileId};

/// NSUserDefaults key; enabled when unset.
const DEFAULTS_ENABLED: &str = "ContentBlocking";

/// Domains excepted from blocking, in the profile's folder.
const EXCEPTIONS_FILE: &str = "content-blocking-exceptions.json";
const EXCEPTIONS_VERSION: u32 = 1;

/// Prefix of the rule list identifier stored in WebKit; the profile ID is appended.
const RULE_LIST_ID: &str = "noctis-content-blocker.";

/// Rule list identifier suffix for private windows.
const PRIVATE_SUFFIX: &str = "private";

/// Ad domains; subdomains are blocked too.
const AD_DOMAINS: &[&str] = &[
    // Google ads
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "googletagservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "imasdk.googleapis.com",
    // Social network ads
    "ads-twitter.com",
    "ads.linkedin.com",
    "ads.pinterest.com",
    // Ad networks and ad verification
    "adnxs.com",
    "adsrvr.org",
    "advertising.com",
    "amazon-adsystem.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "yieldmo.com",
    "33across.com",
    "sharethrough.com",
    "teads.tv",
    "media.net",
    "contextweb.com",
    "indexww.com",
    "bidswitch.net",
    "adform.net",
    "mathtag.com",
    "turn.com",
    "everesttech.net",
    "moatads.com",
    "adsafeprotected.com",
    "doubleverify.com",
    "serving-sys.com",
    "zemanta.com",
    "revcontent.com",
    "mgid.com",
    "popads.net",
    "propellerads.com",
    "adcolony.com",
    "applovin.com",
    "unityads.unity3d.com",
    "inmobi.com",
    "yahoo-ads.jp",
    "lijit.com",
    // Japanese ad networks and affiliates
    "i-mobile.co.jp",
    "microad.jp",
    "socdm.com",
    "logly.co.jp",
    "fout.jp",
    "adingo.jp",
    "impact-ad.jp",
    "ad-stir.com",
    "nend.net",
    "gmossp-sp.jp",
    "zucks.net",
    "afi-b.com",
    "a8.net",
    "valuecommerce.com",
    "accesstrade.net",
    "adlantis.jp",
    "yads.yahoo.co.jp",
];

/// Analytics and tracker domains; subdomains are blocked too.
const TRACKER_DOMAINS: &[&str] = &[
    // Google analytics
    "google-analytics.com",
    // Social network and tag trackers
    "connect.facebook.net",
    "analytics.twitter.com",
    "px.ads.linkedin.com",
    "analytics.tiktok.com",
    "ct.pinterest.com",
    "sc-static.net",
    "yjtag.yahoo.co.jp",
    // Data brokers
    "rlcdn.com",
    "bluekai.com",
    "demdex.net",
    "krxd.net",
    "exelator.com",
    "tapad.com",
    "agkn.com",
    // Analytics and session recording
    "hotjar.com",
    "mouseflow.com",
    "fullstory.com",
    "crazyegg.com",
    "clarity.ms",
    "quantserve.com",
    "scorecardresearch.com",
    "chartbeat.com",
    "chartbeat.net",
    "newrelic.com",
    "nr-data.net",
    "mixpanel.com",
    "segment.io",
    "amplitude.com",
    "heap.io",
    "branch.io",
    "kochava.com",
    "adjust.com",
    "appsflyer.com",
    "optimizely.com",
    "addthis.com",
    "sharethis.com",
];
thread_local! {
    /// Compiled lists by profile; absent while compiling or when disabled.
    static RULE_LISTS: RefCell<HashMap<DataScope, Retained<WKContentRuleList>>> =
        RefCell::new(HashMap::new());
    /// Exceptions by scope, loaded from the profile's file on first use (only in memory for private
    /// windows and the temporary profile).
    static EXCEPTIONS: RefCell<HashMap<DataScope, Vec<String>>> =
        RefCell::new(HashMap::new());
}

/// Suffix of the NSUserDefaults key and rule list identifier.
fn suffix(scope: &DataScope) -> &str {
    scope.profile().map_or(PRIVATE_SUFFIX, ProfileId::as_str)
}

/// `None` keeps the scope's exceptions in memory: private windows and the temporary profile.
fn exceptions_file(scope: &DataScope) -> Option<PathBuf> {
    crate::profile::profile_file(scope.profile()?, EXCEPTIONS_FILE)
}

/// The host without a leading `www.`; exceptions are toggled per this domain.
/// Whether the built-in list blocks `host` as an ad domain rather than a tracker: the most
/// specific domain that matches decides (`px.ads.linkedin.com` is a tracker under an ad domain).
pub(crate) fn is_ad_host(host: &str) -> bool {
    let longest = |domains: &[&str]| {
        domains
            .iter()
            .filter(|domain| host == **domain || host.ends_with(&format!(".{domain}")))
            .map(|domain| domain.len())
            .max()
    };
    match (longest(AD_DOMAINS), longest(TRACKER_DOMAINS)) {
        (Some(ad), Some(tracker)) => ad > tracker,
        (ad, _) => ad.is_some(),
    }
}

/// Whether `identifier` names the built-in list (rather than a filter list).
pub(crate) fn is_builtin_list(identifier: &str) -> bool {
    identifier.starts_with(RULE_LIST_ID)
}

pub(crate) fn site_domain(host: &str) -> String {
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
    rebuild_all();
}

fn exceptions(scope: &DataScope) -> Vec<String> {
    EXCEPTIONS.with(|e| {
        e.borrow_mut()
            .entry(scope.clone())
            .or_insert_with(|| {
                exceptions_file(scope)
                    .and_then(|path| crate::profile::read_json(&path, EXCEPTIONS_VERSION))
                    .and_then(|data| serde_json::from_value(data).ok())
                    .unwrap_or_default()
            })
            .clone()
    })
}

fn save_exceptions(scope: &DataScope, domains: Vec<String>) {
    if let Some(path) = exceptions_file(scope) {
        crate::profile::write_json(&path, EXCEPTIONS_VERSION, &serde_json::json!(domains));
    }
    EXCEPTIONS.with(|e| e.borrow_mut().insert(scope.clone(), domains));
}

/// Also used as exceptions for the filter lists.
pub(crate) fn exceptions_of(profile: &ProfileId) -> Vec<String> {
    exceptions(&DataScope::Profile(profile.clone()))
}

pub(crate) fn is_exception(scope: &DataScope, host: &str) -> bool {
    let domain = site_domain(host);
    exceptions(scope).contains(&domain)
}

pub(crate) fn toggle_exception(scope: &DataScope, host: &str) {
    let domain = site_domain(host);
    let mut domains = exceptions(scope);
    if let Some(index) = domains.iter().position(|h| *h == domain) {
        domains.remove(index);
    } else {
        domains.push(domain.clone());
    }
    save_exceptions(scope, domains);
    rebuild(scope);
    // Private-window exceptions stay out of the filter lists so they are never written to disk.
    if *scope != DataScope::Private {
        crate::content_filters::exceptions_changed(move || {
            crate::window::reload_tabs_on_domain(&domain);
        });
    }
}

/// Removes a deleted profile's exceptions and rule list.
pub(crate) fn remove_profile(profile: &ProfileId) {
    let scope = DataScope::Profile(profile.clone());
    EXCEPTIONS.with(|e| e.borrow_mut().remove(&scope));
    RULE_LISTS.with(|lists| lists.borrow_mut().remove(&scope));
    let Some(store) = crate::content_filters::store() else {
        return;
    };
    let identifier = NSString::from_str(&format!("{RULE_LIST_ID}{}", suffix(&scope)));
    let done = RcBlock::new(|_: *mut NSError| {});
    // SAFETY: Passes an identifier and a completion handler of the expected type.
    unsafe {
        store.removeContentRuleListForIdentifier_completionHandler(Some(&identifier), Some(&done));
    }
}

/// WebKit url-filter regex matching the domain and its subdomains.
fn domain_filter(domain: &str) -> String {
    format!("^[a-z]+://([^/:]+\\.)?{}[:/]", domain.replace('.', "\\."))
}

fn rules_json(exceptions: &[String]) -> String {
    let mut rules: Vec<serde_json::Value> = AD_DOMAINS
        .iter()
        .chain(TRACKER_DOMAINS)
        .map(|domain| {
            serde_json::json!({
                "trigger": { "url-filter": domain_filter(domain), "load-type": ["third-party"] },
                "action": { "type": "block" },
            })
        })
        .collect();
    // On excepted sites, ignore all rules above (later rules take precedence).
    for host in exceptions {
        rules.push(serde_json::json!({
            "trigger": { "url-filter": ".*", "if-top-url": [domain_filter(host)] },
            "action": { "type": "ignore-previous-rules" },
        }));
    }
    serde_json::Value::Array(rules).to_string()
}

/// Called at launch and when settings change.
pub(crate) fn rebuild_all() {
    crate::content_filters::start();
    remove_saved_private_list();
    for profile in crate::space::profiles() {
        rebuild(&DataScope::Profile(profile));
    }
    rebuild(&DataScope::Private);
}

/// Recompiles the profile's rules and reinstalls them in its tabs (removes them when disabled).
pub(crate) fn rebuild(scope: &DataScope) {
    let list_key = scope.clone();
    if !enabled() {
        RULE_LISTS.with(|lists| lists.borrow_mut().remove(&list_key));
        crate::window::refresh_content_blocking();
        return;
    }
    // Private windows' exceptions name the sites visited: their list is compiled in a folder of
    // its own that is deleted once compiled, as the compiled list is kept in memory.
    let private_folder = (*scope == DataScope::Private).then(private_store_folder);
    let store = match &private_folder {
        Some(folder) => folder.as_deref().and_then(store_at),
        None => crate::content_filters::store(),
    };
    let Some(store) = store else {
        return;
    };
    let private_folder = private_folder.flatten();
    let identifier = NSString::from_str(&format!("{RULE_LIST_ID}{}", suffix(scope)));
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        if let Some(folder) = &private_folder {
            let _ = std::fs::remove_dir_all(folder);
        }
        // SAFETY: WebKit calls this on the main thread with the compiled list or nil.
        let list = unsafe { list.as_ref() }.map(objc2::Message::retain);
        // SAFETY: Likewise, the error or nil.
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!("noctis: content blocker: {}", error.localizedDescription());
        }
        RULE_LISTS.with(|lists| match list {
            Some(list) => {
                lists.borrow_mut().insert(list_key.clone(), list);
            }
            None => {
                lists.borrow_mut().remove(&list_key);
            }
        });
        crate::window::refresh_content_blocking();
    });
    // SAFETY: Passes an identifier, a JSON string and a completion handler of the expected type.
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&identifier),
            Some(&NSString::from_str(&rules_json(&exceptions(scope)))),
            Some(&done),
        );
    }
}

/// Forgets the exceptions made in private windows, once the last one has closed.
pub(crate) fn forget_private() {
    EXCEPTIONS.with(|e| e.borrow_mut().remove(&DataScope::Private));
    rebuild(&DataScope::Private);
}

/// A new, empty folder for compiling the private windows' list.
fn private_store_folder() -> Option<PathBuf> {
    thread_local! {
        static COUNT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    let count = COUNT.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    let folder = std::env::temp_dir().join(format!(
        "noctis-private-rules-{}-{count}",
        std::process::id()
    ));
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

fn store_at(folder: &std::path::Path) -> Option<Retained<WKContentRuleListStore>> {
    let mtm = objc2::MainThreadMarker::new()?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    // SAFETY: On the main thread, creates a store at a writable folder URL.
    unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) }
}

/// Earlier versions compiled the private windows' list, with its exceptions, in the saved store.
fn remove_saved_private_list() {
    let Some(store) = crate::content_filters::store() else {
        return;
    };
    let identifier = NSString::from_str(&format!("{RULE_LIST_ID}{PRIVATE_SUFFIX}"));
    let done = RcBlock::new(|_: *mut NSError| {});
    // SAFETY: Passes an identifier and a completion handler of the expected type.
    unsafe {
        store.removeContentRuleListForIdentifier_completionHandler(Some(&identifier), Some(&done));
    }
}

/// Installs the profile's current rules; called on creation and whenever rules change. Without a
/// scope (the tab's space is deleted) only the filter lists are installed.
pub(crate) fn install(web_view: &WKWebView, scope: Option<&DataScope>) {
    // SAFETY: Only adds/removes content rule lists on the web view's userContentController; no
    // other rule lists are installed there.
    unsafe {
        let controller = web_view.configuration().userContentController();
        controller.removeAllContentRuleLists();
        RULE_LISTS.with(|lists| {
            if let Some(list) = scope.and_then(|scope| lists.borrow().get(scope).cloned()) {
                controller.addContentRuleList(&list);
            }
        });
        if enabled() {
            for list in crate::content_filters::rule_lists() {
                controller.addContentRuleList(&list);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_exceptions_stay_in_memory() {
        assert_eq!(exceptions_file(&DataScope::Private), None);
        assert_ne!(
            suffix(&DataScope::Private),
            suffix(&DataScope::Profile(ProfileId::new("p"))),
            "private windows share a rule list with a profile"
        );
        save_exceptions(&DataScope::Private, vec!["a.example".to_owned()]);
        assert!(is_exception(&DataScope::Private, "www.a.example"));
    }

    #[test]
    fn the_private_list_compiles_in_a_new_temporary_folder() {
        let first = private_store_folder().expect("folder");
        let second = private_store_folder().expect("folder");
        assert_ne!(first, second);
        for folder in [&first, &second] {
            assert!(folder.starts_with(std::env::temp_dir()));
            assert!(
                std::fs::read_dir(folder)
                    .expect("readable")
                    .next()
                    .is_none()
            );
            std::fs::remove_dir(folder).expect("removable");
        }
    }

    #[test]
    fn rules_are_valid_json_with_exceptions_last() {
        let json: serde_json::Value =
            serde_json::from_str(&rules_json(&["example.com".to_owned()])).expect("json");
        let rules = json.as_array().expect("array");
        assert_eq!(
            rules.len(),
            AD_DOMAINS.len() + TRACKER_DOMAINS.len() + 1,
            "one rule per domain plus exception"
        );
        assert_eq!(
            rules.last().expect("rule")["action"]["type"],
            "ignore-previous-rules",
            "exception last"
        );
    }

    #[test]
    fn ad_hosts_and_trackers_are_told_apart() {
        assert!(is_ad_host("securepubads.g.doubleclick.net"));
        assert!(is_ad_host("a8.net"));
        assert!(!is_ad_host("www.google-analytics.com"));
        assert!(!is_ad_host("px.ads.linkedin.com"));
        assert!(!is_ad_host("notdoubleclick.net"));
        assert!(is_builtin_list("noctis-content-blocker.private"));
        assert!(!is_builtin_list("noctis-filter.easylist"));
    }

    #[test]
    fn domain_filter_matches_subdomains_only() {
        let filter = domain_filter("doubleclick.net");
        assert_eq!(
            filter, "^[a-z]+://([^/:]+\\.)?doubleclick\\.net[:/]",
            "regex"
        );
    }
}
