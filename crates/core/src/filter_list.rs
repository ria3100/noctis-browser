// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Converts Adblock Plus filter lists (EasyList, ...) into WebKit content rule list rules.
//!
//! Filters WebKit cannot express are dropped: regex filters, rewrites such as `$redirect`,
//! scriptlets, extended selectors like `:has-text()`, and element-hiding exceptions (`#@#`).
//! Element hiding for every site is also dropped when its selector has no id or class key or
//! tests the `style` attribute, since it slows down every page.
//! Exceptions (`@@`) become `ignore-previous-rules` placed last, since later rules win.

use serde_json::{Value, json};

#[derive(Debug, Default)]
pub struct Converted {
    pub rules: Vec<Value>,
    /// Must come after `rules`.
    pub exceptions: Vec<Value>,
    pub skipped: usize,
}

impl Converted {
    /// Rules in the order WebKit expects, exceptions last.
    pub fn into_rules(self) -> Vec<Value> {
        let mut rules = self.rules;
        rules.extend(self.exceptions);
        rules
    }
}

/// Extended selectors (uBlock Origin / AdGuard syntax) that WebKit cannot handle.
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

/// Element hiding, e.g. `example.com,~sub.example.com##.ad`.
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
    let include = if domains.is_empty() {
        Vec::new()
    } else {
        let (include, exclude) = split_domains(domains.split(','))?;
        apply_domains(&mut trigger, &include, &exclude);
        include
    };
    // A rule for every site joins one style sheet applied to every frame. WebKit narrows the
    // elements a selector is tested against by the id or class at its right end; without one,
    // the selector is tested against every element on each style change.
    if include.is_empty() && !keyed_by_id_or_class(selector) {
        return None;
    }
    // A selector on the `style` attribute makes WebKit invalidate style on every inline style
    // change, which slows down pages that animate with `element.style`.
    if include.is_empty() && tests_style_attribute(selector) {
        return None;
    }
    if !include.is_empty() {
        // Site rules depend only on the page's domain, so checking them when a document loads is
        // enough; otherwise WebKit checks them again on every subresource load.
        trigger["resource-type"] = json!(["document"]);
    }
    Some(json!({
        "trigger": trigger,
        "action": { "type": "css-display-none", "selector": selector },
    }))
}

/// Whether every selector in the list has an `#id` or `.class` in its rightmost compound
/// selector, outside attribute brackets and pseudo-class arguments.
fn keyed_by_id_or_class(selector_list: &str) -> bool {
    split_top_level(selector_list, |c| c == ',').all(|selector| {
        let key = split_top_level(selector, |c| matches!(c, ' ' | '>' | '+' | '~'))
            .rfind(|part| !part.is_empty())
            .unwrap_or_default();
        let mut depth = 0u32;
        let mut previous = None;
        let mut chars = key.chars();
        while let Some(c) = chars.next() {
            if depth == 0 && matches!(previous, Some('#' | '.')) {
                return true;
            }
            match c {
                '\\' => {
                    chars.next();
                    previous = None;
                    continue;
                }
                '[' | '(' => depth += 1,
                ']' | ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            previous = Some(c);
        }
        false
    })
}

/// Whether the selector has an attribute selector on `style`, e.g. `div[style*="top"]`.
fn tests_style_attribute(selector: &str) -> bool {
    selector.match_indices('[').any(|(index, _)| {
        let name = selector[index + 1..].trim_start();
        name.get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("style"))
            && !name[5..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
}

/// Splits at characters matching `separator` outside brackets, parentheses and quotes.
fn split_top_level(
    text: &str,
    separator: impl Fn(char) -> bool,
) -> impl DoubleEndedIterator<Item = &str> {
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut escaped, mut start) = (0u32, None, false, 0);
    for (index, c) in text.char_indices() {
        match (c, quote) {
            _ if escaped => escaped = false,
            ('\\', _) => escaped = true,
            (_, Some(q)) if c == q => quote = None,
            (_, Some(_)) => {}
            ('"' | '\'', None) => quote = Some(c),
            ('[' | '(', None) => depth += 1,
            (']' | ')', None) => depth = depth.saturating_sub(1),
            _ if depth == 0 && separator(c) => {
                parts.push(&text[start..index]);
                start = index + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts.into_iter().map(str::trim)
}

/// Network blocking (`||ads.example.com^$third-party,script`) or its `@@` exception.
/// The bool is true for exceptions.
fn network(line: &str) -> Option<(Value, bool)> {
    let (exception, line) = match line.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    if line.starts_with('/') && line.len() > 1 && line.ends_with('/') {
        return None;
    }
    let (pattern, options) = match line.rfind('$') {
        // Split only if what follows `$` looks like options (lowercase letter or `~`).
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
        // `@@||example.com^$document` disables all blocking on that site's pages.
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

/// Applies the `$` options to `trigger`; `None` if any option is unsupported.
/// Returns true for a whole-page (`document`) exception.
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
            // Whole-page exception. Element-hiding-only exceptions (elemhide, generichide) can't be
            // expressed separately and are dropped so they don't disable network blocking.
            "document" | "doc" if exception => whole_page = true,
            _ => {
                // Negations like ~script, and redirect, csp, removeparam, ... are unsupported.
                let list = option.strip_prefix("domain=")?;
                let (include, exclude) = split_domains(list.split('|'))?;
                apply_domains(trigger, &include, &exclude);
            }
        }
    }
    if !types.is_empty() {
        let mut seen = std::collections::HashSet::new();
        types.retain(|t| seen.insert(*t));
        trigger["resource-type"] = json!(types);
    }
    Some(whole_page)
}

/// Splits domains into included and excluded (`~`). `None` if any is non-ASCII or a pattern.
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

/// WebKit can't combine if-domain and unless-domain, so includes take precedence.
fn apply_domains(trigger: &mut Value, include: &[String], exclude: &[String]) {
    if !include.is_empty() {
        trigger["if-domain"] = json!(include);
    } else if !exclude.is_empty() {
        trigger["unless-domain"] = json!(exclude);
    }
}

fn pattern_domain(pattern: &str) -> Option<&str> {
    let rest = pattern.strip_prefix("||")?;
    let domain = rest.strip_suffix('^').unwrap_or(rest);
    (!domain.is_empty()
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    .then_some(domain)
}

/// Converts a filter pattern to a WebKit url-filter (WebKit's regex subset).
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
    // Drop near-empty patterns (`*` alone, ...), which would match almost everything.
    if rest.trim_matches('*').trim_matches('^').len() < 3 {
        return None;
    }
    for c in rest.chars() {
        match c {
            '*' => out.push_str(".*"),
            // Separator: anything but alphanumerics and _ - . %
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
    fn deduplicates_resource_types() {
        let converted = convert("||a.example^$xhr,script,websocket\n");
        assert_eq!(
            converted.rules[0]["trigger"]["resource-type"],
            json!(["raw", "script"])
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
            converted.rules[1]["trigger"]["resource-type"],
            json!(["document"])
        );
        assert!(converted.rules[0]["trigger"].get("resource-type").is_none());
        assert_eq!(
            converted.rules[2]["trigger"]["unless-domain"],
            json!(["*news.example"])
        );
        assert_eq!(converted.skipped, 3);
    }

    #[test]
    fn drops_rules_for_every_site_without_an_id_or_class_key() {
        let converted = convert(concat!(
            "##[class^=\"ad-\"]\n",
            "##AD-SLOT\n",
            "##.ad > div\n",
            "##div:not(.ad)\n",
            "##.ad, [data-ad]\n",
            "~news.example##[data-ad]\n",
            "##div.ad[data-x=\".y\"]\n",
            "##.\\[ad\\]\n",
            "##.ad, #top > .banner\n",
            "example.com##[data-ad]\n",
        ));
        let selectors: Vec<_> = converted
            .rules
            .iter()
            .map(|rule| rule["action"]["selector"].as_str().unwrap())
            .collect();
        assert_eq!(
            selectors,
            [
                "div.ad[data-x=\".y\"]",
                ".\\[ad\\]",
                ".ad, #top > .banner",
                "[data-ad]"
            ]
        );
        assert_eq!(converted.skipped, 6);
    }

    #[test]
    fn drops_rules_for_every_site_on_the_style_attribute() {
        let converted = convert(concat!(
            "##div[style=\"min-width: 750px;\"] > .ad\n",
            "##.ad[ STYLE*=\"top\"]\n",
            "##.ad[style-name]\n",
            "example.com##.ad[style*=\"top\"]\n",
        ));
        let selectors: Vec<_> = converted
            .rules
            .iter()
            .map(|rule| rule["action"]["selector"].as_str().unwrap())
            .collect();
        assert_eq!(selectors, [".ad[style-name]", ".ad[style*=\"top\"]"]);
        assert_eq!(converted.skipped, 2);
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
