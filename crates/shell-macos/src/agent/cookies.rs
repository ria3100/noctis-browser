// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The cookies tool: reads and changes the cookies of the tab's site in its data store.
//!
//! Only cookies the tab's host would be sent are reached (host-only cookies of the host itself and
//! domain cookies of it or a parent domain), so an agent cannot read other sites' sign-ins
//! through one tab.

use std::cell::Cell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSArray, NSDate, NSDictionary, NSHTTPCookie, NSHTTPCookieDomain, NSHTTPCookieExpires,
    NSHTTPCookieName, NSHTTPCookiePath, NSHTTPCookiePropertyKey, NSHTTPCookieSameSitePolicy,
    NSHTTPCookieSecure, NSHTTPCookieValue, NSNumber, NSString,
};
use objc2_web_kit::{WKHTTPCookieStore, WKWebView};

use serde_json::{Value, json};

use super::exec::Call;

/// Values longer than this are cut in results.
const MAX_VALUE_CHARS: usize = 4000;

/// A cookie of `domain` would be sent to `host`: a domain without a leading dot is host-only and
/// matches the host alone; one with a dot also matches its subdomains.
fn domain_matches(domain: &str, host: &str) -> bool {
    let host_only = !domain.starts_with('.');
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    let host = host.to_ascii_lowercase();
    // IP addresses have no parent domains.
    let parent_allowed = !host_only && host.parse::<std::net::IpAddr>().is_err();
    !domain.is_empty()
        && (host == domain || (parent_allowed && host.ends_with(&format!(".{domain}"))))
}

fn host(web_view: &WKWebView) -> Option<String> {
    crate::page_url::committed_url(web_view)
        .and_then(|url| url.host())
        .map(|host| host.to_string())
        .filter(|host| !host.is_empty())
}

pub(super) fn reason(call: &Call, url: &str) -> Result<String, String> {
    let action = call.arguments["action"].as_str().unwrap_or_default();
    if !matches!(action, "get" | "set" | "delete" | "clear") {
        return Err(format!(
            "unknown action {action}; use get, set, delete or clear"
        ));
    }
    let host = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .ok_or_else(|| "the tab has no site whose cookies could be used".to_owned())?;
    if action == "set"
        && let Some(domain) = call.arguments["cookie"]["domain"].as_str()
        && !domain_matches(domain, &host)
    {
        return Err(format!(
            "{domain} is not the tab's site ({host}) or a parent domain of it (write a parent domain with a leading dot, as in .example.com)"
        ));
    }
    Ok(if action == "get" {
        tr!("agent-risk-cookies-read", site = host)
    } else {
        tr!("agent-risk-cookies-change", site = host)
    })
}

fn store(web_view: &WKWebView) -> Retained<WKHTTPCookieStore> {
    // SAFETY: Reads the web view's configuration, data store and cookie store.
    unsafe {
        web_view
            .configuration()
            .websiteDataStore()
            .httpCookieStore()
    }
}

/// Cookies of the host, passed to `done`.
fn site_cookies(
    store: &WKHTTPCookieStore,
    host: String,
    done: impl FnOnce(Vec<Retained<NSHTTPCookie>>) + 'static,
) {
    let done = Cell::new(Some(done));
    let block = RcBlock::new(move |cookies: NonNull<NSArray<NSHTTPCookie>>| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit passes a valid array of cookies on the main thread.
        let cookies = unsafe { cookies.as_ref() };
        let list = cookies
            .iter()
            .filter(|cookie| domain_matches(&cookie.domain().to_string(), &host))
            .collect();
        done(list);
    });
    // SAFETY: The handler has the signature WebKit expects.
    unsafe { store.getAllCookies(&block) };
}

fn describe(cookie: &NSHTTPCookie) -> Value {
    let mut value = cookie.value().to_string();
    if value.chars().count() > MAX_VALUE_CHARS {
        value = value.chars().take(MAX_VALUE_CHARS).collect();
        value.push('…');
    }
    json!({
        "name": cookie.name().to_string(),
        "value": value,
        "domain": cookie.domain().to_string(),
        "path": cookie.path().to_string(),
        "expires": cookie.expiresDate().map(|d| d.timeIntervalSince1970().round()),
        "http_only": cookie.isHTTPOnly(),
        "secure": cookie.isSecure(),
        "same_site": cookie.sameSitePolicy().map(|p| p.to_string()),
    })
}

pub(super) fn run(call: Call, web_view: &WKWebView) {
    let Some(host) = host(web_view) else {
        return call.finish(Err("the tab has no site whose cookies could be used".into()));
    };
    let store = store(web_view);
    let action = call.arguments["action"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let name = call.arguments["name"].as_str().map(str::to_owned);
    match action.as_str() {
        "get" => site_cookies(&store, host, move |cookies| {
            let list: Vec<Value> = cookies
                .iter()
                .filter(|c| name.as_ref().is_none_or(|n| c.name().to_string() == *n))
                .map(|c| describe(c))
                .collect();
            call.text(&json!({ "cookies": list }));
        }),
        "delete" | "clear" => {
            if action == "delete" && name.is_none() {
                return call.finish(Err("delete needs name; use clear for all".into()));
            }
            let target = store.clone();
            site_cookies(&store, host, move |cookies| {
                let chosen: Vec<_> = cookies
                    .into_iter()
                    .filter(|c| name.as_ref().is_none_or(|n| c.name().to_string() == *n))
                    .collect();
                let count = chosen.len();
                for cookie in chosen {
                    // SAFETY: Deletes a cookie read from the same store; no completion handler.
                    unsafe { target.deleteCookie_completionHandler(&cookie, None) };
                }
                call.text(&json!({ "deleted": count }));
            });
        }
        "set" => match make_cookie(&call.arguments["cookie"], &host) {
            Ok(cookie) => {
                let done = Cell::new(Some(call));
                let description = describe(&cookie);
                let block = RcBlock::new(move || {
                    if let Some(call) = done.take() {
                        call.text(&json!({ "set": description }));
                    }
                });
                // SAFETY: Stores a valid cookie; the handler takes no arguments.
                unsafe { store.setCookie_completionHandler(&cookie, Some(&block)) };
            }
            Err(message) => call.finish(Err(message)),
        },
        other => call.finish(Err(format!(
            "unknown action {other}; use get, set, delete or clear"
        ))),
    }
}

fn make_cookie(spec: &Value, host: &str) -> Result<Retained<NSHTTPCookie>, String> {
    let name = spec["name"]
        .as_str()
        .filter(|n| !n.is_empty())
        .ok_or_else(|| "set needs cookie.name".to_owned())?;
    let value = spec["value"].as_str().unwrap_or_default();
    let domain = spec["domain"].as_str().unwrap_or(host);
    if !domain_matches(domain, host) {
        return Err(format!(
            "{domain} is not the tab's site ({host}) or a parent domain of it (write a parent domain with a leading dot, as in .example.com)"
        ));
    }
    let path = spec["path"].as_str().unwrap_or("/");
    let mut keys: Vec<Retained<NSHTTPCookiePropertyKey>> = Vec::new();
    let mut values: Vec<Retained<AnyObject>> = Vec::new();
    let mut add = |key: &NSHTTPCookiePropertyKey, value: Retained<AnyObject>| {
        keys.push(key.retain());
        values.push(value);
    };
    // SAFETY: The keys are Foundation constants; values are NSString, NSDate or NSNumber as documented.
    unsafe {
        add(NSHTTPCookieName, NSString::from_str(name).into());
        add(NSHTTPCookieValue, NSString::from_str(value).into());
        add(NSHTTPCookieDomain, NSString::from_str(domain).into());
        add(NSHTTPCookiePath, NSString::from_str(path).into());
        if let Some(expires) = spec["expires"].as_f64() {
            add(
                NSHTTPCookieExpires,
                NSDate::dateWithTimeIntervalSince1970(expires).into(),
            );
        }
        if spec["secure"] == true {
            add(NSHTTPCookieSecure, NSString::from_str("TRUE").into());
        }
        if let Some(same_site) = spec["same_site"].as_str() {
            add(
                NSHTTPCookieSameSitePolicy,
                NSString::from_str(same_site).into(),
            );
        }
        // HttpOnly has no public property key; this is the name Foundation reads.
        if spec["http_only"] == true {
            add(
                &NSString::from_str("HttpOnly"),
                NSNumber::new_bool(true).into(),
            );
        }
    }
    let keys: Vec<&NSHTTPCookiePropertyKey> = keys.iter().map(|k| &**k).collect();
    let objects: Vec<&AnyObject> = values.iter().map(|v| &**v).collect();
    let properties = NSDictionary::from_slices(&keys, &objects);
    // SAFETY: Passes a dictionary of cookie property keys and values.
    unsafe { NSHTTPCookie::cookieWithProperties(&properties) }
        .ok_or_else(|| "the cookie is not valid".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_host_and_parent_domains() {
        assert!(domain_matches(".example.com", "www.example.com"));
        assert!(domain_matches("example.com", "example.com"));
        assert!(!domain_matches("other.com", "example.com"));
        assert!(!domain_matches("ample.com", "example.com"));
        assert!(!domain_matches("www.example.com", "example.com"));
        assert!(!domain_matches("0.1", "127.0.0.1"));
        assert!(domain_matches("127.0.0.1", "127.0.0.1"));
        assert!(!domain_matches(".0.0.1", "127.0.0.1"));
    }

    #[test]
    fn host_only_cookies_match_their_host_alone() {
        assert!(!domain_matches("example.com", "www.example.com"));
        assert!(!domain_matches("example.com", "evil.example.com"));
        assert!(domain_matches("www.example.com", "www.example.com"));
        assert!(domain_matches("WWW.Example.com", "www.example.com"));
    }
}
