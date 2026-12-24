// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Inspector-like tools: HTML, element search and inspection, console, network, JavaScript.
//!
//! Elements and network are read in a world hidden from the page, like the other tools.
//! Console capture and JavaScript execution must run in the page world.

use std::cell::Cell;

use block2::RcBlock;
use noctis_agent::mcp::Content;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message, msg_send, sel};
use objc2_foundation::{NSData, NSError, NSString};
use objc2_web_kit::{WKContentWorld, WKWebView};
use serde_json::{Value, json};

use super::exec::{Call, evaluate, number, parse_result, run_page_function};
use crate::cocoa::WebViewExt;
use crate::scripts::PageCall;

const DEFAULT_HTML_CHARS: u32 = 30_000;

const MAX_SCRIPT_RESULT_CHARS: usize = 20_000;

/// Call after the page has finished loading.
pub(super) fn run(call: Call, web_view: &WKWebView) {
    let optional = |name: &str| call.arguments[name].as_str().map(str::to_owned);
    match call.tool.as_str() {
        "page_html" => {
            let offset = number(&call.arguments["offset"], 0);
            let max = number(&call.arguments["max_chars"], DEFAULT_HTML_CHARS).max(1);
            let element =
                call.arguments["ref"].is_string() || call.arguments["selector"].is_string();
            if call.arguments["source"] == true && !element {
                return page_source(call, web_view, offset.into(), max.into());
            }
            let html = PageCall::Html {
                reference: optional("ref"),
                selector: optional("selector"),
                offset,
                max,
            };
            run_page_function(web_view, &html, move |result| reply(call, result));
        }
        "find_elements" => {
            let Some(selector) = optional("selector") else {
                return call.finish(Err("selector is required".into()));
            };
            let limit = number(&call.arguments["limit"], 50);
            let find = PageCall::Find { selector, limit };
            run_page_function(web_view, &find, move |result| reply(call, result));
        }
        "inspect_element" => {
            let styles = call.arguments["styles"].as_array().map_or_default(|list| {
                list.iter()
                    .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                    .collect()
            });
            let inspect = PageCall::Inspect {
                reference: optional("ref"),
                selector: optional("selector"),
                styles,
            };
            run_page_function(web_view, &inspect, move |result| reply(call, result));
        }
        "network_requests" => {
            let network = PageCall::Network {
                filter: optional("filter"),
                kind: optional("type"),
                limit: number(&call.arguments["limit"], 100),
            };
            run_page_function(web_view, &network, move |result| reply(call, result));
        }
        "console_logs" => console_logs(call, web_view),
        other => {
            let message = format!("unknown tool {other}");
            call.finish(Err(message));
        }
    }
}

fn reply(call: Call, result: Result<Value, String>) {
    match result {
        Ok(value) => call.text(&value),
        Err(message) => call.finish(Err(message)),
    }
}

/// The original HTML the server returned, via the private `_getMainResourceDataWithCompletionHandler:`,
/// using the data already loaded instead of refetching.
fn page_source(call: Call, web_view: &WKWebView, offset: u64, max: u64) {
    let target = web_view.retain();
    let url = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string());
    // SAFETY: Only checks respondsToSelector.
    let responds: bool = unsafe {
        msg_send![web_view, respondsToSelector: sel!(_getMainResourceDataWithCompletionHandler:)]
    };
    if !responds {
        return call.finish(Err("the original source is not available; call page_html without source to get the current DOM".into()));
    }
    let call = Cell::new(Some(call));
    let completion = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
        let Some(call) = call.take() else { return };
        // SAFETY: WebKit calls this on the main thread with data (or nil) and an error (or nil).
        let (data, error) = unsafe { (data.as_ref(), error.as_ref()) };
        let Some(data) = data.filter(|_| error.is_none()) else {
            return call.finish(Err("could not get the original source; call page_html without source to get the current DOM".into()));
        };
        let text = String::from_utf8_lossy(&data.to_vec()).into_owned();
        let url = url.clone();
        // Secret field values are withheld in the page, which parses the text without running it.
        run_page_function(
            &target,
            &PageCall::SafeSource { text },
            move |result| match result.and_then(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "unexpected result from the page".to_owned())
            }) {
                Ok(text) => call.text(&slice(&text, &url, offset, max)),
                Err(message) => call.finish(Err(message)),
            },
        );
    });
    // SAFETY: Private API, checked with respondsToSelector; it takes a single completion handler
    // receiving (NSData *, NSError *) and returns nothing.
    unsafe {
        let _: () = msg_send![web_view, _getMainResourceDataWithCompletionHandler: &*completion];
    }
}

fn slice(text: &str, url: &str, offset: u64, max: u64) -> Value {
    let length = text.chars().count();
    let start = usize::try_from(offset).unwrap_or(usize::MAX).min(length);
    let take = usize::try_from(max).unwrap_or(usize::MAX);
    let content: String = text.chars().skip(start).take(take).collect();
    let end = start + content.chars().count();
    let mut value = json!({ "url": url, "length": length, "offset": start, "content": content });
    if end < length {
        value["next_offset"] = json!(end);
    }
    value
}

/// Console severity rank; entries at or above the requested rank are returned.
fn level_rank(level: &str) -> u8 {
    match level {
        "debug" => 0,
        "warn" => 2,
        "error" => 3,
        _ => 1,
    }
}

fn console_logs(call: Call, web_view: &WKWebView) {
    let clear = call.arguments["clear"] == true;
    let capture = crate::scripts::CONSOLE_CAPTURE;
    let script = format!(
        "(() => {{ const started = {capture}; const buffer = window.__noctisConsole; \
         const entries = buffer.slice(); if ({clear}) buffer.length = 0; \
         return JSON.stringify({{ ok: {{ started_now: started, entries }} }}); }})()"
    );
    let world = page_world(web_view);
    evaluate(web_view, &script, &world, move |result| {
        let value = match result {
            Ok(value) => value,
            Err(message) => return call.finish(Err(message)),
        };
        let minimum = call.arguments["level"].as_str().map_or(0, level_rank);
        let entries: Vec<Value> = value["entries"].as_array().map_or_default(|entries| {
            entries
                .iter()
                .filter(|e| level_rank(e["level"].as_str().unwrap_or_default()) >= minimum)
                .cloned()
                .collect()
        });
        let mut out = json!({ "entries": entries });
        if value["started_now"] == true {
            out["note"] = json!(
                "Capturing started just now; earlier messages are not available. Make the page do the thing you want to observe, then call console_logs again. Navigating or reloading stops capturing."
            );
        }
        call.text(&out);
    });
}

/// Runs JavaScript in the page world; call only after user confirmation.
pub(super) fn run_javascript(call: Call, web_view: &WKWebView) {
    if super::exec::shows_internal_page(web_view) {
        return call.finish(Err(super::exec::INTERNAL_PAGE.into()));
    }
    let Some(code) = call.arguments["code"].as_str().map(str::to_owned) else {
        return call.finish(Err("code is required".into()));
    };
    // Runs as a function body and returns the result as JSON; exceptions become messages.
    let body = format!(
        "try {{ const __noctisResult = await (async () => {{\n{code}\n}})(); \
         let json; try {{ json = JSON.stringify(__noctisResult === undefined ? null : __noctisResult); }} \
         catch (e) {{ json = JSON.stringify(String(__noctisResult)); }} \
         return '{{\"ok\":' + (json === undefined ? 'null' : json) + '}}'; }} \
         catch (e) {{ return JSON.stringify({{ error: String(e) + (e && /\\d/.test(e.stack || '') ? '\\n' + e.stack : '') }}); }}"
    );
    let world = page_world(web_view);
    let call = Cell::new(Some(call));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(call) = call.take() else { return };
        // SAFETY: WebKit calls this on the main thread with a result (or nil) and an error (or nil).
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        match parse_result(result, error) {
            Ok(value) => {
                let mut text = serde_json::to_string_pretty(&value).unwrap_or_default();
                if text.chars().count() > MAX_SCRIPT_RESULT_CHARS {
                    text = text.chars().take(MAX_SCRIPT_RESULT_CHARS).collect();
                    text.push_str("\n… (cut)");
                }
                call.finish(Ok(vec![Content::Text(text)]));
            }
            Err(message) => call.finish(Err(message)),
        }
    });
    // SAFETY: Passes a function body, no arguments, the main frame (nil), a world and a correctly typed completion handler.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&body),
            None,
            None,
            &world,
            Some(&completion),
        );
    }
}

fn page_world(web_view: &WKWebView) -> Retained<WKContentWorld> {
    // SAFETY: Only obtains the page world.
    unsafe { WKContentWorld::pageWorld(MainThreadMarker::from(web_view)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_by_characters() {
        let value = slice("あいうえお", "u", 1, 2);
        assert_eq!(value["content"], "いう", "content");
        assert_eq!(value["next_offset"], 3, "next offset");
        let value = slice("abc", "u", 1, 10);
        assert!(value.get("next_offset").is_none(), "no next offset at end");
        let value = slice("abc", "u", 10, 10);
        assert_eq!(value["content"], "", "offset past end");
    }

    #[test]
    fn levels_are_ordered() {
        assert!(level_rank("error") > level_rank("warn"), "error > warn");
        assert!(level_rank("warn") > level_rank("info"), "warn > info");
        assert_eq!(level_rank("info"), level_rank("log"), "info = log");
        assert!(level_rank("log") > level_rank("debug"), "log > debug");
    }
}
