// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Adblock Plus 形式のフィルタ一覧（EasyList など）を、WebKit の WKContentRuleList の規則に変える。
//!
//! WebKit の規則で表せるものだけを変える。表せないもの（正規表現のフィルタ、`$redirect` などの
//! 書き換え、スクリプトの差し込み、`:has-text()` などの拡張セレクタ、要素の非表示の例外 `#@#`）は捨てる。
//! 例外（`@@`）は、同じ一覧の後ろに `ignore-previous-rules` として置く（WebKit は後ろの規則を優先する）。

use serde_json::{Value, json};

/// 一覧を変えた結果
#[derive(Debug, Default)]
pub struct Converted {
    /// ブロックと非表示の規則
    pub rules: Vec<Value>,
    /// 例外の規則（`rules` の後ろに置く）
    pub exceptions: Vec<Value>,
    /// 捨てた行の数
    pub skipped: usize,
}

impl Converted {
    /// WebKit に渡す順（例外を後ろ）に並べた規則
    pub fn into_rules(self) -> Vec<Value> {
        let mut rules = self.rules;
        rules.extend(self.exceptions);
        rules
    }
}

/// 要素の非表示で、WebKit が扱えない拡張セレクタ（uBlock Origin・AdGuard の書き方）
const UNSUPPORTED_SELECTORS: [&str; 10] = [
    ":-abp-",
    ":has-text(",
    ":contains(",
    ":matches-css",
    ":xpath(",
    ":upward(",
    ":remove(",
    ":style(",
    ":min-text-length(",
    ":watch-attr(",
];

/// 一覧の全体を変える
pub fn convert(text: &str) -> Converted {
    let mut out = Converted::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
            continue;
        }
        let converted = if let Some((domains, selector)) = line.split_once("##") {
            cosmetic(domains, selector).map(|rule| (rule, false))
        } else if line.contains("#@#")
            || line.contains("#?#")
            || line.contains("#$#")
            || line.contains("#%#")
        {
            None
        } else {
            network(line)
        };
        match converted {
            Some((rule, false)) => out.rules.push(rule),
            Some((rule, true)) => out.exceptions.push(rule),
            None => out.skipped += 1,
        }
    }
    out
}

/// 要素の非表示（`example.com,~sub.example.com##.ad`）
fn cosmetic(domains: &str, selector: &str) -> Option<Value> {
    let selector = selector.trim();
    if selector.is_empty()
        || selector.starts_with("+js(")
        || !selector.is_ascii()
        || UNSUPPORTED_SELECTORS.iter().any(|s| selector.contains(s))
    {
        return None;
    }
    let mut trigger = json!({ "url-filter": ".*" });
    if !domains.is_empty() {
        let (include, exclude) = split_domains(domains.split(','))?;
        apply_domains(&mut trigger, &include, &exclude);
    }
    Some(json!({
        "trigger": trigger,
        "action": { "type": "css-display-none", "selector": selector },
    }))
}

/// 通信のブロック（`||ads.example.com^$third-party,script`）と、その例外（`@@` で始まる）。
/// 例外なら 2 つめが true
fn network(line: &str) -> Option<(Value, bool)> {
    let (exception, line) = match line.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    // 正規表現のフィルタは捨てる
    if line.starts_with('/') && line.len() > 1 && line.ends_with('/') {
        return None;
    }
    let (pattern, options) = match line.rfind('$') {
        // `$` の後ろが選択肢らしい（英小文字・~ で始まる）ときだけ分ける
        Some(index)
            if line[index + 1..].starts_with(|c: char| c.is_ascii_lowercase() || c == '~') =>
        {
            (&line[..index], Some(&line[index + 1..]))
        }
        _ => (line, None),
    };
    if !pattern.is_ascii()
        || (pattern.starts_with('/') && pattern.ends_with('/') && pattern.len() > 1)
    {
        return None;
    }
    let mut trigger = json!({});
    let mut whole_page = false;
    if let Some(options) = options {
        whole_page = apply_options(&mut trigger, options, exception)?;
    }
    let filter = if whole_page && pattern_domain(pattern).is_some() {
        // `@@||example.com^$document` などは、そのサイトのページでは何もブロックしない
        let domain = pattern_domain(pattern)?;
        trigger["if-domain"] = json!([format!("*{domain}")]);
        ".*".to_owned()
    } else if whole_page {
        return None;
    } else {
        url_filter(pattern)?
    };
    trigger["url-filter"] = Value::String(filter);
    let action = if exception {
        "ignore-previous-rules"
    } else {
        "block"
    };
    Some((
        json!({ "trigger": trigger, "action": { "type": action } }),
        exception,
    ))
}

/// `$` の後ろの選択肢を trigger に入れる。表せない選択肢があれば None。
/// ページ全体の例外（`document`）なら true
fn apply_options(trigger: &mut Value, options: &str, exception: bool) -> Option<bool> {
    let mut types: Vec<&str> = Vec::new();
    let mut whole_page = false;
    for option in options.split(',') {
        let option = option.trim();
        match option {
            "third-party" | "3p" => trigger["load-type"] = json!(["third-party"]),
            "~third-party" | "first-party" | "1p" => trigger["load-type"] = json!(["first-party"]),
            "match-case" => trigger["url-filter-is-case-sensitive"] = json!(true),
            "important" => {}
            "script" => types.push("script"),
            "image" => types.push("image"),
            "stylesheet" | "css" => types.push("style-sheet"),
            "font" => types.push("font"),
            "media" => types.push("media"),
            "xmlhttprequest" | "xhr" | "websocket" => types.push("raw"),
            "ping" => types.push("ping"),
            "popup" => types.push("popup"),
            "other" => types.push("other"),
            "subdocument" | "frame" => {
                types.push("document");
                trigger["load-context"] = json!(["child-frame"]);
            }
            // ページ全体の例外。要素の非表示だけの例外（elemhide・generichide）は WebKit で
            // 分けられないので捨てる（通信のブロックまで止めないため）
            "document" | "doc" if exception => whole_page = true,
            _ => {
                // ~script などの否定、redirect・csp・removeparam などは表せない
                let list = option.strip_prefix("domain=")?;
                let (include, exclude) = split_domains(list.split('|'))?;
                apply_domains(trigger, &include, &exclude);
            }
        }
    }
    if !types.is_empty() {
        types.dedup();
        trigger["resource-type"] = json!(types);
    }
    Some(whole_page)
}

/// ドメインの一覧を、含めるものと除くもの（`~` 付き）に分ける。ASCII でないものがあれば None
fn split_domains<'a>(domains: impl Iterator<Item = &'a str>) -> Option<(Vec<String>, Vec<String>)> {
    let mut include = Vec::new();
    let mut exclude = Vec::new();
    for domain in domains.map(str::trim).filter(|d| !d.is_empty()) {
        if !domain.is_ascii() || domain.contains('*') || domain.contains('/') {
            return None;
        }
        match domain.strip_prefix('~') {
            Some(rest) => exclude.push(format!("*{}", rest.to_ascii_lowercase())),
            None => include.push(format!("*{}", domain.to_ascii_lowercase())),
        }
    }
    Some((include, exclude))
}

/// trigger にドメインの条件を入れる（WebKit は if-domain と unless-domain を同時に持てないので、
/// 含めるものがあればそちらだけを使う）
fn apply_domains(trigger: &mut Value, include: &[String], exclude: &[String]) {
    if !include.is_empty() {
        trigger["if-domain"] = json!(include);
    } else if !exclude.is_empty() {
        trigger["unless-domain"] = json!(exclude);
    }
}

/// `||example.com^` の形なら、そのドメイン
fn pattern_domain(pattern: &str) -> Option<&str> {
    let rest = pattern.strip_prefix("||")?;
    let domain = rest.strip_suffix('^').unwrap_or(rest);
    (!domain.is_empty()
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    .then_some(domain)
}

/// フィルタの形を、WebKit の url-filter（正規表現のうち WebKit が扱える部分）にする
fn url_filter(pattern: &str) -> Option<String> {
    let mut rest = pattern;
    let mut out = String::new();
    if let Some(after) = rest.strip_prefix("||") {
        out.push_str("^[a-z-]+://([^/]*\\.)?");
        rest = after;
    } else if let Some(after) = rest.strip_prefix('|') {
        out.push('^');
        rest = after;
    }
    let anchored_end = rest.ends_with('|');
    let rest = rest.strip_suffix('|').unwrap_or(rest);
    // 短すぎるもの（`*` だけなど）は、ほとんどすべてに当たるので捨てる
    if rest.trim_matches('*').trim_matches('^').len() < 3 {
        return None;
    }
    for c in rest.chars() {
        match c {
            '*' => out.push_str(".*"),
            // 区切り文字（英数字と _ - . % 以外）
            '^' => out.push_str("[^-.%a-zA-Z0-9_]"),
            '.' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' | '$' | '|' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    if anchored_end {
        out.push('$');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_network_rules() {
        let converted = convert(
            "! コメント\n[Adblock Plus 2.0]\n||ads.example.com^$third-party,script\n@@||example.com/allowed.js|\n/regex/\n||x.com^$redirect=noop.js\n",
        );
        assert_eq!(converted.rules.len(), 1);
        assert_eq!(converted.exceptions.len(), 1);
        assert_eq!(converted.skipped, 2);
        let rule = &converted.rules[0];
        assert_eq!(
            rule["trigger"]["url-filter"],
            "^[a-z-]+://([^/]*\\.)?ads\\.example\\.com[^-.%a-zA-Z0-9_]"
        );
        assert_eq!(rule["trigger"]["load-type"], json!(["third-party"]));
        assert_eq!(rule["trigger"]["resource-type"], json!(["script"]));
        assert_eq!(
            converted.exceptions[0]["action"]["type"],
            "ignore-previous-rules"
        );
        assert_eq!(
            converted.exceptions[0]["trigger"]["url-filter"],
            "^[a-z-]+://([^/]*\\.)?example\\.com/allowed\\.js$"
        );
    }

    #[test]
    fn converts_cosmetic_rules() {
        let converted = convert(
            "##.ad-banner\nexample.com,~shop.example.com##div[id^=\"cookie\"]\n~news.example##.promo\nexample.com#@#.ad\nexample.com##.x:has-text(広告)\nexample.com##+js(abort)\n",
        );
        assert_eq!(converted.rules.len(), 3);
        assert_eq!(converted.rules[0]["action"]["selector"], ".ad-banner");
        assert_eq!(
            converted.rules[1]["trigger"]["if-domain"],
            json!(["*example.com"])
        );
        assert!(converted.rules[1]["trigger"].get("unless-domain").is_none());
        assert_eq!(
            converted.rules[2]["trigger"]["unless-domain"],
            json!(["*news.example"])
        );
        assert_eq!(converted.skipped, 3);
    }

    #[test]
    fn document_exception_ignores_the_whole_site() {
        let converted = convert("@@||example.org^$document\n@@||example.net^$generichide\n");
        assert_eq!(converted.exceptions.len(), 1);
        assert_eq!(converted.skipped, 1);
        assert_eq!(
            converted.exceptions[0]["trigger"]["if-domain"],
            json!(["*example.org"])
        );
        assert_eq!(converted.exceptions[0]["trigger"]["url-filter"], ".*");
    }

    #[test]
    fn rules_come_before_exceptions() {
        let rules = convert("@@||a.example^$document\n||b.example^\n").into_rules();
        assert_eq!(rules[0]["action"]["type"], "block");
        assert_eq!(rules[1]["action"]["type"], "ignore-previous-rules");
    }
}
