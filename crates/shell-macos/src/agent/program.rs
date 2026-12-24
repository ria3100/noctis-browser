// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `run`: a JavaScript program that calls the other tools, and `browser_config`.
//!
//! The program runs in its own windowless web view with an empty page that cannot reach the
//! network (a CSP blocks requests, and every navigation is cancelled). Its only way out is
//! `tool(name, args)`, which runs a tool call like any other, with the same confirmations.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use block2::RcBlock;
use noctis_agent::mcp::Content;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    NSError, NSNumber, NSObject, NSObjectNSKeyValueCoding, NSObjectProtocol, NSRect, NSString,
};
use objc2_web_kit::{
    WKContentWorld, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore,
};
use serde_json::{Value, json};

use super::exec::{Call, after, parse_result};
use super::{SessionId, with_session};

const HANDLER_NAME: &str = "noctisTool";

/// Seconds.
const DEFAULT_TIMEOUT: f64 = 55.0;
const MAX_TIMEOUT: f64 = 600.0;

/// Seconds between checks that the empty page has loaded.
const READY_INTERVAL: f64 = 0.05;
const READY_ATTEMPTS: u32 = 100;

const MAX_TOOL_CALLS: u32 = 200;

/// Characters of console output returned.
const MAX_LOG_CHARS: usize = 20_000;

const PAGE: &str = "<!doctype html><html data-ready=\"1\"><head><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'\"></head></html>";

/// Wraps the agent's code (an async function body) with `tool` and a console that collects output.
const PRELUDE: &str = r#"
const __log = [];
const __text = (v) => (typeof v === "string" ? v : JSON.stringify(v));
const console = Object.fromEntries(
  ["log", "info", "warn", "error", "debug"].map((level) => [
    level,
    (...args) => __log.push((level === "log" ? "" : `[${level}] `) + args.map(__text).join(" ")),
  ]),
);
const tool = async (name, args = {}) => {
  const reply = JSON.parse(
    await window.webkit.messageHandlers.noctisTool.postMessage(JSON.stringify({ name, args })),
  );
  if (reply.error) throw new Error(`${name}: ${reply.text}`);
  return reply.text;
};
let __result;
try {
  __result = await (async () => {
"#;

const EPILOGUE: &str = r"
  })();
} catch (e) {
  return JSON.stringify({ error: String((e && e.message) || e), log: __log });
}
return JSON.stringify({ result: __result === undefined ? null : __result, log: __log });
";

struct State {
    origin: super::exec::Origin,
    calls: Cell<u32>,
    finished: Cell<bool>,
}

define_class!(
    /// Answers `tool()` calls from a program and keeps its page from navigating.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisProgramHandler"]
    #[ivars = Rc<State>]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    unsafe impl WKScriptMessageHandlerWithReply for Handler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn did_receive(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
            reply: &block2::DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            // SAFETY: Called on the main thread; reads the message body.
            let body = unsafe { message.body() };
            let request = body
                .downcast_ref::<NSString>()
                .and_then(|json| serde_json::from_str::<Value>(&json.to_string()).ok())
                .unwrap_or(Value::Null);
            tool_call(self.ivars(), &request, reply.copy());
        }
    }

    unsafe impl WKNavigationDelegate for Handler {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_policy(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            decision: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: Reads the action's request URL on the main thread.
            let url = unsafe { action.request().URL() }
                .and_then(|url| url.absoluteString())
                .map_or_default(|url| url.to_string());
            let allowed = url == "about:blank";
            decision.call((if allowed {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }
    }
);

type Reply = RcBlock<dyn Fn(*mut AnyObject, *mut NSString)>;

struct Program {
    web_view: Retained<WKWebView>,
    state: Rc<State>,
    /// The `run` call, until it is answered.
    call: Rc<Cell<Option<Call>>>,
}

thread_local! {
    static PROGRAMS: RefCell<HashMap<SessionId, Program>> = RefCell::new(HashMap::new());
}

/// Ends the session's program; a `run` call still waiting for it is answered that it was stopped.
pub(super) fn release(session: SessionId) {
    if let Some(program) = PROGRAMS.with(|all| all.borrow_mut().remove(&session)) {
        teardown(&program);
        if let Some(call) = program.call.take() {
            let calls = program.state.calls.get();
            call.finish(Err(format!(
                "the program was stopped ({calls} tool call(s) made)"
            )));
        }
    }
}

fn teardown(program: &Program) {
    program.state.finished.set(true);
    // SAFETY: Removes the handler this module added; breaks the controller's reference to it.
    unsafe {
        let controller = program.web_view.configuration().userContentController();
        controller.removeScriptMessageHandlerForName_contentWorld(
            &NSString::from_str(HANDLER_NAME),
            &WKContentWorld::pageWorld(MainThreadMarker::from(&*program.web_view)),
        );
        program.web_view.setNavigationDelegate(None);
        program.web_view.stopLoading();
    }
}

fn reply_with(reply: &Reply, value: &Value) {
    let text = NSString::from_str(&value.to_string());
    let object: &AnyObject = &text;
    reply.call((std::ptr::from_ref(object).cast_mut(), std::ptr::null_mut()));
}

/// Removes the untrusted-content wrapper; the program's own result is wrapped again.
fn unwrap_untrusted(text: &str) -> String {
    let trimmed = text.trim();
    match (trimmed.find('\n'), trimmed.rfind('\n')) {
        (Some(start), Some(end))
            if trimmed.starts_with("<untrusted_web_content>")
                && trimmed.ends_with("</untrusted_web_content>")
                && start < end =>
        {
            trimmed[start + 1..end].to_owned()
        }
        _ => text.to_owned(),
    }
}

fn tool_call(state: &Rc<State>, request: &Value, reply: Reply) {
    if state.finished.get() {
        return reply_with(
            &reply,
            &json!({ "error": true, "text": "the program has ended" }),
        );
    }
    let Some(name) = request["name"].as_str().map(str::to_owned) else {
        return reply_with(
            &reply,
            &json!({ "error": true, "text": "tool needs a name" }),
        );
    };
    if name == "run" {
        return reply_with(
            &reply,
            &json!({ "error": true, "text": "run cannot be called from a program" }),
        );
    }
    if state.calls.get() >= MAX_TOOL_CALLS {
        return reply_with(
            &reply,
            &json!({ "error": true, "text": format!("a program can call at most {MAX_TOOL_CALLS} tools") }),
        );
    }
    state.calls.set(state.calls.get() + 1);
    let arguments = request
        .get("args")
        .filter(|a| a.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let finished = state.clone();
    let inner = Call::nested(
        state.origin,
        name,
        arguments,
        Box::new(move |text| {
            // WebKit expects every reply handler to be called, even after the program ended.
            if finished.finished.get() {
                return reply_with(
                    &reply,
                    &json!({ "error": true, "text": "the program has ended" }),
                );
            }
            let (contents, failed) = super::requests::parse_tool_result(&text);
            let mut texts = Vec::new();
            let mut images = 0;
            for content in contents {
                match content {
                    Content::Text(text) => texts.push(unwrap_untrusted(&text)),
                    Content::Jpeg(_) => images += 1,
                }
            }
            let mut joined = texts.join("\n");
            if images > 0 {
                let _ = write!(joined, "\n({images} image(s) not passed to the program)");
            }
            reply_with(&reply, &json!({ "error": failed, "text": joined }));
        }),
    );
    super::exec::run(inner);
}

pub(super) fn run(call: Call) {
    let session = call.session;
    if PROGRAMS.with(|all| all.borrow().contains_key(&session)) {
        return call.finish(Err(
            "another program is still running in this conversation".into()
        ));
    }
    let Some(code) = call.arguments["code"].as_str().map(str::to_owned) else {
        return call.finish(Err("code is required".into()));
    };
    let timeout = call.arguments["timeout"]
        .as_f64()
        .unwrap_or(DEFAULT_TIMEOUT)
        .clamp(1.0, MAX_TIMEOUT);
    let Some(mtm) = MainThreadMarker::new() else {
        return call.finish(Err("not on the main thread".into()));
    };
    let state = Rc::new(State {
        origin: call.origin(),
        calls: Cell::new(0),
        finished: Cell::new(false),
    });
    let handler: Retained<Handler> = {
        let this = Handler::alloc(mtm).set_ivars(state.clone());
        // SAFETY: NSObject's init on a freshly allocated instance with ivars set.
        unsafe { msg_send![super(this), init] }
    };
    // SAFETY: Builds a configuration with a non-persistent store and the reply handler in the page
    // world. The private preference is a WKPreferences key set to NSNumber (BOOL) via setValue:forKey:.
    let web_view = unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        // The CSP does not cover WebRTC, whose ICE servers would be reached without a request.
        configuration.preferences().setValue_forKey(
            Some(&NSNumber::new_bool(false)),
            &NSString::from_str("peerConnectionEnabled"),
        );
        configuration
            .userContentController()
            .addScriptMessageHandlerWithReply_contentWorld_name(
                ProtocolObject::from_ref(&*handler),
                &WKContentWorld::pageWorld(mtm),
                &NSString::from_str(HANDLER_NAME),
            );
        let web_view = WKWebView::initWithFrame_configuration(
            WKWebView::alloc(mtm),
            NSRect::ZERO,
            &configuration,
        );
        web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*handler)));
        web_view.loadHTMLString_baseURL(&NSString::from_str(PAGE), None);
        web_view
    };
    let call = Rc::new(Cell::new(Some(call)));
    PROGRAMS.with(|all| {
        all.borrow_mut().insert(
            session,
            Program {
                web_view: web_view.clone(),
                state: state.clone(),
                call: call.clone(),
            },
        );
    });
    // The handler must live as long as the program; the controller keeps it.
    drop(handler);
    let timed_out = call.clone();
    let timeout_state = state.clone();
    after(timeout, move || {
        if let Some(call) = timed_out.take() {
            let calls = timeout_state.calls.get();
            release(session);
            call.finish(Err(format!(
                "the program did not finish within {timeout} s ({calls} tool call(s) made); pass a longer timeout (at most {MAX_TIMEOUT}) or do less per run"
            )));
        }
    });
    when_ready(web_view, READY_ATTEMPTS, move |web_view| {
        let Some(web_view) = web_view else {
            let Some(call) = call.take() else { return };
            release(session);
            return call.finish(Err(
                "the program page could not be prepared without network access, so the program was not run".into(),
            ));
        };
        let body = format!("{PRELUDE}\n{code}\n{EPILOGUE}");
        execute(&web_view, &body, move |result| {
            let Some(call) = call.take() else { return };
            let calls = state.calls.get();
            release(session);
            call.finish(program_result(result, calls));
        });
    });
}

fn program_result(result: Result<Value, String>, calls: u32) -> Result<Vec<Content>, String> {
    let value = result?;
    let mut log = value["log"].as_array().map_or_default(|lines| {
        lines
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    });
    if log.chars().count() > MAX_LOG_CHARS {
        log = log.chars().take(MAX_LOG_CHARS).collect();
        log.push_str("\n… (cut)");
    }
    if let Some(error) = value["error"].as_str() {
        return Err(format!(
            "the program threw: {error}\n(tool calls made: {calls})\nconsole:\n{log}"
        ));
    }
    let text = json!({ "result": value["result"], "tool_calls": calls, "console": log });
    Ok(vec![Content::Text(
        serde_json::to_string_pretty(&text).unwrap_or_default(),
    )])
}

/// Waits until the empty page (with its CSP) has loaded without peer connections; `None` when it
/// does not within `left` checks.
fn when_ready(
    web_view: Retained<WKWebView>,
    left: u32,
    f: impl FnOnce(Option<Retained<WKWebView>>) + 'static,
) {
    let target = web_view.clone();
    let check = "JSON.stringify({ ok: document.documentElement?.dataset.ready === '1' && typeof RTCPeerConnection === 'undefined' && typeof webkitRTCPeerConnection === 'undefined' })";
    // SAFETY: On the main thread; only obtains the page world.
    let world = unsafe { WKContentWorld::pageWorld(MainThreadMarker::from(&*target)) };
    super::exec::evaluate(&target, check, &world, move |result| {
        if result == Ok(Value::Bool(true)) {
            f(Some(web_view));
        } else if left == 0 {
            f(None);
        } else {
            after(READY_INTERVAL, move || when_ready(web_view, left - 1, f));
        }
    });
}

fn execute(web_view: &WKWebView, body: &str, done: impl FnOnce(Result<Value, String>) + 'static) {
    if super::exec::shows_internal_page(web_view) {
        return done(Err(super::exec::INTERNAL_PAGE.into()));
    }
    let mtm = MainThreadMarker::from(web_view);
    let Some(pending) = super::exec::in_flight(web_view, done) else {
        return;
    };
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with a result or nil and an error or nil.
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        let text = result
            .and_then(|r| r.downcast_ref::<NSString>())
            .map(ToString::to_string);
        let result = match (text, error) {
            (Some(text), _) => serde_json::from_str(&text)
                .map_err(|_| "the program returned something that is not JSON".to_owned()),
            (None, error) => {
                parse_result(None, error).and(Err("the program did not return".to_owned()))
            }
        };
        super::exec::complete(&pending, result);
    });
    // SAFETY: Passes the function body, no arguments, the main frame (nil), the page world and a correctly typed handler.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(body),
            None,
            None,
            &WKContentWorld::pageWorld(mtm),
            Some(&completion),
        );
    }
}

/// Read-only facts about Noctis and this conversation's permissions.
pub(super) fn browser_config(call: Call) {
    let folder = super::requests::work_folder(&call)
        .ok()
        .map(|p| p.display().to_string());
    let facts = with_session(call.session, |session| {
        let space = crate::space::get(session.space());
        let exceptions = space.as_ref().map_or(0, |s| {
            crate::content_blocker::exceptions_of(&s.profile).len()
        });
        let name = space.map_or_else(String::new, |s| s.name);
        json!({
            "noctis_version": env!("CARGO_PKG_VERSION"),
            "webkit_safari_version": crate::webkit::safari_version(),
            "content_blocking": {
                "enabled": crate::content_blocker::enabled(),
                "filter_lists_loaded": crate::content_filters::rule_lists().len(),
                "sites_not_blocked_in_space": exceptions,
            },
            "cookie_banner_rejection": crate::window::cookie_consent::enabled(),
            "agent": {
                "space": name,
                "kind": format!("{:?}", session.kind),
                "operate_without_asking": session.auto_approve,
                "temporary_profile": crate::profile::is_temporary(),
                "confirmation": if crate::window::settings::agent_confirms_risky_only() {
                    "Reads are never confirmed. Ordinary page actions are not confirmed (the user chose to confirm only hard-to-undo actions); possibly irreversible actions, non-GET fetch, file uploads, cookies, heap snapshots, network mocks, init scripts and scripts that may reach data or act are confirmed every time."
                } else {
                    "Reads are never confirmed. Page actions are confirmed once per site unless operating without asking; possibly irreversible actions, non-GET fetch, file uploads, cookies, heap snapshots, network mocks, init scripts and scripts that may reach data or act are confirmed every time."
                },
                "working_folder": folder,
            },
        })
    });
    match facts {
        Some(facts) => call.text(&facts),
        None => call.finish(Err("this session has ended".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_untrusted_results() {
        let wrapped = noctis_agent::mcp::mark_untrusted("{\"a\":1}");
        assert_eq!(unwrap_untrusted(&wrapped), "{\"a\":1}");
        assert_eq!(unwrap_untrusted("plain"), "plain");
    }

    #[test]
    fn reports_program_errors_with_the_console() {
        let value = json!({ "error": "boom", "log": ["a", "b"] });
        let error = program_result(Ok(value), 2).expect_err("error");
        assert!(error.contains("boom") && error.contains("a\nb"), "{error}");
    }
}
