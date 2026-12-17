// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ad and tracker blocking with WebKit's WKContentRuleList.
//!
//! Blocks third-party loads from well-known ad/tracker domains. Per-site exceptions are stored
//! per space (in memory only for private windows and temporary profiles); each space gets its own
//! compiled rule list. Filter-list rules (EasyList etc.) are built separately in
//! `crate::content_filters` and installed in every tab.

use std::cell::RefCell;
use std::collections::HashMap;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSError, NSString, NSUserDefaults};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};

/// NSUserDefaults key; enabled when unset.
const DEFAULTS_ENABLED: &str = "ContentBlocking";

/// NSUserDefaults key prefix for exception domains; the space ID is appended.
const DEFAULTS_EXCEPTIONS: &str = "ContentBlockingExceptions.";

/// Prefix of the rule list identifier stored in WebKit; the space ID is appended.
const RULE_LIST_ID: &str = "noctis-content-blocker.";

/// Used in place of a space ID for private windows.
const PRIVATE_KEY: &str = "private";

/// Subdomains are blocked too.
const BLOCKED_DOMAINS: &[&str] = &[
    // Google ads and analytics
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "googletagservices.com",
    "google-analytics.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "imasdk.googleapis.com",
    // Social network trackers
    "connect.facebook.net",
    "ads-twitter.com",
    "analytics.twitter.com",
    "ads.linkedin.com",
    "px.ads.linkedin.com",
    "analytics.tiktok.com",
    "ads.pinterest.com",
    "ct.pinterest.com",
    "sc-static.net",
    // Ad networks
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
    "rlcdn.com",
    "bluekai.com",
    "demdex.net",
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
    // Japanese ad networks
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
    "yjtag.yahoo.co.jp",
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
    "krxd.net",
    "exelator.com",
    "tapad.com",
    "agkn.com",
    "lijit.com",
    "addthis.com",
    "sharethis.com",
];
thread_local! {
    /// Compiled lists by space; absent while compiling or when disabled.
    static RULE_LISTS: RefCell<HashMap<String, Retained<WKContentRuleList>>> =
        RefCell::new(HashMap::new());
    /// Unsaved exceptions (private windows and temporary-profile spaces).
    static MEMORY_EXCEPTIONS: RefCell<HashMap<String, Vec<String>>> =
        RefCell::new(HashMap::new());
}

fn key(space: Option<&str>) -> &str {
    space.unwrap_or(PRIVATE_KEY)
}

fn in_memory(space: Option<&str>) -> bool {
    space.is_none() || crate::profile::is_temporary()
}

/// The host without a leading `www.`; exceptions are toggled per this domain.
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

fn exceptions(space: Option<&str>) -> Vec<String> {
    if in_memory(space) {
        return MEMORY_EXCEPTIONS.with(|e| e.borrow().get(key(space)).cloned().unwrap_or_default());
    }
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str(&format!(
            "{DEFAULTS_EXCEPTIONS}{}",
            key(space)
        )))
        .map_or_else(Vec::new, |hosts| {
            hosts.iter().map(|h| h.to_string()).collect()
        })
}

fn save_exceptions(space: Option<&str>, domains: Vec<String>) {
    if in_memory(space) {
        MEMORY_EXCEPTIONS.with(|e| e.borrow_mut().insert(key(space).to_owned(), domains));
        return;
    }
    let array = NSArray::from_retained_slice(
        &domains
            .iter()
            .map(|h| NSString::from_str(h))
            .collect::<Vec<_>>(),
    );
    // SAFETY: An array of NSString is a valid property list value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&array),
            &NSString::from_str(&format!("{DEFAULTS_EXCEPTIONS}{}", key(space))),
        );
    }
}

/// Also used as exceptions for the filter lists.
pub(crate) fn exceptions_of(space: &str) -> Vec<String> {
    exceptions(Some(space))
}

pub(crate) fn is_exception(space: Option<&str>, host: &str) -> bool {
    let domain = site_domain(host);
    exceptions(space).contains(&domain)
}

pub(crate) fn toggle_exception(space: Option<&str>, host: &str) {
    let domain = site_domain(host);
    let mut domains = exceptions(space);
    if let Some(index) = domains.iter().position(|h| *h == domain) {
        domains.remove(index);
    } else {
        domains.push(domain.clone());
    }
    save_exceptions(space, domains);
    rebuild(space);
    // Private-window exceptions stay out of the filter lists so they are never written to disk.
    if space.is_some() {
        crate::content_filters::exceptions_changed(move || {
            crate::window::reload_tabs_on_domain(&domain);
        });
    }
}

/// Removes a deleted space's exceptions and rule list.
pub(crate) fn remove_space(space: &str) {
    NSUserDefaults::standardUserDefaults().removeObjectForKey(&NSString::from_str(&format!(
        "{DEFAULTS_EXCEPTIONS}{space}"
    )));
    MEMORY_EXCEPTIONS.with(|e| e.borrow_mut().remove(space));
    RULE_LISTS.with(|lists| lists.borrow_mut().remove(space));
}

/// WebKit url-filter regex matching the domain and its subdomains.
fn domain_filter(domain: &str) -> String {
    format!("^[a-z]+://([^/:]+\\.)?{}[:/]", domain.replace('.', "\\."))
}

fn rules_json(exceptions: &[String]) -> String {
    let mut rules: Vec<serde_json::Value> = BLOCKED_DOMAINS
        .iter()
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
    for space in crate::space::all() {
        rebuild(Some(&space.id));
    }
    rebuild(None);
}

/// Recompiles the space's rules and reinstalls them in its tabs (removes them when disabled).
pub(crate) fn rebuild(space: Option<&str>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let list_key = key(space).to_owned();
    if !enabled() {
        RULE_LISTS.with(|lists| lists.borrow_mut().remove(&list_key));
        crate::window::refresh_content_blocking();
        return;
    }
    // SAFETY: Fetches the default store on the main thread.
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
        return;
    };
    let identifier = NSString::from_str(&format!("{RULE_LIST_ID}{list_key}"));
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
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
            Some(&NSString::from_str(&rules_json(&exceptions(space)))),
            Some(&done),
        );
    }
}

/// Installs the space's current rules; called on creation and whenever rules change.
pub(crate) fn install(web_view: &WKWebView, space: Option<&str>) {
    // SAFETY: Only adds/removes content rule lists on the web view's userContentController; no
    // other rule lists are installed there.
    unsafe {
        let controller = web_view.configuration().userContentController();
        controller.removeAllContentRuleLists();
        RULE_LISTS.with(|lists| {
            if let Some(list) = lists.borrow().get(key(space)) {
                controller.addContentRuleList(list);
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
    fn rules_are_valid_json_with_exceptions_last() {
        let json: serde_json::Value =
            serde_json::from_str(&rules_json(&["example.com".to_owned()])).expect("json");
        let rules = json.as_array().expect("array");
        assert_eq!(
            rules.len(),
            BLOCKED_DOMAINS.len() + 1,
            "one rule per domain plus exception"
        );
        assert_eq!(
            rules.last().expect("rule")["action"]["type"],
            "ignore-previous-rules",
            "exception last"
        );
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
