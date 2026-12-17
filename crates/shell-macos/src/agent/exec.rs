// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tool execution on the main thread.
//!
//! Tabs are always resolved through [`SessionScope`](noctis_agent::scope::SessionScope); tabs outside the
//! session's space are treated as unknown. Page scripts run in a WKContentWorld invisible to the page.

use std::cell::{Cell, OnceCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::mpsc;

use block2::RcBlock;
use noctis_agent::mcp::{self, Content};
use noctis_agent::tools::{self, ToolKind};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSImageCompressionFactor};
use objc2_foundation::{
    NSData, NSDataBase64EncodingOptions, NSDictionary, NSError, NSNumber, NSString, NSTimer,
};
use objc2_web_kit::{WKContentWorld, WKSnapshotConfiguration, WKWebView};
use serde_json::{Value, json};

use super::{SessionId, with_session};
use crate::cocoa::WebViewExt;
use crate::scripts::{self, ActionDone, PageCall, Risk, Snapshot, WaitText};
use crate::window::{AgentTab, WindowController, all_controllers, front_controller};

const CONTENT_WORLD: &str = "noctis-agent";

/// Seconds.
pub(super) const LOAD_TIMEOUT: f64 = 15.0;

/// Seconds.
const POLL_INTERVAL: f64 = 0.25;

/// Seconds to wait for the page's settle script (which gives up after 2 s) before going on
/// without it: WebKit drops its completion when navigation replaces the page.
const SETTLE_TIMEOUT: f64 = 2.5;

/// Default page_text length, in characters.
const DEFAULT_TEXT_CHARS: u32 = 20_000;

/// Pixels.
const SCREENSHOT_WIDTH: f64 = 1280.0;

/// JPEG quality, 0 to 1.
const SCREENSHOT_QUALITY: f64 = 0.7;

const DEFAULT_HISTORY_LIMIT: u64 = 20;
const MAX_HISTORY_LIMIT: u64 = 200;

thread_local! {
    static WORLD: OnceCell<Retained<WKContentWorld>> = const { OnceCell::new() };
}

/// Destination for the MCP result JSON.
pub(super) enum Reply {
    Channel(mpsc::Sender<String>),
    /// A call inside `batch`; the result is passed to the function.
    Callback(Box<dyn FnOnce(String)>),
}

impl Reply {
    pub(super) fn new(sender: mpsc::Sender<String>) -> Self {
        Self::Channel(sender)
    }

    fn send(self, text: String) {
        match self {
            Self::Channel(sender) => {
                let _ = sender.send(text);
            }
            Self::Callback(done) => done(text),
        }
    }
}

pub(super) type Outcome = Result<Vec<Content>, String>;

/// One call; logs and replies when finished.
pub(super) struct Call {
    pub(super) session: SessionId,
    id: Value,
    pub(super) tool: String,
    pub(super) arguments: Value,
    reply: Reply,
}

impl Call {
    /// A call inside `batch`; the result goes to `done`.
    pub(super) fn nested(
        session: SessionId,
        tool: String,
        arguments: Value,
        done: Box<dyn FnOnce(String)>,
    ) -> Self {
        Self {
            session,
            id: Value::Null,
            tool,
            arguments,
            reply: Reply::Callback(done),
        }
    }

    pub(super) fn finish(self, outcome: Outcome) {
        super::record_tool_call(
            self.session,
            &self.tool,
            &self.arguments,
            outcome.as_ref().err(),
        );
        super::finish_call(self.session, &self.tool, outcome.is_err());
        let text = match outcome {
            // Batch contents are already wrapped per call.
            Ok(contents) if self.tool == "batch" => mcp::tool_result(&self.id, &contents, false),
            Ok(contents) => {
                // Results contain web content (titles, text), so wrap them as untrusted.
                let contents: Vec<Content> = contents
                    .into_iter()
                    .map(|content| match content {
                        Content::Text(text) => Content::Text(mcp::mark_untrusted(&text)),
                        other @ Content::Jpeg(_) => other,
                    })
                    .collect();
                mcp::tool_result(&self.id, &contents, false)
            }
            Err(message) => mcp::tool_result(&self.id, &[Content::Text(message)], true),
        };
        self.reply.send(text);
    }

    pub(super) fn text(self, value: &Value) {
        let text = serde_json::to_string_pretty(value).unwrap_or_default();
        self.finish(Ok(vec![Content::Text(text)]));
    }
}

/// Runs a tool; called by the server on the main thread.
pub(super) fn call(session: SessionId, id: Value, name: &str, arguments: Value, reply: Reply) {
    run(Call {
        session,
        id,
        tool: name.to_owned(),
        arguments,
        reply,
    });
}

/// Runs a call, including calls inside `batch`.
pub(super) fn run(call: Call) {
    let session = call.session;
    let name = call.tool.clone();
    let name = name.as_str();
    if name == "batch" {
        return super::requests::batch(call);
    }
    if with_session(session, |_| ()).is_none() {
        call.finish(Err("this session has ended".into()));
        return;
    }
    let Some(tool) = tools::find(name) else {
        call.finish(Err(format!("unknown tool: {name}")));
        return;
    };
    if tool.kind == ToolKind::Action {
        if name == "open_tab" {
            open_tab(call);
        } else {
            with_tab(call, action_on_tab);
        }
        return;
    }
    match name {
        "list_tabs" => list_tabs(call),
        "search_history" => search_history(call),
        "list_bookmarks" => list_bookmarks(call),
        _ => with_tab(call, page_tool),
    }
}

fn list_tabs(call: Call) {
    let mut list = Vec::new();
    with_session(call.session, |session| {
        for controller in all_controllers() {
            for tab in controller.agent_tabs() {
                let Some(handle) = session.scope.handle_for(tab.id.raw(), tab.space.as_deref())
                else {
                    continue;
                };
                let mut entry = json!({ "tab": handle, "title": tab.title, "url": tab.url });
                if tab.active {
                    entry["visible_to_user"] = json!(true);
                }
                if tab.pending {
                    entry["loaded"] = json!(false);
                }
                list.push(entry);
            }
        }
    });
    call.text(&json!(list));
}

fn search_history(call: Call) {
    let query = call.arguments["query"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let limit = call.arguments["limit"]
        .as_u64()
        .unwrap_or(DEFAULT_HISTORY_LIMIT)
        .clamp(1, MAX_HISTORY_LIMIT);
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let Some(space) = with_session(call.session, |s| s.space().to_owned()) else {
        return;
    };
    let entries = crate::library::with_storage(&space, |s| s.history(&query, limit))
        .and_then(Result::ok)
        .unwrap_or_default();
    let list: Vec<Value> = entries
        .into_iter()
        .map(|e| json!({ "title": e.title, "url": e.url, "last_visit_unix": e.last_visit }))
        .collect();
    call.text(&json!(list));
}

fn list_bookmarks(call: Call) {
    let query = call.arguments["query"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let Some(space) = with_session(call.session, |s| s.space().to_owned()) else {
        return;
    };
    let bookmarks = crate::library::with_storage(&space, |s| s.bookmarks(&query))
        .and_then(Result::ok)
        .unwrap_or_default();
    let list: Vec<Value> = bookmarks
        .into_iter()
        .map(|b| json!({ "title": b.title, "url": b.url }))
        .collect();
    call.text(&json!(list));
}

/// Resolves the target tab, then calls `f`. Without `tab`, uses the last used tab or the user's current tab.
fn with_tab(call: Call, f: fn(Call, &WindowController, AgentTab)) {
    let handle = call.arguments["tab"].as_str().map(str::to_owned);
    let resolved = with_session(call.session, |session| {
        let key = match &handle {
            Some(handle) => session
                .scope
                .resolve(handle, |key| find_tab(key).map(|(_, tab)| tab.space))
                .map_err(|error| error.to_string())?,
            None => default_tab(session)?,
        };
        session.last_tab = Some(key);
        Ok(key)
    });
    let key = match resolved {
        Some(Ok(key)) => key,
        Some(Err(message)) => return call.finish(Err(message)),
        None => return call.finish(Err("this session has ended".into())),
    };
    match find_tab(key) {
        Some((controller, tab)) => f(call, &controller, tab),
        None => call.finish(Err("the tab has been closed".into())),
    }
}

fn default_tab(session: &mut super::Session) -> Result<u64, String> {
    if let Some(key) = session.last_tab
        && let Some((_, tab)) = find_tab(key)
        && session.scope.contains(tab.space.as_deref())
    {
        return Ok(key);
    }
    let current = front_controller()
        .and_then(|controller| controller.agent_tabs().into_iter().find(|tab| tab.active))
        .filter(|tab| session.scope.contains(tab.space.as_deref()));
    match current {
        Some(tab) => {
            // Register a handle so the id matches list_tabs.
            session.scope.handle_for(tab.id.raw(), tab.space.as_deref());
            Ok(tab.id.raw())
        }
        None => Err("no tab specified; call list_tabs and pass a tab id".into()),
    }
}

fn find_tab(key: u64) -> Option<(Retained<WindowController>, AgentTab)> {
    all_controllers().into_iter().find_map(|controller| {
        let tab = controller
            .agent_tabs()
            .into_iter()
            .find(|tab| tab.id.raw() == key)?;
        Some((controller, tab))
    })
}

fn page_tool(call: Call, controller: &WindowController, tab: AgentTab) {
    if tab.pending {
        controller.load_pending_tab(tab.id);
    }
    if call.tool == "har_export" {
        return super::devtools::har_export(call, &tab);
    }
    let web_view = tab.web_view;
    match call.tool.as_str() {
        "wait_for" => wait_for(call, web_view),
        "page_screenshot" => when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
            screenshot(call, &web_view);
        }),
        "page_snapshot" => when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
            run_page_function(&web_view, &PageCall::Snapshot, move |result| {
                match result.and_then(decode::<Snapshot>) {
                    Ok(page) => call.finish(Ok(vec![Content::Text(outline_text(&page))])),
                    Err(message) => call.finish(Err(message)),
                }
            });
        }),
        "page_text" => {
            let max = number(&call.arguments["max_chars"], DEFAULT_TEXT_CHARS);
            when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
                run_page_function(
                    &web_view,
                    &PageCall::Text { max },
                    move |result| match result {
                        Ok(value) => call.text(&value),
                        Err(message) => call.finish(Err(message)),
                    },
                );
            });
        }
        "page_selection" => {
            run_page_function(
                &web_view,
                &PageCall::Selection,
                move |result| match result {
                    Ok(value) => call.text(&value),
                    Err(message) => call.finish(Err(message)),
                },
            );
        }
        "page_html" | "find_elements" | "inspect_element" | "console_logs" | "network_requests" => {
            when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
                super::inspect::run(call, &web_view);
            });
        }
        other => {
            let message = format!("{other} is not available yet");
            call.finish(Err(message));
        }
    }
}

/// Marks a tab as operated by the agent (stacked under the visible tab) or restores it.
pub(super) fn set_operating(key: u64, operating: bool) {
    if let Some((controller, tab)) = find_tab(key) {
        controller.set_agent_operating(tab.id, operating);
    }
}

/// Site (origin) for confirmation; `None` for non-http(s) pages, which have no site to protect.
fn site_of(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

/// Only http(s); URLs that open other apps are rejected.
fn web_url(call: &Call) -> Result<url::Url, String> {
    let text = call.arguments["url"].as_str().unwrap_or_default();
    let url = url::Url::parse(text).map_err(|_| format!("not a valid URL: {text}"))?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err("only http and https URLs can be opened".into())
    }
}

/// Locks the tab and runs the action after site confirmation.
#[expect(
    clippy::needless_pass_by_value,
    reason = "matches the function signature with_tab expects"
)]
fn action_on_tab(call: Call, _controller: &WindowController, tab: AgentTab) {
    let key = tab.id.raw();
    let site = if call.tool == "navigate" {
        match web_url(&call) {
            Ok(url) => site_of(url.as_str()),
            Err(message) => return call.finish(Err(message)),
        }
    } else {
        site_of(&tab.url)
    };
    if let Err(message) = super::lock_tab(call.session, key) {
        return call.finish(Err(message));
    }
    // Check first whether the action may be irreversible, and ask with a reason if so.
    let check = match call.tool.as_str() {
        "click" | "type" | "select_option" | "press_key" => {
            let submit = match call.tool.as_str() {
                "type" => call.arguments["submit"] == true,
                "press_key" => call.arguments["key"] == "Enter",
                _ => false,
            };
            Some(PageCall::Risk {
                tool: call.tool.clone(),
                reference: text_argument(&call.arguments, "ref"),
                submit,
            })
        }
        _ => None,
    };
    match call.tool.as_str() {
        // GET/HEAD are not confirmed, like reads; other methods always are, showing the body.
        "fetch" => {
            return match super::requests::fetch_reason(&call) {
                None => run_action(call, key),
                Some(reason) => approve_action(call, key, site.as_deref(), Some(reason)),
            };
        }
        // Commands touching cookies, storage or scripts are always confirmed; others per site.
        "devtools_command" => {
            let reason = super::devtools::command_reason(&call);
            return approve_action(call, key, site.as_deref(), reason);
        }
        // Validate the files first and always confirm, showing their names.
        "upload_file" => {
            return match super::requests::upload_reason(&call) {
                Ok(reason) => approve_action(call, key, site.as_deref(), Some(reason)),
                Err(message) => call.finish(Err(message)),
            };
        }
        _ => {}
    }
    if let Some(check) = check {
        run_page_function(&tab.web_view, &check, move |result| {
            // If the check fails (e.g. the element is gone), proceed; the action itself will report the error.
            let reason = result
                .and_then(decode::<Risk>)
                .ok()
                .and_then(|risk| risk.reason)
                .map(|reason| reason.text());
            approve_action(call, key, site.as_deref(), reason);
        });
    } else {
        let reason = (call.tool == "run_javascript")
            .then(|| script_risk(call.arguments["code"].as_str().unwrap_or_default()))
            .flatten();
        approve_action(call, key, site.as_deref(), reason);
    }
}

fn approve_action(call: Call, key: u64, site: Option<&str>, reason: Option<String>) {
    let session = call.session;
    let tool = call.tool.clone();
    super::request_approval(
        session,
        &tool,
        site,
        reason,
        Box::new(move |allowed| {
            if allowed {
                run_action(call, key);
            } else {
                call.finish(Err(
                    "the user did not allow this action; ask the user what to do instead".into(),
                ));
            }
        }),
    );
}

/// Confirmation reason if the script could read page data or send it elsewhere.
fn script_risk(code: &str) -> Option<String> {
    const SENSITIVE: [&str; 9] = [
        "cookie",
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "fetch(",
        "XMLHttpRequest",
        "sendBeacon",
        "WebSocket",
        "credentials",
    ];
    SENSITIVE
        .iter()
        .any(|word| code.contains(word))
        .then(|| tr!("agent-risk-script"))
}

/// Tab attached to the chat: the id given to the agent, plus title and URL.
pub(super) struct AttachedTab {
    pub(super) handle: String,
    pub(super) title: String,
    pub(super) url: String,
}

/// `None` if the tab is not in the session's space.
pub(super) fn attach(session: SessionId, key: u64) -> Option<AttachedTab> {
    let (_, tab) = find_tab(key)?;
    let handle =
        with_session(session, |s| s.scope.handle_for(key, tab.space.as_deref())).flatten()?;
    Some(AttachedTab {
        handle,
        title: tab.title,
        url: tab.url,
    })
}

/// Appends the attached tabs to the agent prompt.
pub(super) fn prompt_with_tabs(text: &str, tabs: &[AttachedTab]) -> String {
    if tabs.is_empty() {
        return text.to_owned();
    }
    let list: Vec<String> = tabs
        .iter()
        .map(|tab| {
            let entry = json!({ "tab": tab.handle, "title": tab.title, "url": tab.url });
            mcp::mark_untrusted(&entry.to_string())
        })
        .collect();
    format!(
        "{text}\n\nThe user attached these tabs to this message (use the tab ids with the page tools):\n{}",
        list.join("\n")
    )
}

fn run_action(call: Call, key: u64) {
    let Some((controller, tab)) = find_tab(key) else {
        return call.finish(Err("the tab has been closed".into()));
    };
    if matches!(
        call.tool.as_str(),
        "devtools_command" | "network_mock" | "emulate"
    ) {
        return super::devtools::run_action(call, &controller, &tab);
    }
    let web_view = tab.web_view.clone();
    let text = |name: &str| text_argument(&call.arguments, name);
    let action = match call.tool.as_str() {
        "click" => Some(PageCall::Click {
            reference: text("ref"),
        }),
        "type" => Some(PageCall::Type {
            reference: text("ref"),
            text: text("text"),
            submit: call.arguments["submit"] == true,
        }),
        "press_key" => Some(PageCall::PressKey { key: text("key") }),
        "select_option" => Some(PageCall::Select {
            reference: text("ref"),
            value: text("value"),
        }),
        "scroll" => Some(PageCall::Scroll {
            direction: text("direction"),
            reference: call.arguments["ref"].as_str().map(str::to_owned),
        }),
        _ => None,
    };
    if let Some(action) = action {
        let target = web_view.clone();
        run_page_function(&target, &action, move |result| {
            match result.and_then(decode::<ActionDone>) {
                Ok(done) => settle(call, web_view, done.done),
                Err(message) => call.finish(Err(message)),
            }
        });
        return;
    }
    let tool = call.tool.clone();
    match tool.as_str() {
        "run_javascript" => super::inspect::run_javascript(call, &web_view),
        "fetch" => super::requests::run_fetch(call, &web_view),
        "upload_file" => super::requests::run_upload(call, web_view),
        "navigate" => match web_url(&call) {
            Ok(url) => {
                crate::webkit::load(&web_view, &url);
                settle(call, web_view, format!("opened {url}"));
            }
            Err(message) => call.finish(Err(message)),
        },
        "back" if web_view.can_go_back() => {
            web_view.go_back();
            settle(call, web_view, "went back".into());
        }
        "forward" if web_view.can_go_forward() => {
            web_view.go_forward();
            settle(call, web_view, "went forward".into());
        }
        "back" | "forward" => call.finish(Err(format!("cannot go {tool} in this tab"))),
        "reload" => {
            web_view.reload_page();
            settle(call, web_view, "reloaded".into());
        }
        "close_tab" => {
            super::release_closed_tab(call.session, key);
            controller.close_tab_by_id(tab.id);
            let closed = json!({ "closed": call.arguments["tab"] });
            call.text(&closed);
        }
        other => call.finish(Err(format!("unknown action {other}"))),
    }
}

/// Waits for the page to settle (and for any load that started to finish) before replying.
pub(super) fn settle(call: Call, web_view: Retained<WKWebView>, done: String) {
    let target = web_view.clone();
    // Runs once: after the settle script, or after SETTLE_TIMEOUT if navigation dropped it.
    let next = Rc::new(Cell::new(Some(move || {
        when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
            // Attach the new page outline so the agent can continue without calling page_snapshot again.
            let target = web_view.clone();
            run_page_function(&target, &PageCall::Snapshot, move |result| {
                let outline = if let Ok(page) = result.and_then(decode::<Snapshot>) {
                    outline_text(&page)
                } else {
                    let title = web_view.page_title().map_or_default(|t| t.to_string());
                    let url = web_view
                        .url()
                        .and_then(|u| u.absoluteString())
                        .map_or_default(|u| u.to_string());
                    format!("Title: {title}\nURL: {url}\n\n(the outline is not available)")
                };
                call.finish(Ok(vec![Content::Text(format!(
                    "Done: {done}.\n\nThe page now (same outline as page_snapshot; refs of unchanged elements stay the same):\n{outline}"
                ))]));
            });
        });
    })));
    let after_script = next.clone();
    run_page_function_async(&target, &PageCall::Settle, move |_| {
        if let Some(next) = after_script.take() {
            next();
        }
    });
    after(SETTLE_TIMEOUT, move || {
        if let Some(next) = next.take() {
            next();
        }
    });
}

/// Opens a tab in the background; the user's current tab stays selected.
fn open_tab(call: Call) {
    let url = match web_url(&call) {
        Ok(url) => url,
        Err(message) => return call.finish(Err(message)),
    };
    let session = call.session;
    let site = site_of(url.as_str());
    super::request_approval(
        session,
        "open_tab",
        site.as_deref(),
        None,
        Box::new(move |allowed| {
            if !allowed {
                return call.finish(Err(
                    "the user did not allow opening this site; ask the user what to do instead"
                        .into(),
                ));
            }
            let Some(space) = with_session(session, |s| s.space().to_owned()) else {
                return call.finish(Err("this session has ended".into()));
            };
            // Prefer a window with tabs in that space, else the frontmost normal window.
            let controllers = all_controllers();
            let controller = controllers
                .iter()
                .find(|c| {
                    c.agent_tabs()
                        .iter()
                        .any(|t| t.space.as_deref() == Some(space.as_str()))
                })
                .or_else(|| controllers.iter().find(|c| !c.is_private()))
                .cloned();
            let Some(controller) = controller else {
                return call.finish(Err("no browser window is open".into()));
            };
            let id = controller.open_background_tab(&space, &url);
            let handle =
                with_session(session, |s| s.scope.handle_for(id.raw(), Some(&space))).flatten();
            let Some(handle) = handle else {
                return call.finish(Err("could not open the tab".into()));
            };
            with_session(session, |s| s.last_tab = Some(id.raw()));
            if let Err(message) = super::lock_tab(session, id.raw()) {
                return call.finish(Err(message));
            }
            let web_view = find_tab(id.raw()).map(|(_, tab)| tab.web_view);
            match web_view {
                Some(web_view) => settle(
                    call,
                    web_view,
                    format!("opened {url} in a new background tab {handle}"),
                ),
                None => call.text(&json!({ "tab": handle })),
            }
        }),
    );
}

/// Waits until the text appears or loading finishes.
fn wait_for(call: Call, web_view: Retained<WKWebView>) {
    let timeout = call.arguments["timeout_ms"]
        .as_u64()
        .unwrap_or(10_000)
        .min(30_000);
    #[expect(clippy::cast_precision_loss, reason = "an integer at most 30000")]
    let timeout = timeout as f64 / 1000.0;
    let Some(text) = call.arguments["text"].as_str().map(str::to_owned) else {
        when_loaded(web_view, timeout, move |web_view| {
            if web_view.is_loading() {
                call.finish(Err("timed out while the page was still loading".into()));
            } else {
                call.text(&json!({ "loaded": true }));
            }
        });
        return;
    };
    poll_text(call, web_view, text, timeout);
}

fn poll_text(call: Call, web_view: Retained<WKWebView>, text: String, remaining: f64) {
    let check = PageCall::WaitText { text: text.clone() };
    run_page_function(&web_view.clone(), &check, move |result| {
        match result.and_then(decode::<WaitText>) {
            Ok(state) if state.found => call.text(&json!({ "found": true })),
            Ok(_) if remaining <= 0.0 => {
                call.finish(Err(format!("timed out waiting for \"{text}\"")));
            }
            Ok(_) => after(POLL_INTERVAL, move || {
                poll_text(call, web_view, text, remaining - POLL_INTERVAL);
            }),
            Err(message) => call.finish(Err(message)),
        }
    });
}

/// Calls `f` once loading finishes, waiting at most `timeout` seconds.
pub(super) fn when_loaded(
    web_view: Retained<WKWebView>,
    timeout: f64,
    f: impl FnOnce(Retained<WKWebView>) + 'static,
) {
    if !web_view.is_loading() || timeout <= 0.0 {
        f(web_view);
        return;
    }
    after(POLL_INTERVAL, move || {
        when_loaded(web_view, timeout - POLL_INTERVAL, f);
    });
}

/// Calls `f` once on the main thread after `seconds`.
fn after(seconds: f64, f: impl FnOnce() + 'static) {
    let f = Cell::new(Some(f));
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        if let Some(f) = f.take() {
            f();
        }
    });
    // SAFETY: The block runs once on the main run loop, which retains the non-repeating timer.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block);
    }
}

/// Decodes a page helper result into its contract type.
pub(super) fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("unexpected result from the page: {e}"))
}

/// A string argument, or "" when absent.
pub(super) fn text_argument(arguments: &Value, name: &str) -> String {
    arguments[name].as_str().unwrap_or_default().to_owned()
}

/// A count argument, or `default` when absent; capped at u32::MAX.
pub(super) fn number(value: &Value, default: u32) -> u32 {
    value
        .as_u64()
        .map_or(default, |n| u32::try_from(n).unwrap_or(u32::MAX))
}

fn outline_text(page: &Snapshot) -> String {
    format!(
        "Title: {}\nURL: {}\n\n{}",
        page.title, page.url, page.outline
    )
}

/// Calls an agent page helper and passes its JSON return value.
pub(super) fn run_page_function(
    web_view: &WKWebView,
    call: &PageCall,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let page = scripts::PAGE_AGENT;
    let expression = scripts::page_call(call);
    let script = format!(
        "{page}\n;(() => {{ try {{ return JSON.stringify({{ ok: {expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }} }})()"
    );
    let world = agent_world(web_view);
    evaluate(web_view, &script, &world, done);
}

/// Async variant of run_page_function: awaits the returned Promise.
pub(super) fn run_page_function_async(
    web_view: &WKWebView,
    call: &PageCall,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let page = scripts::PAGE_AGENT;
    let expression = scripts::page_call(call);
    let body = format!(
        "{page}\n;try {{ return JSON.stringify({{ ok: await {expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }}"
    );
    let world = agent_world(web_view);
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit calls this on the main thread with a result or nil and an error or nil.
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        done(parse_result(result, error));
    });
    // SAFETY: Passes the function body, no arguments, the main frame (nil), the world and a correctly typed handler.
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

fn agent_world(web_view: &WKWebView) -> Retained<WKContentWorld> {
    WORLD.with(|world| {
        world
            .get_or_init(|| {
                // SAFETY: Passes a name string.
                unsafe {
                    WKContentWorld::worldWithName(
                        &NSString::from_str(CONTENT_WORLD),
                        MainThreadMarker::from(web_view),
                    )
                }
            })
            .clone()
    })
}

/// Runs a script in the agent world; the result is a JSON string `{ ok: value }` or `{ error: message }`.
pub(super) fn evaluate(
    web_view: &WKWebView,
    script: &str,
    world: &WKContentWorld,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit calls this on the main thread with a result or nil and an error or nil.
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        done(parse_result(result, error));
    });
    // SAFETY: Passes the source, the main frame (nil), the world and a correctly typed handler.
    unsafe {
        web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(script),
            None,
            world,
            Some(&completion),
        );
    }
}

/// Parses `{ ok: value }` or `{ error: message }`.
pub(super) fn parse_result(
    result: Option<&AnyObject>,
    error: Option<&NSError>,
) -> Result<Value, String> {
    if let Some(error) = error {
        return Err(format!("script failed: {}", error.localizedDescription()));
    }
    let text = result
        .and_then(|r| r.downcast_ref::<NSString>())
        .map_or_default(ToString::to_string);
    let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    match value.get("error").and_then(Value::as_str) {
        Some(message) => Err(message.to_owned()),
        None => Ok(value.get("ok").cloned().unwrap_or(Value::Null)),
    }
}

/// JPEG screenshot of the visible area.
fn screenshot(call: Call, web_view: &WKWebView) {
    let mtm = MainThreadMarker::from(web_view);
    let scale = web_view.window().map_or(2.0, |w| w.backingScaleFactor());
    let width = (SCREENSHOT_WIDTH / scale).min(web_view.bounds().size.width);
    // SAFETY: Creates a configuration and passes the width in points as an NSNumber.
    let configuration = unsafe {
        let configuration = WKSnapshotConfiguration::new(mtm);
        configuration.setSnapshotWidth(Some(&NSNumber::new_f64(width)));
        configuration
    };
    let call = Cell::new(Some(call));
    let completion = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
        let Some(call) = call.take() else { return };
        // SAFETY: WebKit calls this on the main thread with an image or nil and an error or nil.
        let (image, error) = unsafe { (image.as_ref(), error.as_ref()) };
        match image.and_then(jpeg_base64) {
            Some(data) => call.finish(Ok(vec![Content::Jpeg(data)])),
            None => call.finish(Err(format!(
                "could not take a screenshot{}",
                error.map_or_default(|e| format!(": {}", e.localizedDescription()))
            ))),
        }
    });
    // SAFETY: Passes the configuration and a correctly typed handler.
    unsafe {
        web_view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &completion);
    };
}

fn jpeg_base64(image: &NSImage) -> Option<String> {
    let tiff: Retained<NSData> = image.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    // SAFETY: Passes a dictionary of AppKit constant keys and NSNumber values.
    let jpeg = unsafe {
        let properties = NSDictionary::from_slices(
            &[NSImageCompressionFactor],
            &[&*NSNumber::new_f64(SCREENSHOT_QUALITY) as &AnyObject],
        );
        rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &properties)?
    };
    Some(
        jpeg.base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty())
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_risk_flags_data_access() {
        assert!(script_risk("document.cookie").is_some(), "cookie");
        assert!(script_risk("fetch('https://x')").is_some(), "network");
        assert!(script_risk("document.title").is_none(), "harmless");
    }

    #[test]
    fn prompt_lists_attached_tabs() {
        let tabs = [AttachedTab {
            handle: "t1".into(),
            title: "Example".into(),
            url: "https://example.com/".into(),
        }];
        let prompt = prompt_with_tabs("summarize", &tabs);
        assert!(prompt.starts_with("summarize\n\n"), "{prompt}");
        assert!(prompt.contains("\"tab\":\"t1\""), "{prompt}");
        assert_eq!(prompt_with_tabs("hi", &[]), "hi", "no tabs");
    }
}
