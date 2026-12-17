// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Developer tools: devtools_command, network_mock, har_export, emulate.
//!
//! Connects the tab's Web Inspector without a window (private API, see
//! `webkit::connect_inspector_frontend`) and sends inspector protocol messages by
//! calling `scripts::DEVTOOLS` inside the inspector frontend. Viewport size uses responsive design
//! mode; the user agent uses WKWebView's customUserAgent. Changes made by an agent are reverted
//! when its session closes (or an external agent disconnects).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSError, NSString, NSTimer};
use objc2_web_kit::{WKContentWorld, WKWebView};
use serde_json::{Value, json};

use super::exec::{Call, parse_result};
use super::{SessionId, with_session};
use crate::cocoa::WebViewExt;
use crate::scripts::{self, Appearance, DevtoolsCall, MockSpec};
use crate::window::responsive::{ViewportRequest, device_names};
use crate::window::{AgentTab, WindowController, all_controllers};

/// Inspector connection polling interval (seconds) and attempt count.
const CONNECT_INTERVAL: f64 = 0.1;
const CONNECT_ATTEMPTS: u32 = 30;

/// Timeout for one connection probe, in seconds.
const PROBE_TIMEOUT: f64 = 0.5;

const HAR_FOLDER: &str = "har";

/// What a session changed in a tab, to revert later.
#[derive(Default, Clone, Copy)]
struct Changed {
    /// Reverts mocks and appearance, and closes the inspector unless it was shown.
    inspector: bool,
    viewport: bool,
    user_agent: bool,
}

thread_local! {
    /// Per session: tab value → what was changed.
    static CHANGED: RefCell<HashMap<SessionId, HashMap<u64, Changed>>> = RefCell::new(HashMap::new());
}

fn mark(session: SessionId, key: u64, change: impl FnOnce(&mut Changed)) {
    CHANGED.with(|all| {
        change(
            all.borrow_mut()
                .entry(session)
                .or_default()
                .entry(key)
                .or_default(),
        );
    });
}

pub(super) fn release(session: SessionId) {
    let Some(tabs) = CHANGED.with(|all| all.borrow_mut().remove(&session)) else {
        return;
    };
    for (key, changed) in tabs {
        let Some((controller, tab)) = find_tab(key) else {
            continue;
        };
        if changed.viewport {
            let _ = controller.emulate_viewport(tab.id, None);
        }
        if changed.user_agent {
            // SAFETY: Passing nil restores the default user agent.
            unsafe { tab.web_view.setCustomUserAgent(None) };
        }
        if changed.inspector {
            let web_view = tab.web_view.clone();
            if let Some(frontend) = crate::webkit::connect_inspector_frontend(&web_view) {
                call_frontend(&frontend, &DevtoolsCall::Reset, move |_| {
                    crate::webkit::close_hidden_inspector(&web_view);
                });
            }
        }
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

/// Calls a function inside the inspector frontend, injecting the script first if needed.
fn call_frontend(
    frontend: &WKWebView,
    call: &DevtoolsCall,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let script = scripts::DEVTOOLS;
    let expression = scripts::devtools_call(call);
    let body = format!(
        "if (!window.__noctisDevtools) {{\n{script}\n}}\n\
         try {{ return JSON.stringify({{ ok: await {expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }}"
    );
    let mtm = MainThreadMarker::from(frontend);
    // SAFETY: On the main thread; only obtains the page world.
    let world = unsafe { WKContentWorld::pageWorld(mtm) };
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit calls this on the main thread with a result (or nil) and an error (or nil).
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        done(parse_result(result, error));
    });
    // SAFETY: Passes a function body, no arguments, the main frame (nil), a world and a correctly typed completion handler.
    unsafe {
        frontend.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&body),
            None,
            None,
            &world,
            Some(&completion),
        );
    }
}

fn with_inspector(
    session: SessionId,
    key: u64,
    web_view: &WKWebView,
    done: impl FnOnce(Result<Retained<WKWebView>, String>) + 'static,
) {
    let Some(frontend) = crate::webkit::connect_inspector_frontend(web_view) else {
        return done(Err(
            "the web inspector is not available on this macOS".into()
        ));
    };
    mark(session, key, |c| c.inspector = true);
    wait_ready(frontend, CONNECT_ATTEMPTS, Box::new(done));
}

fn wait_ready(
    frontend: Retained<WKWebView>,
    left: u32,
    done: Box<dyn FnOnce(Result<Retained<WKWebView>, String>)>,
) {
    // Calls right after connecting may never return, so each probe has a timeout and is retried.
    let target = frontend.clone();
    let state = std::rc::Rc::new(Cell::new(Some((frontend, done))));
    let answered = state.clone();
    call_frontend(&target, &DevtoolsCall::Ready, move |result| {
        let Some((frontend, done)) = answered.take() else {
            return;
        };
        if result == Ok(Value::Bool(true)) {
            done(Ok(frontend));
        } else {
            retry(frontend, left, done);
        }
    });
    let block = RcBlock::new(move |_timer: std::ptr::NonNull<NSTimer>| {
        if let Some((frontend, done)) = state.take() {
            retry(frontend, left, done);
        }
    });
    // SAFETY: On the main thread; creates a one-shot timer that owns the block.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(PROBE_TIMEOUT, false, &block);
    }
}

fn retry(
    frontend: Retained<WKWebView>,
    left: u32,
    done: Box<dyn FnOnce(Result<Retained<WKWebView>, String>)>,
) {
    if left == 0 {
        return done(Err("the web inspector did not start".into()));
    }
    let pending = Cell::new(Some((frontend, done)));
    let block = RcBlock::new(move |_timer: std::ptr::NonNull<NSTimer>| {
        if let Some((frontend, done)) = pending.take() {
            wait_ready(frontend, left - 1, done);
        }
    });
    // SAFETY: On the main thread; creates a one-shot timer that owns the block.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CONNECT_INTERVAL, false, &block);
    }
}

/// Confirmation reason for devtools_command methods touching cookies, storage or script execution; `None` otherwise.
pub(super) fn command_reason(call: &Call) -> Option<String> {
    let method = call.arguments["method"].as_str().unwrap_or_default();
    let sensitive = [
        "Runtime.",
        "Debugger.",
        "DOMStorage.",
        "IndexedDB.",
        "Storage.",
    ]
    .iter()
    .any(|prefix| method.starts_with(prefix))
        || method.contains("Cookie");
    sensitive.then(|| {
        format!("Web インスペクタの命令 {method} の実行（Cookie・保存データを読み書きしたり、スクリプトを動かしたりできます）")
    })
}

pub(super) fn run_action(call: Call, controller: &WindowController, tab: &AgentTab) {
    let key = tab.id.raw();
    let tool = call.tool.clone();
    match tool.as_str() {
        "devtools_command" => {
            let command = DevtoolsCall::Command {
                method: call.arguments["method"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                params: call
                    .arguments
                    .get("params")
                    .cloned()
                    .unwrap_or_else(|| json!({})),
            };
            with_frontend_call(call, key, &tab.web_view, command);
        }
        "network_mock" => {
            let action = call.arguments["action"]
                .as_str()
                .unwrap_or("list")
                .to_owned();
            let arguments = &call.arguments;
            let optional = |name: &str| arguments[name].as_str().map(str::to_owned);
            let request = match action.as_str() {
                "add" => DevtoolsCall::AddMock(MockSpec {
                    url: optional("url").unwrap_or_default(),
                    method: optional("method"),
                    status: arguments["status"]
                        .as_u64()
                        .and_then(|s| u16::try_from(s).ok()),
                    content_type: optional("content_type"),
                    headers: super::requests::string_map(&arguments["headers"]),
                    body: optional("body"),
                    block: arguments["block"] == true,
                }),
                "remove" => DevtoolsCall::RemoveMock {
                    id: optional("id").unwrap_or_default(),
                },
                "clear" => DevtoolsCall::ClearMocks,
                "list" => DevtoolsCall::ListMocks,
                other => {
                    return call.finish(Err(format!(
                        "unknown action {other}; use add, remove, list or clear"
                    )));
                }
            };
            if action == "add" && !call.arguments["url"].is_string() {
                return call.finish(Err("add needs url (a regular expression)".into()));
            }
            with_frontend_call(call, key, &tab.web_view, request);
        }
        "emulate" => emulate(call, controller, tab),
        other => call.finish(Err(format!("unknown action {other}"))),
    }
}

fn with_frontend_call(call: Call, key: u64, web_view: &WKWebView, request: DevtoolsCall) {
    with_inspector(
        call.session,
        key,
        web_view,
        move |frontend| match frontend {
            Ok(frontend) => {
                call_frontend(&frontend, &request, move |result| match result {
                    Ok(value) => call.text(&value),
                    Err(message) => call.finish(Err(message)),
                });
            }
            Err(message) => call.finish(Err(message)),
        },
    );
}

fn emulate(call: Call, controller: &WindowController, tab: &AgentTab) {
    let key = tab.id.raw();
    let session = call.session;
    let arguments = call.arguments.clone();
    if arguments["reset"] == true {
        let _ = controller.emulate_viewport(tab.id, None);
        // SAFETY: Passing nil restores the default user agent.
        unsafe { tab.web_view.setCustomUserAgent(None) };
        let reset = DevtoolsCall::Appearance(Appearance {
            color_scheme: Some(None),
            media: Some(None),
        });
        return with_frontend_call(call, key, &tab.web_view, reset);
    }
    let mut done = Vec::new();
    let wants_viewport = ["device", "width", "height", "scale", "mobile"]
        .iter()
        .any(|name| !arguments[*name].is_null());
    if arguments["viewport"] == "off" {
        let _ = controller.emulate_viewport(tab.id, None);
        done.push("viewport reset".to_owned());
    } else if wants_viewport {
        let request = ViewportRequest {
            device: arguments["device"].as_str().map(str::to_owned),
            width: arguments["width"].as_f64(),
            height: arguments["height"].as_f64(),
            scale: arguments["scale"].as_f64(),
            mobile: arguments["mobile"].as_bool(),
        };
        if let Err(message) = controller.emulate_viewport(tab.id, Some(&request)) {
            return call.finish(Err(message));
        }
        mark(session, key, |c| c.viewport = true);
        done.push("viewport set".to_owned());
    }
    if let Some(agent) = arguments["user_agent"].as_str() {
        let value = (!agent.is_empty()).then(|| NSString::from_str(agent));
        // SAFETY: Passes the user agent string, or nil (when empty) to restore the default.
        unsafe { tab.web_view.setCustomUserAgent(value.as_deref()) };
        tab.web_view.reload_page();
        mark(session, key, |c| c.user_agent = true);
        done.push("user agent set (the page was reloaded)".to_owned());
    }
    // Absent or null leaves the setting unchanged.
    let change = |name: &str| arguments[name].as_str().map(|v| Some(v.to_owned()));
    let appearance = DevtoolsCall::Appearance(Appearance {
        color_scheme: change("color_scheme"),
        media: change("media"),
    });
    let wants_appearance = !arguments["color_scheme"].is_null() || !arguments["media"].is_null();
    if !wants_appearance {
        if done.is_empty() {
            return call.finish(Err(format!(
                "nothing to emulate; pass device ({}) or width/height, user_agent, color_scheme, media, or reset",
                device_names().join(", ")
            )));
        }
        return call.text(&json!({ "done": done }));
    }
    with_inspector(
        session,
        key,
        &tab.web_view,
        move |frontend| match frontend {
            Ok(frontend) => {
                call_frontend(&frontend, &appearance, move |result| match result {
                    Ok(_) => {
                        done.push("appearance set".to_owned());
                        call.text(&json!({ "done": done }));
                    }
                    Err(message) => call.finish(Err(message)),
                });
            }
            Err(message) => call.finish(Err(message)),
        },
    );
}

/// har_export (read-only), saved to har/ in the working folder. Traffic before the inspector
/// connects is not recorded, so the first call only reports that recording started.
pub(super) fn har_export(call: Call, tab: &AgentTab) {
    let key = tab.id.raw();
    let session = call.session;
    let first = CHANGED.with(|all| {
        !all.borrow()
            .get(&session)
            .and_then(|tabs| tabs.get(&key))
            .is_some_and(|c| c.inspector)
    });
    let filter = call.arguments["filter"].as_str().map(str::to_owned);
    let host = tab
        .web_view
        .url()
        .and_then(|u| u.host())
        .map_or_else(|| "page".to_owned(), |h| h.to_string());
    with_inspector(session, key, &tab.web_view, move |frontend| {
        let frontend = match frontend {
            Ok(frontend) => frontend,
            Err(message) => return call.finish(Err(message)),
        };
        if first {
            return call.text(&json!({
                "recording": true,
                "message": "Started recording this tab's network traffic now. Reproduce the requests (for example reload the page), then call har_export again.",
            }));
        }
        call_frontend(&frontend, &DevtoolsCall::Har { filter }, move |result| {
            let value = match result {
                Ok(value) => value,
                Err(message) => return call.finish(Err(message)),
            };
            match save_har(&call, &host, value["har"].as_str().unwrap_or_default()) {
                Ok(path) => call.text(&json!({
                    "saved": path.display().to_string(),
                    "entries": value["entries"],
                })),
                Err(message) => call.finish(Err(message)),
            }
        });
    });
}

fn save_har(call: &Call, host: &str, har: &str) -> Result<PathBuf, String> {
    let space = with_session(call.session, |s| s.space().to_owned())
        .ok_or_else(|| "this session has ended".to_owned())?;
    let name = crate::space::get(&space).map_or_else(String::new, |s| s.name);
    let folder = crate::window::space_terminal::space_directory(&space, &name)
        .ok_or_else(|| "the working folder is not available".to_owned())?
        .join(HAR_FOLDER);
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let safe: String = host
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = folder.join(format!("{safe}-{stamp}.har"));
    std::fs::write(&path, har).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}
