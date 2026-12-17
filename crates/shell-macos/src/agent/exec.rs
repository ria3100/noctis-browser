// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ツールの実行（メインスレッド）。
//!
//! タブはすべて [`SessionScope`](noctis_agent::scope::SessionScope) を通して引き、
//! セッションのスペースのタブでなければ「知らないタブ」として扱う。
//! ページの中のスクリプトは、ページから見えない WKContentWorld で動かす。

use std::cell::{Cell, OnceCell};
use std::ptr::NonNull;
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
use crate::window::{AgentTab, WindowController, all_controllers, front_controller};

/// ページの中で使う関数（ページから見えない world に入れる）
const PAGE_SCRIPT: &str = include_str!("page.js");

/// エージェントのスクリプトを動かす WKContentWorld の名前
const CONTENT_WORLD: &str = "noctis-agent";

/// 読み込みを待つ上限（秒）
pub(super) const LOAD_TIMEOUT: f64 = 15.0;

/// 待つときに確かめる間隔（秒）
const POLL_INTERVAL: f64 = 0.25;

/// page_text が返す文字数の既定値
const DEFAULT_TEXT_CHARS: u64 = 20_000;

/// スクリーンショットの横幅（ピクセル）
const SCREENSHOT_WIDTH: f64 = 1280.0;

/// スクリーンショットの JPEG の画質（0〜1）
const SCREENSHOT_QUALITY: f64 = 0.7;

/// 履歴の件数の既定値と上限
const DEFAULT_HISTORY_LIMIT: u64 = 20;
const MAX_HISTORY_LIMIT: u64 = 200;

thread_local! {
    static WORLD: OnceCell<Retained<WKContentWorld>> = const { OnceCell::new() };
}

/// 呼び出しへの返答の送り先（MCP の返答の JSON の文字列を渡す）
pub(super) enum Reply {
    /// エージェントとの接続へ送る
    Channel(mpsc::Sender<String>),
    /// まとめて呼ぶ操作（batch）の中の呼び出し。終わったら関数に渡す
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

/// ツールの結果
pub(super) type Outcome = Result<Vec<Content>, String>;

/// 1 回の呼び出し。終わったら記録を残して返答する
pub(super) struct Call {
    pub(super) session: SessionId,
    id: Value,
    pub(super) tool: String,
    pub(super) arguments: Value,
    reply: Reply,
}

impl Call {
    /// batch の中の 1 回の呼び出し（返答は `done` に渡す）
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
            // batch の中身は、それぞれの呼び出しで包んである
            Ok(contents) if self.tool == "batch" => mcp::tool_result(&self.id, &contents, false),
            Ok(contents) => {
                // 結果にはページの題名や本文など Web から来た文字が入るので、信頼できない内容として包む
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

/// ツールを実行する（server からメインスレッドで呼ばれる）
pub(super) fn call(session: SessionId, id: Value, name: &str, arguments: Value, reply: Reply) {
    run(Call {
        session,
        id,
        tool: name.to_owned(),
        arguments,
        reply,
    });
}

/// 呼び出しを実行する（batch の中の呼び出しもここを通る）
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

/// 対象のタブを決めてから `f` を呼ぶ。tab を省いたら、最後に使ったタブか、ユーザーが見ているタブ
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

/// tab を省いたときのタブ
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
            // 識別子を渡しておく（list_tabs と同じ識別子になる）
            session.scope.handle_for(tab.id.raw(), tab.space.as_deref());
            Ok(tab.id.raw())
        }
        None => Err("no tab specified; call list_tabs and pass a tab id".into()),
    }
}

/// タブの値から、そのタブとウィンドウを探す
fn find_tab(key: u64) -> Option<(Retained<WindowController>, AgentTab)> {
    all_controllers().into_iter().find_map(|controller| {
        let tab = controller
            .agent_tabs()
            .into_iter()
            .find(|tab| tab.id.raw() == key)?;
        Some((controller, tab))
    })
}

/// ページを読むツール（タブが決まった後）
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
            run_page_function(&web_view, "snapshot()", move |result| match result {
                Ok(value) => {
                    let text = format!(
                        "Title: {}\nURL: {}\n\n{}",
                        value["title"].as_str().unwrap_or_default(),
                        value["url"].as_str().unwrap_or_default(),
                        value["outline"].as_str().unwrap_or_default()
                    );
                    call.finish(Ok(vec![Content::Text(text)]));
                }
                Err(message) => call.finish(Err(message)),
            });
        }),
        "page_text" => {
            let max = call.arguments["max_chars"]
                .as_u64()
                .unwrap_or(DEFAULT_TEXT_CHARS);
            when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
                run_page_function(
                    &web_view,
                    &format!("text({max})"),
                    move |result| match result {
                        Ok(value) => call.text(&value),
                        Err(message) => call.finish(Err(message)),
                    },
                );
            });
        }
        "page_selection" => {
            run_page_function(&web_view, "selection()", move |result| match result {
                Ok(value) => call.text(&value),
                Err(message) => call.finish(Err(message)),
            });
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

/// エージェントが操作を始めた・終えたタブ（表示中のタブの下に重ねる・元に戻す）
pub(super) fn set_operating(key: u64, operating: bool) {
    if let Some((controller, tab)) = find_tab(key) {
        controller.set_agent_operating(tab.id, operating);
    }
}

/// 確認に使うサイト（オリジン）。http・https のページでなければ None（守るサイトがない）
fn site_of(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

/// エージェントが開いてよい URL（http・https だけ。ほかのアプリを開く URL などは断る）
fn web_url(call: &Call) -> Result<url::Url, String> {
    let text = call.arguments["url"].as_str().unwrap_or_default();
    let url = url::Url::parse(text).map_err(|_| format!("not a valid URL: {text}"))?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err("only http and https URLs can be opened".into())
    }
}

/// タブを操作するツール。タブを押さえ、サイトでの操作の確認を通ってから実行する
#[expect(
    clippy::needless_pass_by_value,
    reason = "with_tab に渡す関数の形をそろえる"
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
    // 取り消せない操作の恐れがあるかを先に調べ、あれば理由を付けて尋ねる
    let check = match call.tool.as_str() {
        "click" | "type" | "select_option" | "press_key" => {
            let submit = match call.tool.as_str() {
                "type" => call.arguments["submit"] == true,
                "press_key" => call.arguments["key"] == "Enter",
                _ => false,
            };
            Some(format!(
                "risk({}, {}, {submit})",
                Value::String(call.tool.clone()),
                Value::String(
                    call.arguments["ref"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned()
                ),
            ))
        }
        _ => None,
    };
    match call.tool.as_str() {
        // GET・HEAD は読み取りと同じく尋ねない。ほかは送る中身を見せて毎回尋ねる
        "fetch" => {
            return match super::requests::fetch_reason(&call) {
                None => run_action(call, key),
                Some(reason) => approve_action(call, key, site.as_deref(), Some(reason)),
            };
        }
        // Cookie・保存データ・スクリプトに触れる命令は毎回尋ねる。ほかはサイトごとの確認
        "devtools_command" => {
            let reason = super::devtools::command_reason(&call);
            return approve_action(call, key, site.as_deref(), reason);
        }
        // 渡すファイルを先に確かめ、名前を見せて毎回尋ねる
        "upload_file" => {
            return match super::requests::upload_reason(&call) {
                Ok(reason) => approve_action(call, key, site.as_deref(), Some(reason)),
                Err(message) => call.finish(Err(message)),
            };
        }
        _ => {}
    }
    if let Some(expression) = check {
        run_page_function(&tab.web_view, &expression, move |result| {
            // 調べられなかったとき（要素が消えたなど）は、操作のほうでエラーになるのでそのまま進める
            let reason = result
                .ok()
                .and_then(|value| value["reason"].as_str().map(str::to_owned));
            approve_action(call, key, site.as_deref(), reason);
        });
    } else {
        let reason = (call.tool == "run_javascript")
            .then(|| script_risk(call.arguments["code"].as_str().unwrap_or_default()))
            .flatten();
        approve_action(call, key, site.as_deref(), reason);
    }
}

/// サイトでの操作の確認を通ってから実行する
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

/// ページのデータを読み出したり外部に送ったりできるスクリプトか（あれば確認の理由）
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
        .then(|| "Cookie や保存データを読んだり、外部と通信したりできるスクリプトの実行".to_owned())
}

/// チャットに添付したタブ（エージェントに渡す識別子と、題名・URL）
pub(super) struct AttachedTab {
    pub(super) handle: String,
    pub(super) title: String,
    pub(super) url: String,
}

/// タブをセッションに添付する（セッションのスペースのタブでなければ None）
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

/// 添付したタブを、エージェントへの発言に書き足す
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

/// 確認を通った操作を実行する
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
    let string =
        |name: &str| Value::String(call.arguments[name].as_str().unwrap_or_default().to_owned());
    let script = match call.tool.as_str() {
        "click" => Some(format!("actions.click({})", string("ref"))),
        "type" => Some(format!(
            "actions.type({}, {}, {})",
            string("ref"),
            string("text"),
            call.arguments["submit"] == true
        )),
        "press_key" => Some(format!("actions.pressKey({})", string("key"))),
        "select_option" => Some(format!(
            "actions.select({}, {})",
            string("ref"),
            string("value")
        )),
        "scroll" => Some(format!(
            "actions.scroll({}, {})",
            string("direction"),
            call.arguments["ref"]
                .as_str()
                .map_or("null".to_owned(), |r| Value::String(r.to_owned())
                    .to_string())
        )),
        _ => None,
    };
    if let Some(script) = script {
        let target = web_view.clone();
        run_page_function(&target, &script, move |result| match result {
            Ok(value) => settle(
                call,
                web_view,
                value["done"].as_str().unwrap_or("done").to_owned(),
            ),
            Err(message) => call.finish(Err(message)),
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

/// 操作のあと、ページが落ち着くのを待ってから結果を返す（読み込みが始まったら終わるまで待つ）
pub(super) fn settle(call: Call, web_view: Retained<WKWebView>, done: String) {
    // ページの変化が落ち着くのを待つ。移動で元のページが消えたらエラーになるが、そのまま読み込みを待つ
    let target = web_view.clone();
    run_page_function_async(&target, "settle()", move |_| {
        when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
            // 結果に新しいページの outline を付ける（エージェントが page_snapshot を呼び直さずに次へ進める）
            let target = web_view.clone();
            run_page_function(&target, "snapshot()", move |result| {
                let outline = if let Ok(value) = result {
                    format!(
                        "Title: {}\nURL: {}\n\n{}",
                        value["title"].as_str().unwrap_or_default(),
                        value["url"].as_str().unwrap_or_default(),
                        value["outline"].as_str().unwrap_or_default()
                    )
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
    });
}

/// 裏で新しいタブを開く（ユーザーが見ているタブは前のまま）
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
            // そのスペースのタブがあるウィンドウ、なければ手前の通常のウィンドウに開く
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

/// テキストが出るか、読み込みが終わるまで待つ
fn wait_for(call: Call, web_view: Retained<WKWebView>) {
    let timeout = call.arguments["timeout_ms"]
        .as_u64()
        .unwrap_or(10_000)
        .min(30_000);
    #[expect(clippy::cast_precision_loss, reason = "30000 以下の整数")]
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
    let script = format!("waitText({})", Value::String(text.clone()));
    run_page_function(&web_view.clone(), &script, move |result| match result {
        Ok(value) if value["found"] == json!(true) => call.text(&json!({ "found": true })),
        Ok(_) if remaining <= 0.0 => call.finish(Err(format!("timed out waiting for \"{text}\""))),
        Ok(_) => after(POLL_INTERVAL, move || {
            poll_text(call, web_view, text, remaining - POLL_INTERVAL);
        }),
        Err(message) => call.finish(Err(message)),
    });
}

/// 読み込みが終わってから（最長 `timeout` 秒待って）`f` を呼ぶ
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

/// `seconds` 秒後にメインスレッドで `f` を一度だけ呼ぶ
fn after(seconds: f64, f: impl FnOnce() + 'static) {
    let f = Cell::new(Some(f));
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
        if let Some(f) = f.take() {
            f();
        }
    });
    // SAFETY: ブロックはメインスレッドのランループで一度だけ呼ばれる。繰り返さないタイマーはランループが持つ
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block);
    }
}

/// page.js の関数を呼び、その戻り値（JSON）を渡す
pub(super) fn run_page_function(
    web_view: &WKWebView,
    expression: &str,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let script = format!(
        "{PAGE_SCRIPT}\n;(() => {{ try {{ return JSON.stringify({{ ok: globalThis.__noctisAgent.{expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }} }})()"
    );
    let world = agent_world(web_view);
    evaluate(web_view, &script, &world, done);
}

/// ページの中の関数を呼び、Promise が解決するのを待って結果を受け取る（run_page_function の非同期版）
pub(super) fn run_page_function_async(
    web_view: &WKWebView,
    expression: &str,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let body = format!(
        "{PAGE_SCRIPT}\n;try {{ return JSON.stringify({{ ok: await globalThis.__noctisAgent.{expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }}"
    );
    let world = agent_world(web_view);
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit がメインスレッドで、結果（または nil）とエラー（または nil）を渡して呼ぶ
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        done(parse_result(result, error));
    });
    // SAFETY: 関数の本体、引数なし、メインフレーム（nil）、world、型の合った完了ハンドラを渡すだけ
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

/// エージェントのスクリプトを動かす world
fn agent_world(web_view: &WKWebView) -> Retained<WKContentWorld> {
    WORLD.with(|world| {
        world
            .get_or_init(|| {
                // SAFETY: 名前の文字列を渡すだけ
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

/// スクリプトを world で動かし、`{ ok: 値 }` か `{ error: 文 }` の JSON の文字列を結果として受け取る
pub(super) fn evaluate(
    web_view: &WKWebView,
    script: &str,
    world: &WKContentWorld,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let done = Cell::new(Some(done));
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        // SAFETY: WebKit がメインスレッドで、結果（または nil）とエラー（または nil）を渡して呼ぶ
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        done(parse_result(result, error));
    });
    // SAFETY: 文字列、メインフレーム（nil）、world、型の合った完了ハンドラを渡すだけ
    unsafe {
        web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(script),
            None,
            world,
            Some(&completion),
        );
    }
}

/// スクリプトの結果（`{ ok: 値 }` か `{ error: 文 }` の JSON の文字列）を読む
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

/// 見えている範囲のスクリーンショットを JPEG で返す
fn screenshot(call: Call, web_view: &WKWebView) {
    let mtm = MainThreadMarker::from(web_view);
    let scale = web_view.window().map_or(2.0, |w| w.backingScaleFactor());
    let width = (SCREENSHOT_WIDTH / scale).min(web_view.bounds().size.width);
    // SAFETY: 設定のオブジェクトを作って、横幅（ポイント）の NSNumber を渡すだけ
    let configuration = unsafe {
        let configuration = WKSnapshotConfiguration::new(mtm);
        configuration.setSnapshotWidth(Some(&NSNumber::new_f64(width)));
        configuration
    };
    let call = Cell::new(Some(call));
    let completion = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
        let Some(call) = call.take() else { return };
        // SAFETY: WebKit がメインスレッドで、画像（または nil）とエラー（または nil）を渡して呼ぶ
        let (image, error) = unsafe { (image.as_ref(), error.as_ref()) };
        match image.and_then(jpeg_base64) {
            Some(data) => call.finish(Ok(vec![Content::Jpeg(data)])),
            None => call.finish(Err(format!(
                "could not take a screenshot{}",
                error.map_or_default(|e| format!(": {}", e.localizedDescription()))
            ))),
        }
    });
    // SAFETY: 設定と、型の合った完了ハンドラを渡すだけ
    unsafe {
        web_view.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &completion);
    };
}

/// 画像を JPEG にして base64 で返す
fn jpeg_base64(image: &NSImage) -> Option<String> {
    let tiff: Retained<NSData> = image.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    // SAFETY: AppKit の定数のキーと NSNumber の値の辞書を渡すだけ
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
