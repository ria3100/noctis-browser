// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 広告とトラッカーのブロック（WebKit の WKContentRuleList）。
//!
//! よく知られた広告・トラッカーのドメインへの、ほかのサイトからの読み込み（third-party）を止める。
//! 設定でまとめて切り替えられ、開いたページのドメインごとに「ブロックしない」にできる。
//! 「ブロックしない」はスペースごとに保存する（プライベートウィンドウと一時プロファイルでは、起動している間だけ覚える）。
//! 規則はスペースごとに WebKit で組み立て、そのスペースのタブの Web ビューに入れる。
//! これとは別に、フィルタ一覧（EasyList など）の規則を `crate::content_filters` で組み立てて、すべてのタブに入れる。

use std::cell::RefCell;
use std::collections::HashMap;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSError, NSString, NSUserDefaults};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};

/// 設定「広告とトラッカーをブロック」（NSUserDefaults のキー。保存していなければ有効）
const DEFAULTS_ENABLED: &str = "ContentBlocking";

/// 「ブロックしない」にしたドメイン（NSUserDefaults のキーの頭。後ろにスペースの ID を付ける）
const DEFAULTS_EXCEPTIONS: &str = "ContentBlockingExceptions.";

/// WebKit に保存する規則の名前の頭（後ろにスペースの ID を付ける）
const RULE_LIST_ID: &str = "noctis-content-blocker.";

/// プライベートウィンドウの、スペースの ID の代わり
const PRIVATE_KEY: &str = "private";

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
    /// スペースごとに組み立てた規則（組み立て中・無効なら入っていない）
    static RULE_LISTS: RefCell<HashMap<String, Retained<WKContentRuleList>>> =
        RefCell::new(HashMap::new());
    /// 保存しない「ブロックしない」（プライベートウィンドウと、一時プロファイルのスペース）
    static MEMORY_EXCEPTIONS: RefCell<HashMap<String, Vec<String>>> =
        RefCell::new(HashMap::new());
}

/// 規則と「ブロックしない」を分ける名前（スペースの ID。プライベートウィンドウは PRIVATE_KEY）
fn key(space: Option<&str>) -> &str {
    space.unwrap_or(PRIVATE_KEY)
}

/// 「ブロックしない」を保存しないか
fn in_memory(space: Option<&str>) -> bool {
    space.is_none() || crate::profile::is_temporary()
}

/// 切り替えの単位にするドメイン（ホストから先頭の www. を除いたもの）
pub(crate) fn site_domain(host: &str) -> String {
    host.strip_prefix("www.").unwrap_or(host).to_owned()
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
    rebuild_all();
}

/// スペースで「ブロックしない」にしたドメイン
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
    // SAFETY: NSString の配列（プロパティリストとして保存できる値）を入れる
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&array),
            &NSString::from_str(&format!("{DEFAULTS_EXCEPTIONS}{}", key(space))),
        );
    }
}

/// スペース（`space`）で「ブロックしない」にしたドメイン（フィルタ一覧の例外に使う）
pub(crate) fn exceptions_of(space: &str) -> Vec<String> {
    exceptions(Some(space))
}

/// スペースで、`host` のページのブロックを止めているか
pub(crate) fn is_exception(space: Option<&str>, host: &str) -> bool {
    let domain = site_domain(host);
    exceptions(space).contains(&domain)
}

/// スペースで、`host` のページのブロックを切り替える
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
    // プライベートウィンドウの「ブロックしない」は、フィルタ一覧には入れない（ディスクに残さないため）
    if space.is_some() {
        crate::content_filters::exceptions_changed(move || {
            crate::window::reload_tabs_on_domain(&domain);
        });
    }
}

/// スペースを消したとき、そのスペースの「ブロックしない」と規則も消す
pub(crate) fn remove_space(space: &str) {
    NSUserDefaults::standardUserDefaults().removeObjectForKey(&NSString::from_str(&format!(
        "{DEFAULTS_EXCEPTIONS}{space}"
    )));
    MEMORY_EXCEPTIONS.with(|e| e.borrow_mut().remove(space));
    RULE_LISTS.with(|lists| lists.borrow_mut().remove(space));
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

/// すべてのスペースの規則を組み立て直す（起動したときと、設定を変えたとき）
pub(crate) fn rebuild_all() {
    crate::content_filters::start();
    for space in crate::space::all() {
        rebuild(Some(&space.id));
    }
    rebuild(None);
}

/// スペースの規則を組み立て直し、そのスペースのタブに入れ直す（無効なら外す）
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
    // SAFETY: メインスレッドで既定の保存先を引くだけ
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
        return;
    };
    let identifier = NSString::from_str(&format!("{RULE_LIST_ID}{list_key}"));
    let done = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        // SAFETY: WebKit がメインスレッドで、組み立てた規則（または nil）を渡して呼ぶ
        let list = unsafe { list.as_ref() }.map(objc2::Message::retain);
        // SAFETY: 同じく、エラー（または nil）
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
    // SAFETY: 名前と JSON の文字列、型の合った完了ハンドラを渡すだけ
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&identifier),
            Some(&NSString::from_str(&rules_json(&exceptions(space)))),
            Some(&done),
        );
    }
}

/// Web ビューに、スペースのいまの規則を入れる（作ったときと、規則が変わったときに呼ぶ）
pub(crate) fn install(web_view: &WKWebView, space: Option<&str>) {
    // SAFETY: Web ビューの設定の userContentController に規則を出し入れするだけ（この規則のほかは入れていない）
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
