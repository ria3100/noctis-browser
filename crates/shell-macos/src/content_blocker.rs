// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 広告とトラッカーのブロック（WebKit の WKContentRuleList）。
//!
//! よく知られた広告・トラッカーのドメインへの、ほかのサイトからの読み込み（third-party）を止める。
//! 設定でまとめて切り替えられ、サイトごとに「このサイトではブロックしない」にできる（全スペース共通）。
//! 規則は変わるたびに WebKit で組み立て直し、すべての Web ビューに入れ直す。

use std::cell::RefCell;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSError, NSString, NSUserDefaults};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};

/// 設定「広告とトラッカーをブロック」（NSUserDefaults のキー。保存していなければ有効）
const DEFAULTS_ENABLED: &str = "ContentBlocking";

/// 「このサイトではブロックしない」にしたホスト（NSUserDefaults のキー）
const DEFAULTS_EXCEPTIONS: &str = "ContentBlockingExceptions";

/// WebKit に保存する規則の名前
const RULE_LIST_ID: &str = "noctis-content-blocker";

/// 止めるドメイン（広告の配信・計測・トラッカー）。サブドメインも含む
const BLOCKED_DOMAINS: &[&str] = &[
    // Google の広告と計測
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "googletagservices.com",
    "google-analytics.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "imasdk.googleapis.com",
    // SNS のトラッカー
    "connect.facebook.net",
    "ads-twitter.com",
    "analytics.twitter.com",
    "ads.linkedin.com",
    "px.ads.linkedin.com",
    "analytics.tiktok.com",
    "ads.pinterest.com",
    "ct.pinterest.com",
    "sc-static.net",
    // 広告のネットワーク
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
    // 日本の広告のネットワーク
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
    // 計測・行動の記録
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
    /// 組み立てた規則（組み立て中・無効なら None）
    static RULE_LIST: RefCell<Option<Retained<WKContentRuleList>>> = const { RefCell::new(None) };
}

/// 広告とトラッカーをブロックするか
pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
    rebuild();
}

/// 「このサイトではブロックしない」にしたホスト
fn exceptions() -> Vec<String> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(&NSString::from_str(DEFAULTS_EXCEPTIONS))
        .map_or_else(Vec::new, |hosts| {
            hosts.iter().map(|h| h.to_string()).collect()
        })
}

/// `host` で「ブロックしない」にしているか
pub(crate) fn is_exception(host: &str) -> bool {
    exceptions().iter().any(|h| h == host)
}

/// `host` の「ブロックしない」を切り替える
pub(crate) fn toggle_exception(host: &str) {
    let mut hosts = exceptions();
    if let Some(index) = hosts.iter().position(|h| h == host) {
        hosts.remove(index);
    } else {
        hosts.push(host.to_owned());
    }
    let array = NSArray::from_retained_slice(
        &hosts
            .iter()
            .map(|h| NSString::from_str(h))
            .collect::<Vec<_>>(),
    );
    // SAFETY: NSString の配列（プロパティリストとして保存できる値）を入れる
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), &NSString::from_str(DEFAULTS_EXCEPTIONS));
    }
    rebuild();
}

/// ドメイン（サブドメインを含む）に当たる、WebKit の url-filter の正規表現
fn domain_filter(domain: &str) -> String {
    format!("^[a-z]+://([^/:]+\\.)?{}[:/]", domain.replace('.', "\\."))
}

/// WebKit の規則（JSON）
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
    // ブロックしないサイトでは、上の規則をすべて無視する（後ろの規則が優先される）
    for host in exceptions {
        rules.push(serde_json::json!({
            "trigger": { "url-filter": ".*", "if-top-url": [domain_filter(host)] },
            "action": { "type": "ignore-previous-rules" },
        }));
    }
    serde_json::Value::Array(rules).to_string()
}

/// 規則を組み立て直し、すべての Web ビューに入れ直す（無効なら外す）
pub(crate) fn rebuild() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if !enabled() {
        RULE_LIST.with(|list| list.replace(None));
        crate::window::refresh_content_blocking();
        return;
    }
    // SAFETY: メインスレッドで既定の保存先を引くだけ
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
        return;
    };
    let done = RcBlock::new(|list: *mut WKContentRuleList, error: *mut NSError| {
        // SAFETY: WebKit がメインスレッドで、組み立てた規則（または nil）を渡して呼ぶ
        let list = unsafe { list.as_ref() }.map(objc2::Message::retain);
        // SAFETY: 同じく、エラー（または nil）
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!("noctis: content blocker: {}", error.localizedDescription());
        }
        RULE_LIST.with(|current| current.replace(list));
        crate::window::refresh_content_blocking();
    });
    // SAFETY: 名前と JSON の文字列、型の合った完了ハンドラを渡すだけ
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&NSString::from_str(RULE_LIST_ID)),
            Some(&NSString::from_str(&rules_json(&exceptions()))),
            Some(&done),
        );
    }
}

/// Web ビューに、いまの規則を入れる（作ったときと、規則が変わったときに呼ぶ）
pub(crate) fn install(web_view: &WKWebView) {
    // SAFETY: Web ビューの設定の userContentController に規則を出し入れするだけ（この規則のほかは入れていない）
    unsafe {
        let controller = web_view.configuration().userContentController();
        controller.removeAllContentRuleLists();
        RULE_LIST.with(|list| {
            if let Some(list) = list.borrow().as_ref() {
                controller.addContentRuleList(list);
            }
        });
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
