// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 開発者向けのツール（devtools_command・network_mock・har_export・emulate）。
//!
//! タブの Web インスペクタを窓を出さずにつなぎ（非公開 API。`webkit::connect_inspector_frontend`）、
//! インスペクタの画面の中で `devtools.js` の関数を呼んで、インスペクタのプロトコルを送る。
//! 画面の大きさはレスポンシブデザインモード、User Agent は WKWebView の customUserAgent で変える。
//! エージェントが変えたもの（モック・外観・画面の大きさ・User Agent）は、セッションを閉じたとき
//! （外部のエージェントは接続が切れたとき）に元に戻す。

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
use crate::window::responsive::{ViewportRequest, device_names};
use crate::window::{AgentTab, WindowController, all_controllers};

/// インスペクタの画面に入れる関数
const DEVTOOLS_SCRIPT: &str = include_str!("devtools.js");

/// インスペクタがつながるのを待つ間隔（秒）と回数
const CONNECT_INTERVAL: f64 = 0.1;
const CONNECT_ATTEMPTS: u32 = 30;

/// つながったかを 1 回確かめるときの、答えを待つ上限（秒）
const PROBE_TIMEOUT: f64 = 0.5;

/// HAR を保存する、作業フォルダの中のフォルダ
const HAR_FOLDER: &str = "har";

/// セッションが変えたタブで、元に戻すもの
#[derive(Default, Clone, Copy)]
struct Changed {
    /// インスペクタをつないだ（モック・外観を戻し、窓を出していなければ閉じる）
    inspector: bool,
    /// レスポンシブデザインモードにした
    viewport: bool,
    /// User Agent を変えた
    user_agent: bool,
}

thread_local! {
    /// セッションごとの、変えたタブ（タブの値 → 変えたもの）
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

/// セッションを閉じた（接続が切れた）。変えたものを元に戻す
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
            // SAFETY: nil を渡して既定の User Agent に戻すだけ
            unsafe { tab.web_view.setCustomUserAgent(None) };
        }
        if changed.inspector {
            let web_view = tab.web_view.clone();
            if let Some(frontend) = crate::webkit::connect_inspector_frontend(&web_view) {
                call_frontend(&frontend, "reset", &json!({}), move |_| {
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

/// インスペクタの画面の中で関数を呼ぶ（入っていなければ先に入れる）
fn call_frontend(
    frontend: &WKWebView,
    function: &str,
    arguments: &Value,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let body = format!(
        "if (!window.__noctisDevtools) {{\n{DEVTOOLS_SCRIPT}\n}}\n\
         try {{ return JSON.stringify({{ ok: await window.__noctisDevtools[{name}]({arguments}) }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }}",
        name = Value::String(function.to_owned()),
    );
    let mtm = MainThreadMarker::from(frontend);
    // SAFETY: メインスレッドで、ページの world を取り出すだけ
    let world = unsafe { WKContentWorld::pageWorld(mtm) };
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit がメインスレッドで、結果（または nil）とエラー（または nil）を渡して呼ぶ
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        done(parse_result(result, error));
    });
    // SAFETY: 関数の本体、引数なし、メインフレーム（nil）、world、型の合った完了ハンドラを渡すだけ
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

/// タブのインスペクタをつなぎ、使えるようになってから `done` を呼ぶ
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
    // つないだ直後は呼び出しが返ってこないことがあるので、1 回ごとに上限を設け、超えたらやり直す
    let target = frontend.clone();
    let state = std::rc::Rc::new(Cell::new(Some((frontend, done))));
    let answered = state.clone();
    call_frontend(&target, "ready", &json!({}), move |result| {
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
    // SAFETY: メインスレッドで、1 回だけ動くタイマーを作るだけ（ブロックはタイマーが持つ）
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(PROBE_TIMEOUT, false, &block);
    }
}

/// 少し待ってから、もう一度確かめる（回数を使い切ったらエラー）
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
    // SAFETY: メインスレッドで、1 回だけ動くタイマーを作るだけ（ブロックはタイマーが持つ）
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CONNECT_INTERVAL, false, &block);
    }
}

/// devtools_command で尋ねる理由（Cookie・保存データ・スクリプトの実行に触れる命令。ほかは None）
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

/// 確認を通った devtools_command・network_mock・emulate を実行する
pub(super) fn run_action(call: Call, controller: &WindowController, tab: &AgentTab) {
    let key = tab.id.raw();
    let tool = call.tool.clone();
    match tool.as_str() {
        "devtools_command" => {
            let arguments = json!({
                "method": call.arguments["method"],
                "params": call.arguments.get("params").cloned().unwrap_or_else(|| json!({})),
            });
            with_frontend_call(call, key, &tab.web_view, "command", arguments);
        }
        "network_mock" => {
            let action = call.arguments["action"]
                .as_str()
                .unwrap_or("list")
                .to_owned();
            let (function, arguments) = match action.as_str() {
                "add" => ("addMock", call.arguments.clone()),
                "remove" => ("removeMock", json!({ "id": call.arguments["id"] })),
                "clear" => ("clearMocks", json!({})),
                "list" => ("listMocks", json!({})),
                other => {
                    return call.finish(Err(format!(
                        "unknown action {other}; use add, remove, list or clear"
                    )));
                }
            };
            if action == "add" && !call.arguments["url"].is_string() {
                return call.finish(Err("add needs url (a regular expression)".into()));
            }
            with_frontend_call(call, key, &tab.web_view, function, arguments);
        }
        "emulate" => emulate(call, controller, tab),
        other => call.finish(Err(format!("unknown action {other}"))),
    }
}

/// インスペクタをつないでから関数を呼び、結果を返す
fn with_frontend_call(
    call: Call,
    key: u64,
    web_view: &WKWebView,
    function: &str,
    arguments: Value,
) {
    let function = function.to_owned();
    with_inspector(
        call.session,
        key,
        web_view,
        move |frontend| match frontend {
            Ok(frontend) => {
                call_frontend(
                    &frontend,
                    &function,
                    &arguments,
                    move |result| match result {
                        Ok(value) => call.text(&value),
                        Err(message) => call.finish(Err(message)),
                    },
                );
            }
            Err(message) => call.finish(Err(message)),
        },
    );
}

/// emulate（画面の大きさ・User Agent・外観・CSS のメディア）
fn emulate(call: Call, controller: &WindowController, tab: &AgentTab) {
    let key = tab.id.raw();
    let session = call.session;
    let arguments = call.arguments.clone();
    if arguments["reset"] == true {
        let _ = controller.emulate_viewport(tab.id, None);
        // SAFETY: nil を渡して既定の User Agent に戻すだけ
        unsafe { tab.web_view.setCustomUserAgent(None) };
        let reset = json!({ "color_scheme": null, "media": null });
        return with_frontend_call(call, key, &tab.web_view, "appearance", reset);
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
        // SAFETY: User Agent の文字列（空なら nil で既定に戻す）を渡すだけ
        unsafe { tab.web_view.setCustomUserAgent(value.as_deref()) };
        tab.web_view.reload_page();
        mark(session, key, |c| c.user_agent = true);
        done.push("user agent set (the page was reloaded)".to_owned());
    }
    let appearance =
        json!({ "color_scheme": arguments["color_scheme"], "media": arguments["media"] });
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
    let mut appearance = appearance;
    // null は「変えない」なので外す
    if let Some(map) = appearance.as_object_mut() {
        map.retain(|_, v| !v.is_null());
    }
    with_inspector(
        session,
        key,
        &tab.web_view,
        move |frontend| match frontend {
            Ok(frontend) => {
                call_frontend(
                    &frontend,
                    "appearance",
                    &appearance,
                    move |result| match result {
                        Ok(_) => {
                            done.push("appearance set".to_owned());
                            call.text(&json!({ "done": done }));
                        }
                        Err(message) => call.finish(Err(message)),
                    },
                );
            }
            Err(message) => call.finish(Err(message)),
        },
    );
}

/// har_export（読み取り。作業フォルダの har/ に保存する）。
/// インスペクタをつなぐ前の通信は記録されないので、初めての呼び出しでは記録を始めたことだけを返す
pub(super) fn har_export(call: Call, tab: &AgentTab) {
    let key = tab.id.raw();
    let session = call.session;
    let first = CHANGED.with(|all| {
        !all.borrow()
            .get(&session)
            .and_then(|tabs| tabs.get(&key))
            .is_some_and(|c| c.inspector)
    });
    let filter = call.arguments["filter"].clone();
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
        call_frontend(
            &frontend,
            "har",
            &json!({ "filter": filter }),
            move |result| {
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
            },
        );
    });
}

/// HAR を作業フォルダの har/ に保存する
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
