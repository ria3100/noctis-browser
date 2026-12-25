// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tool execution on the main thread.
//!
//! Tabs are always resolved through [`SessionScope`](noctis_agent::scope::SessionScope); tabs outside the
//! session's space are treated as unknown. Page scripts run in a WKContentWorld invisible to the page.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use noctis_agent::mcp::{self, Content};
use noctis_agent::tools::{self, ToolKind};
use objc2::MainThreadMarker;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2_foundation::{NSError, NSString};
use objc2_web_kit::{WKContentWorld, WKFrameInfo, WKWebView};
use serde_json::{Value, json};

use super::{SessionId, with_session};
use crate::cocoa::WebViewExt;
use crate::scripts::{self, PageCall, Risk, WaitCondition, WaitState};
use crate::space::{Scope, SpaceId};
use crate::window::{AgentTab, WindowController, all_controllers, front_controller};

const CONTENT_WORLD: &str = "noctis-agent";

/// Seconds.
pub(super) const LOAD_TIMEOUT: f64 = 15.0;

/// Seconds.
const POLL_INTERVAL: f64 = 0.25;

/// Seconds between checks for the end of a load.
const LOAD_POLL_INTERVAL: f64 = 0.05;

/// Seconds to wait for the page's settle script (which gives up after 2 s) before going on
/// without it: WebKit drops its completion when navigation replaces the page.
const SETTLE_TIMEOUT: f64 = 2.5;

/// Seconds between checks for a load that started while the settle script runs.
const SETTLE_POLL_INTERVAL: f64 = 0.05;

/// Loads to follow (each settled afresh) before replying without settling again.
const SETTLE_LOADS: u32 = 3;

/// Default page_text length, in characters.
const DEFAULT_TEXT_CHARS: u32 = 20_000;

/// Milliseconds.
const DEFAULT_WAIT_MS: u64 = 10_000;
const MAX_WAIT_MS: u64 = 50_000;

const DEFAULT_HISTORY_LIMIT: u64 = 20;
const MAX_HISTORY_LIMIT: u64 = 200;

thread_local! {
    static WORLD: OnceCell<Retained<WKContentWorld>> = const { OnceCell::new() };
    /// Tabs (by session) with an action waiting for the user's answer; the session's other actions
    /// on the tab are refused meanwhile, so they cannot change what the user is shown.
    static AWAITING: RefCell<HashSet<(SessionId, u64)>> = RefCell::new(HashSet::new());
    /// Completions of scripts running in pages, ended early when their page opens a dialog.
    static IN_FLIGHT: RefCell<Vec<(Weak<WKWebView>, std::rc::Weak<Pending>)>> = const { RefCell::new(Vec::new()) };
    /// Sites where a conversation may run scripts without asking; kept in memory only.
    static SCRIPT_GRANTS: RefCell<HashSet<ScriptGrant>> = RefCell::new(HashSet::new());
}

/// A page script's completion, taken by whichever comes first: the script or a dialog.
pub(super) type Pending = Cell<Option<Box<dyn FnOnce(Result<Value, String>)>>>;

/// Keeps `done` for a script about to run in `web_view`. When the page shows a dialog, `done`
/// gets the dialog's error at once (and `None` is returned) or once it opens.
pub(super) fn in_flight(
    web_view: &WKWebView,
    done: impl FnOnce(Result<Value, String>) + 'static,
) -> Option<Rc<Pending>> {
    if let Some(dialog) = agent_dialog(web_view) {
        done(Err(dialog_error(&dialog, false)));
        return None;
    }
    let pending: Rc<Pending> = Rc::new(Cell::new(Some(Box::new(done))));
    IN_FLIGHT.with(|all| {
        let mut all = all.borrow_mut();
        all.retain(|(_, p)| p.strong_count() > 0);
        all.push((Weak::new(web_view), Rc::downgrade(&pending)));
    });
    Some(pending)
}

/// Passes a script's result to its completion, unless a dialog ended it already.
pub(super) fn complete(pending: &Pending, result: Result<Value, String>) {
    if let Some(done) = pending.take() {
        done(result);
    }
}

/// Ends the scripts running in `web_view`, whose page opened a dialog and waits for it.
pub(super) fn fail_in_flight(web_view: &WKWebView) {
    let Some(dialog) = agent_dialog(web_view) else {
        return;
    };
    let ended: Vec<Rc<Pending>> = IN_FLIGHT.with(|all| {
        let mut ended = Vec::new();
        all.borrow_mut().retain(|(page, pending)| {
            let Some(pending) = pending.upgrade() else {
                return false;
            };
            if page
                .load()
                .is_none_or(|page| crate::ui::is_same_object(&*page, web_view))
            {
                ended.push(pending);
                false
            } else {
                true
            }
        });
        ended
    });
    for pending in ended {
        complete(&pending, Err(dialog_error(&dialog, true)));
    }
}

/// The tab's open dialog as agents see it: without its text on pages that need a confirmation to
/// read (local files) or that agents cannot use.
fn agent_dialog(web_view: &WKWebView) -> Option<crate::prompts::DialogInfo> {
    let mut dialog = crate::prompts::open_dialog(web_view)?;
    if shows_internal_page(web_view) || matches!(web_view_site(web_view), PageSite::File(_)) {
        "(not shown on this page)".clone_into(&mut dialog.message);
        dialog.default_text = None;
    }
    Some(dialog)
}

/// How a page dialog is described to agents.
fn dialog_description(dialog: &crate::prompts::DialogInfo) -> String {
    let from = if dialog.host.is_empty() {
        String::new()
    } else {
        format!(" from {}", dialog.host)
    };
    let default = dialog
        .default_text
        .as_ref()
        .map_or_default(|text| format!(" (default text {})", json!(text)));
    let article = if dialog.kind == crate::prompts::DialogKind::Alert {
        "an"
    } else {
        "a"
    };
    format!(
        "{article} {} dialog{from}: {}{default}",
        dialog.kind.name(),
        json!(dialog.message)
    )
}

/// The error for a call on a page that shows a dialog; `during` when it opened while the call ran.
fn dialog_error(dialog: &crate::prompts::DialogInfo, during: bool) -> String {
    let description = dialog_description(dialog);
    if during {
        format!(
            "the page opened {description}, and it is paused until the dialog is answered. Answer it with handle_dialog (accept or dismiss); the user can also answer it on screen. What this call did before the dialog opened has taken effect, so read the page again after answering"
        )
    } else {
        format!(
            "the page shows {description}, and it is paused until the dialog is answered, so nothing was done. Answer it with handle_dialog (accept or dismiss) first; the user can also answer it on screen"
        )
    }
}

#[derive(PartialEq, Eq, Hash)]
struct ScriptGrant {
    session: SessionId,
    connection: u64,
    space: SpaceId,
    site: String,
}

/// Characters of a script shown in its confirmation.
const MAX_SHOWN_SCRIPT_CHARS: usize = 20_000;

/// Arguments holding the elements the risk check found, compared when the action resolves its
/// point; set only by Noctis.
const TARGET_ARGUMENTS: [&str; 2] = ["__target", "__to_target"];

/// Argument holding the id of the dialog handle_dialog was approved for; set only by Noctis.
const DIALOG_ARGUMENT: &str = "__dialog";

/// Argument letting a fetch the user confirmed follow redirects; set only by Noctis.
const FOLLOW_ARGUMENT: &str = "__follow";

/// Characters of a dialog's message and text shown in a confirmation.
const MAX_SHOWN_DIALOG_CHARS: usize = 500;

fn shown_dialog_text(text: &str) -> String {
    let mut shown: String = text.chars().take(MAX_SHOWN_DIALOG_CHARS).collect();
    if text.chars().count() > MAX_SHOWN_DIALOG_CHARS {
        shown.push('…');
    }
    shown
}

/// Confirmation reason for handle_dialog: answering OK to a confirm, or entering text in a
/// prompt, can make the page do what it asked about.
fn dialog_reason(
    dialog: &crate::prompts::DialogInfo,
    accept: bool,
    text: Option<&str>,
) -> Option<String> {
    use crate::prompts::DialogKind;
    if !accept {
        return None;
    }
    let message = shown_dialog_text(&dialog.message);
    match dialog.kind {
        DialogKind::Alert => None,
        DialogKind::Confirm => Some(tr!("agent-risk-dialog-confirm", message = message)),
        DialogKind::Prompt => {
            let text = text.or(dialog.default_text.as_deref()).unwrap_or_default();
            Some(tr!(
                "agent-risk-dialog-prompt",
                message = message,
                text = shown_dialog_text(text)
            ))
        }
    }
}

fn set_awaiting(session: SessionId, key: u64, awaiting: bool) {
    AWAITING.with(|all| {
        let mut all = all.borrow_mut();
        if awaiting {
            all.insert((session, key));
        } else {
            all.remove(&(session, key));
        }
    });
}

fn is_awaiting(session: SessionId, key: u64) -> bool {
    AWAITING.with(|all| all.borrow().contains(&(session, key)))
}

/// The error for an action whose target changed while the user was asked.
pub(super) const TARGET_CHANGED: &str = "the page changed while the user was asked: the element the action would reach, or its label, is not the one in the confirmation, so the action was not done; read the page again (page_snapshot) and decide again";

/// Risk checks for an action: the element it reaches, and for drag both ends, as clicks (a drag
/// that starts and ends on a button presses it).
fn risk_calls(call: &Call) -> Vec<PageCall> {
    let arguments = &call.arguments;
    let risk =
        |tool: &str, (reference, x, y): (&str, &str, &str), submit: bool, key: Option<String>| {
            PageCall::Risk {
                tool: tool.to_owned(),
                reference: optional_text(arguments, reference),
                x: arguments[x].as_f64(),
                y: arguments[y].as_f64(),
                submit,
                key,
            }
        };
    let start = ("ref", "x", "y");
    match call.tool.as_str() {
        "click" | "select_option" => vec![risk(&call.tool, start, false, None)],
        "type" => {
            // A line break in the text is judged like the Enter that submit presses.
            let text = arguments["text"].as_str().unwrap_or_default();
            let line_break = text.contains(['\n', '\r']).then(|| "Enter".to_owned());
            vec![risk("type", start, arguments["submit"] == true, line_break)]
        }
        // The key goes to the focused element, so no ref or point is passed on.
        "press_key" => vec![PageCall::Risk {
            tool: "press_key".to_owned(),
            reference: None,
            x: None,
            y: None,
            submit: false,
            key: optional_text(arguments, "key"),
        }],
        "drag" => vec![
            risk("click", start, false, None),
            risk("click", ("to_ref", "to_x", "to_y"), false, None),
        ],
        _ => Vec::new(),
    }
}

/// What the risk checks found: the first reason, and the element each check reached.
#[derive(Clone, PartialEq, Eq)]
struct Checked {
    reason: Option<String>,
    targets: Vec<Option<String>>,
}

/// Runs `calls` in order. A check that fails (e.g. the element is gone) fails them all, so that
/// the action is not done unchecked.
fn run_checks(
    web_view: Retained<WKWebView>,
    mut calls: VecDeque<PageCall>,
    mut found: Checked,
    done: Box<dyn FnOnce(Result<Checked, String>)>,
) {
    let Some(next) = calls.pop_front() else {
        return done(Ok(found));
    };
    let target = web_view.clone();
    run_page_function(&target, &next, move |result| {
        let risk = match result.and_then(decode::<Risk>) {
            Ok(risk) => risk,
            Err(message) => return done(Err(check_failed(&message))),
        };
        if found.reason.is_none() {
            found.reason = risk.reason.as_ref().map(crate::scripts::RiskReason::text);
        }
        found.targets.push(risk.target);
        run_checks(web_view, calls, found, done);
    });
}

fn check_failed(message: &str) -> String {
    format!(
        "could not check what the action would reach, so it was not done: {message}. Read the page again (page_snapshot) and use a current ref"
    )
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
    /// The connection an external agent called through (each is its own conversation), or 0.
    pub(super) connection: u64,
    id: Value,
    pub(super) tool: String,
    pub(super) arguments: Value,
    reply: Reply,
    /// The session's stop count when the outermost call started (see `super::is_stopped`).
    stops: u64,
    /// The tab's page an action was decided for (`None` for navigate and reads), checked again
    /// right before steps that start later.
    pub(super) page: Option<PageSite>,
    /// The file upload_image showed in its confirmation, which it passes.
    pub(super) approved_file: Option<crate::scripts::UploadFile>,
}

impl Call {
    /// A call made by another (a step of `batch`, a flow or a program); the result goes to `done`.
    pub(super) fn nested(
        parent: Origin,
        tool: String,
        arguments: Value,
        done: Box<dyn FnOnce(String)>,
    ) -> Self {
        Self {
            session: parent.session,
            connection: parent.connection,
            id: Value::Null,
            tool,
            arguments,
            reply: Reply::Callback(done),
            stops: parent.stops,
            page: None,
            approved_file: None,
        }
    }

    /// What calls made by this one inherit.
    pub(super) fn origin(&self) -> Origin {
        Origin {
            session: self.session,
            connection: self.connection,
            stops: self.stops,
        }
    }

    pub(super) fn finish(self, outcome: Outcome) {
        super::flows::record(self.session, &self.tool, &self.arguments, outcome.is_ok());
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
            // Errors can carry page text too (exceptions, console output, nested results).
            Err(message) => mcp::tool_result(
                &self.id,
                &[Content::Text(mcp::mark_untrusted(&message))],
                true,
            ),
        };
        self.reply.send(text);
    }

    pub(super) fn text(self, value: &Value) {
        let text = serde_json::to_string_pretty(value).unwrap_or_default();
        self.finish(Ok(vec![Content::Text(text)]));
    }
}

/// The conversation a call belongs to, passed on to the calls it makes.
#[derive(Clone, Copy)]
pub(super) struct Origin {
    pub(super) session: SessionId,
    pub(super) connection: u64,
    pub(super) stops: u64,
}

/// Runs a tool; called by the server on the main thread.
pub(super) fn call(
    (session, connection): (SessionId, u64),
    id: Value,
    name: &str,
    arguments: Value,
    reply: Reply,
) {
    run(Call {
        session,
        connection,
        id,
        tool: name.to_owned(),
        arguments,
        reply,
        stops: super::stop_count(session),
        page: None,
        approved_file: None,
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
    if super::is_stopped(session, call.stops) {
        return call.finish(Err(
            "the user stopped the agent, so this and the remaining steps were not run".into(),
        ));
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
        "flow_start" | "flow_save" | "flow_list" => super::flows::handle(call),
        "flow_run" => with_tab(call, super::flows::run),
        "run" => super::program::run(call),
        "browser_config" => super::program::browser_config(call),
        _ => with_tab(call, page_tool),
    }
}

fn list_tabs(call: Call) {
    let mut list = Vec::new();
    with_session(call.session, |session| {
        for controller in all_controllers() {
            for tab in controller.agent_tabs() {
                let Some(handle) = session.scope.handle_for(tab.id.raw(), &tab.scope) else {
                    continue;
                };
                let mut entry = json!({ "tab": handle, "title": tab.title, "url": tab.url });
                if tab.active {
                    entry["visible_to_user"] = json!(true);
                }
                if tab.pending {
                    entry["loaded"] = json!(false);
                }
                if tab.hidden {
                    entry["hidden"] = json!(true);
                }
                if let Some(dialog) = agent_dialog(&tab.web_view) {
                    entry["dialog"] = json!({
                        "type": dialog.kind.name(),
                        "message": dialog.message,
                    });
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
    let Some(space) = with_session(call.session, |s| s.space().clone()) else {
        return;
    };
    let entries = crate::library::with_space_storage(&space, |s| s.history(&query, limit))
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
    let Some(space) = with_session(call.session, |s| s.space().clone()) else {
        return;
    };
    let bookmarks = crate::library::with_space_storage(&space, |s| s.bookmarks(&query))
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
                .resolve(handle, |key| find_tab(key).map(|(_, tab)| tab.scope))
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
        Some((_, tab)) if is_internal_page(&tab.url) => call.finish(Err(INTERNAL_PAGE.into())),
        Some((_, tab))
            if !matches!(call.tool.as_str(), "handle_dialog" | "close_tab")
                && let Some(dialog) = agent_dialog(&tab.web_view) =>
        {
            call.finish(Err(dialog_error(&dialog, false)));
        }
        Some((controller, tab)) => {
            // These two report that recording started when they attach the inspector themselves.
            if !matches!(call.tool.as_str(), "network_response" | "har_export") {
                super::devtools::touch(call.session, key, &tab.web_view, || {});
            }
            f(call, &controller, tab);
        }
        None => call.finish(Err("the tab has been closed".into())),
    }
}

pub(super) const INTERNAL_PAGE: &str =
    "this tab shows a Noctis page or an extension's page, which agents cannot use; use another tab";

/// Noctis's own pages (e.g. downloads) reach privileged handlers and show data of every space;
/// extension pages can use the extension's access to every site.
fn is_internal_page(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| {
        url.scheme() == crate::window::downloads_page::SCHEME
            || url.scheme() == crate::extensions::EXTENSION_SCHEME
    })
}

/// Whether `web_view` shows, or is loading, one of Noctis's own pages. Checked right before
/// every read, since the tab may have moved to one after the call started.
pub(super) fn shows_internal_page(web_view: &WKWebView) -> bool {
    let loading = web_view
        .url()
        .and_then(|u| u.absoluteString())
        .map(|u| u.to_string());
    let committed = crate::page_url::committed(web_view);
    [loading, committed]
        .iter()
        .flatten()
        .any(|url| is_internal_page(url))
}

fn default_tab(session: &mut super::Session) -> Result<u64, String> {
    if let Some(key) = session.last_tab
        && let Some((_, tab)) = find_tab(key)
        && session.scope.contains(&tab.scope)
    {
        return Ok(key);
    }
    let current = front_controller()
        .and_then(|controller| controller.agent_tabs().into_iter().find(|tab| tab.active))
        .filter(|tab| session.scope.contains(&tab.scope));
    match current {
        Some(tab) => {
            // Register a handle so the id matches list_tabs.
            session.scope.handle_for(tab.id.raw(), &tab.scope);
            Ok(tab.id.raw())
        }
        None => Err("no tab specified; call list_tabs and pass a tab id".into()),
    }
}

pub(super) fn find_tab(key: u64) -> Option<(Retained<WindowController>, AgentTab)> {
    all_controllers().into_iter().find_map(|controller| {
        let tab = controller
            .agent_tabs()
            .into_iter()
            .find(|tab| tab.id.raw() == key)?;
        Some((controller, tab))
    })
}

fn page_tool(call: Call, controller: &WindowController, tab: AgentTab) {
    match tab_site(&tab) {
        PageSite::File(url) => approve_file_read(call, &tab, url),
        _ => read_page(call, controller, tab),
    }
}

/// Reads of a local file are confirmed every time: site permissions do not cover files. The
/// confirmation lists the files the page shows in frames, which the read includes, and the read
/// is refused if a frame with another file appears before it.
fn approve_file_read(call: Call, tab: &AgentTab, url: String) {
    let key = tab.id.raw();
    file_frames(tab, move |files| {
        let mut reason = tr!("agent-risk-file-read", url = url.as_str());
        if let Some(note) = files.note() {
            reason = format!("{reason}\n{note}");
        }
        let page = PageSite::File(url);
        let session = call.session;
        let tool = call.tool.clone();
        super::request_approval(
            session,
            Some(key),
            &tool,
            None,
            Some(reason),
            Box::new(move |answer| {
                if answer != super::Answer::Allowed {
                    return call.finish(Err(answer.refusal("reading this file")));
                }
                let (controller, tab) = match find_tab(key) {
                    Some((controller, tab)) if tab_site(&tab) == page => (controller, tab),
                    Some(_) => return call.finish(Err(MOVED_AWAY.into())),
                    None => return call.finish(Err("the tab has been closed".into())),
                };
                let web_view = tab.web_view.clone();
                files_in_frames(&web_view, tab.pending, move |now| {
                    if files.covers(&now) {
                        read_page(call, &controller, tab);
                    } else {
                        call.finish(Err(NEW_FILE_FRAME.into()));
                    }
                });
            }),
        );
    });
}

const NEW_FILE_FRAME: &str = "a frame showing a file that was not in the confirmation appeared on the page while waiting for approval, so nothing was done; read the page again and try again";

/// The files a page from a file shows in its frames, as listed in a confirmation.
struct FileFrames {
    urls: Vec<String>,
    /// False when not every frame could be checked (or the tab is asleep).
    complete: bool,
}

impl FileFrames {
    /// Lines added to a confirmation: the files, and whether some frames could not be checked.
    fn note(&self) -> Option<String> {
        let mut lines = Vec::new();
        if !self.urls.is_empty() {
            lines.push(tr!("agent-risk-file-frames", count = self.urls.len()));
            lines.extend(self.urls.iter().map(|url| shown_dialog_text(url)));
        }
        if !self.complete {
            lines.push(tr!("agent-risk-frames-unchecked"));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Whether `now` shows only files the confirmation listed, and was checked as fully.
    fn covers(&self, now: &FileFrames) -> bool {
        (now.complete || !self.complete) && now.urls.iter().all(|url| self.urls.contains(url))
    }
}

/// The files shown in frames of the page in `tab`.
fn file_frames(tab: &AgentTab, done: impl FnOnce(FileFrames) + 'static) {
    files_in_frames(&tab.web_view, tab.pending, done);
}

fn files_in_frames(web_view: &WKWebView, asleep: bool, done: impl FnOnce(FileFrames) + 'static) {
    if asleep {
        return done(FileFrames {
            urls: Vec::new(),
            complete: false,
        });
    }
    super::frames::list_all(web_view, move |frames| {
        let mut urls: Vec<String> = frames
            .infos
            .iter()
            .map(|info| super::frames::frame_url(info))
            .filter(|url| {
                url.get(..5)
                    .is_some_and(|s| s.eq_ignore_ascii_case("file:"))
            })
            .collect();
        urls.sort();
        urls.dedup();
        done(FileFrames {
            urls,
            complete: frames.complete,
        });
    });
}

fn read_page(call: Call, controller: &WindowController, tab: AgentTab) {
    if tab.pending {
        controller.load_pending_tab(tab.id);
    }
    match call.tool.as_str() {
        "har_export" => return super::devtools::har_export(call, &tab),
        "network_response" | "devtools_events" => return super::devtools::read(call, &tab),
        "console_logs" => return super::devtools::console(call, &tab),
        "inspect_element" => {
            return when_loaded(tab.web_view.clone(), LOAD_TIMEOUT, move |_| {
                super::inspect::inspect_element(call, tab);
            });
        }
        _ => {}
    }
    let web_view = tab.web_view;
    match call.tool.as_str() {
        "wait_for" => wait_for(call, web_view),
        "page_screenshot" => when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
            super::capture::screenshot(call, web_view);
        }),
        "gif_creator" => super::capture::gif(call, &web_view),
        "page_snapshot" => when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
            super::frames::snapshot(&web_view, move |result| match result {
                Ok(outline) => call.finish(Ok(vec![Content::Text(outline)])),
                Err(message) => call.finish(Err(message)),
            });
        }),
        "page_text" => {
            let max = number(&call.arguments["max_chars"], DEFAULT_TEXT_CHARS);
            when_loaded(web_view, LOAD_TIMEOUT, move |web_view| {
                super::frames::text(&web_view, max, move |result| match result {
                    Ok(value) => call.text(&value),
                    Err(message) => call.finish(Err(message)),
                });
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
        "page_html" | "find_elements" | "network_requests" => {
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

/// What a page is, for approving agent actions on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PageSite {
    /// An http(s) origin, which site permissions cover.
    Site(String),
    /// A blank page that no page opened: actions need no confirmation.
    Blank,
    /// A local file (its URL): reads and actions are confirmed every time.
    File(String),
    /// A page without a known http(s) origin (its URL), such as a data: URL or a blank page that
    /// a page without one opened: actions are confirmed every time.
    Unknown(String),
}

impl PageSite {
    /// The origin looked up in site permissions.
    pub(super) fn origin(&self) -> Option<&str> {
        match self {
            Self::Site(origin) => Some(origin),
            _ => None,
        }
    }

    /// How the page is named in confirmations.
    fn label(&self) -> String {
        match self {
            Self::Site(origin) => origin.clone(),
            Self::Blank => "about:blank".into(),
            Self::File(url) | Self::Unknown(url) => shown_dialog_text(url),
        }
    }

    /// Why every action on the page is confirmed, if it is.
    fn note(&self) -> Option<String> {
        match self {
            Self::File(url) => Some(tr!("agent-risk-file-page", url = url.as_str())),
            Self::Unknown(url) => {
                Some(tr!("agent-risk-unknown-page", url = shown_dialog_text(url)))
            }
            Self::Site(_) | Self::Blank => None,
        }
    }
}

/// Site (origin) of an http(s) URL.
fn site_of(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
}

/// What the page at `url` is. A blank page belongs to `opener`, the origin of the page that
/// opened the tab (which can write into it), if there is one.
fn page_site(url: &str, opener: Option<&str>) -> PageSite {
    let blank = || match opener {
        None => PageSite::Blank,
        Some(origin) => match page_site(origin, None) {
            site @ (PageSite::Site(_) | PageSite::File(_)) => site,
            PageSite::Blank | PageSite::Unknown(_) => PageSite::Unknown("about:blank".into()),
        },
    };
    if url.is_empty() {
        return blank();
    }
    let Ok(parsed) = url::Url::parse(url) else {
        return PageSite::Unknown(url.to_owned());
    };
    match parsed.scheme() {
        "http" | "https" => PageSite::Site(parsed.origin().ascii_serialization()),
        // A blob: URL belongs to the origin that made it.
        "blob" => match parsed.origin() {
            origin @ url::Origin::Tuple(..) if site_of(&origin.ascii_serialization()).is_some() => {
                PageSite::Site(origin.ascii_serialization())
            }
            _ => PageSite::Unknown(url.to_owned()),
        },
        "file" => PageSite::File(url.to_owned()),
        "about" if matches!(parsed.path(), "blank" | "srcdoc") => blank(),
        _ => PageSite::Unknown(url.to_owned()),
    }
}

/// The origin of a subframe's document.
pub(super) fn frame_site(frame: &super::frames::Frame) -> PageSite {
    info_site(&frame.info)
}

/// The origin of the document in the frame `info` describes.
pub(super) fn info_site(info: &WKFrameInfo) -> PageSite {
    let info = crate::prompts::forwarding_target(info, objc2::sel!(securityOrigin));
    // SAFETY: `forwarding_target` returned the real WKFrameInfo, which responds to securityOrigin.
    let origin = unsafe { info.securityOrigin() };
    page_site(&crate::site_permissions::origin_key(&origin), None)
}

/// The page on screen in `tab`, not a load in flight (the saved URL while it sleeps).
pub(super) fn tab_site(tab: &AgentTab) -> PageSite {
    if tab.pending {
        page_site(&tab.url, None)
    } else {
        web_view_site(&tab.web_view)
    }
}

/// The page `web_view` shows, not a load in flight.
pub(super) fn web_view_site(web_view: &WKWebView) -> PageSite {
    let url = crate::page_url::committed(web_view).unwrap_or_default();
    page_site(&url, crate::page_url::opener(web_view).as_deref())
}

/// What an action is approved for.
struct Target {
    /// The tab's page when the action was asked for, which the tab must still show once it is
    /// allowed; `None` for navigate, which leaves it.
    page: Option<PageSite>,
    /// The site looked up in permissions and shown when it is not the page's or the frame's:
    /// navigate's and fetch's destination.
    site: Option<String>,
    /// The frame a ref is in (its number and document), whose origin the action is approved for
    /// and which must still have it once the action is allowed.
    frame: Option<(u32, PageSite)>,
}

impl Target {
    fn page(page: PageSite) -> Self {
        Self {
            page: Some(page),
            site: None,
            frame: None,
        }
    }

    /// The document the action reaches: the frame's, or else the page's.
    fn document(&self) -> Option<&PageSite> {
        self.frame
            .as_ref()
            .map(|(_, frame)| frame)
            .or(self.page.as_ref())
    }

    fn site(&self) -> Option<String> {
        self.site.clone().or_else(|| {
            self.document()
                .and_then(PageSite::origin)
                .map(str::to_owned)
        })
    }

    /// The reason to ask: with the document's note when it has no site to look up, and, when
    /// the action reaches a frame of another origin, both origins.
    fn reason(&self, reason: Option<String>) -> Option<String> {
        let note = if self.site().is_none() {
            self.document().and_then(PageSite::note)
        } else {
            None
        };
        let reason = match (note, reason) {
            (Some(note), Some(reason)) => Some(format!("{note}\n{reason}")),
            (note, reason) => note.or(reason),
        }?;
        match (&self.frame, &self.page) {
            (Some((_, frame)), Some(page)) if frame != page => Some(format!(
                "{reason}\n{}",
                tr!(
                    "agent-risk-in-frame",
                    frame = frame.label(),
                    page = page.label()
                )
            )),
            _ => Some(reason),
        }
    }

    /// Who receives what the action passes (uploaded files).
    fn recipient(&self) -> String {
        tr!(
            "agent-risk-recipient",
            origin = self.document().map_or_default(PageSite::label)
        )
    }
}

/// Only http(s); URLs that open other apps are rejected.
fn web_url(call: &Call) -> Result<url::Url, String> {
    web_url_of(call.arguments["url"].as_str().unwrap_or_default())
}

fn web_url_of(text: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(text).map_err(|_| format!("not a valid URL: {text}"))?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err("only http and https URLs can be opened".into())
    }
}

/// Locks the tab and runs the action after site confirmation.
fn action_on_tab(call: Call, _controller: &WindowController, tab: AgentTab) {
    let key = tab.id.raw();
    let page = tab_site(&tab);
    let target = if call.tool == "navigate" {
        match web_url(&call) {
            Ok(url) => Target {
                page: None,
                site: site_of(url.as_str()),
                frame: None,
            },
            Err(message) => return call.finish(Err(message)),
        }
    } else {
        Target::page(page.clone())
    };
    if let Err(message) = super::lock_tab(call.session, key) {
        return call.finish(Err(message));
    }
    if is_awaiting(call.session, key) {
        return call.finish(Err("another action on this tab is waiting for the user's confirmation; wait until it is answered, then read the page again before acting".into()));
    }
    let mut call = call;
    if let Some(arguments) = call.arguments.as_object_mut() {
        for name in TARGET_ARGUMENTS {
            arguments.remove(name);
        }
        arguments.remove(DIALOG_ARGUMENT);
        arguments.remove(FOLLOW_ARGUMENT);
        super::flows::remove_recording_arguments(arguments);
    }
    call.page.clone_from(&target.page);
    let Some(number) = frame_number(&call) else {
        return decide(call, key, &tab, page, target);
    };
    // List the frames again, so that the frame's current document is the one approved.
    let web_view = tab.web_view.clone();
    super::frames::list(&web_view, move |frames| {
        let Some(frame) = frames.iter().find(|f| f.number == number) else {
            return call.finish(Err(format!(
                "frame f{number} is no longer on the page; take a new page_snapshot"
            )));
        };
        let target = Target {
            frame: Some((number, frame_site(frame))),
            ..target
        };
        decide(call, key, &tab, page, target);
    });
}

/// The frame the call's refs are in, if they are in one.
fn frame_number(call: &Call) -> Option<u32> {
    ["ref", "to_ref"]
        .iter()
        .find_map(|name| super::frames::split_ref(call.arguments[*name].as_str()?))
        .map(|(number, _)| number)
}

/// Asks for the action as its kind needs, then runs it.
fn decide(call: Call, key: u64, tab: &AgentTab, page: PageSite, target: Target) {
    // Check first whether the action may be irreversible, and ask with a reason if so.
    let checks = risk_calls(&call);
    match call.tool.as_str() {
        "fetch" => return approve_fetch(call, key, tab, page),
        // Always confirmed, except a few harmless commands, which are confirmed per site.
        "devtools_command" => {
            return match super::devtools::command_reason(&call.arguments) {
                Ok(reason) => approve_action(call, key, target, reason, None),
                Err(message) => call.finish(Err(message)),
            };
        }
        // Validate the files first and always confirm, showing their names.
        "upload_file" => {
            return match super::requests::upload_reason(&call) {
                Ok(reason) => {
                    let reason = format!("{reason}\n{}", target.recipient());
                    approve_action(call, key, target, Some(reason), None);
                }
                Err(message) => call.finish(Err(message)),
            };
        }
        "cookies" => {
            return match super::cookies::reason(&call, &tab.url) {
                Ok(reason) => approve_action(call, key, target, Some(reason), None),
                Err(message) => call.finish(Err(message)),
            };
        }
        "network_mock" => {
            return match super::devtools::mock_reason(&call) {
                Ok(reason) => approve_action(call, key, target, reason, None),
                Err(message) => call.finish(Err(message)),
            };
        }
        "emulate" => {
            let reason = super::devtools::emulate_reason(&call);
            return approve_action(call, key, target, reason, None);
        }
        "performance" => {
            let reason = super::devtools::performance_reason(&call);
            return approve_action(call, key, target, reason, None);
        }
        "handle_dialog" => return approve_dialog(call, key, target, tab),
        // The image is fixed when asking, so the one shown is the one passed.
        "upload_image" => {
            let mut call = call;
            return match super::capture::upload_image_reason(&call) {
                Ok((reason, file)) => {
                    call.approved_file = Some(file);
                    let reason = format!("{reason}\n{}", target.recipient());
                    approve_action(call, key, target, Some(reason), None);
                }
                Err(message) => call.finish(Err(message)),
            };
        }
        _ => {}
    }
    if call.tool == "run_javascript" {
        return approve_script(call, key, target);
    }
    if checks.is_empty() {
        return approve_action(call, key, target, None, None);
    }
    let found = Checked {
        reason: None,
        targets: Vec::new(),
    };
    run_checks(
        tab.web_view.clone(),
        checks.into(),
        found,
        Box::new(move |checked| {
            let checked = match checked {
                Ok(checked) => checked,
                Err(message) => return call.finish(Err(message)),
            };
            let reason = checked.reason.clone();
            approve_action(call, key, target, reason, Some(After::Recheck(checked)));
        }),
    );
}

/// fetch: a GET or HEAD to the origin of the tab's page is not confirmed, like reads, and does
/// not follow redirects (see [`approve_redirect`]); other requests are always confirmed, showing
/// the whole request. A destination or page set to Don't Allow is refused.
fn approve_fetch(mut call: Call, key: u64, tab: &AgentTab, page: PageSite) {
    let base = crate::page_url::committed(&tab.web_view);
    let text = text_argument(&call.arguments, "url");
    let url = match super::requests::resolve_url(&text, base.as_deref()) {
        Ok(url) => url,
        Err(message) => return call.finish(Err(message)),
    };
    call.arguments["url"] = json!(url.as_str());
    let destination = url.origin().ascii_serialization();
    let space = with_session(call.session, |s| s.space().clone());
    let denied = |site: Option<&str>| {
        site.zip(space.as_ref()).is_some_and(|(site, space)| {
            crate::site_permissions::agent_allowed(space, site) == Some(false)
        })
    };
    if denied(Some(&destination)) || denied(page.origin()) {
        return call.finish(Err(super::Answer::Denied.refusal("this request")));
    }
    let method = super::requests::method(&call);
    if matches!(method.as_str(), "GET" | "HEAD") && page.origin() == Some(destination.as_str()) {
        return run_action(call, key);
    }
    call.arguments[FOLLOW_ARGUMENT] = json!(true);
    let reason = super::requests::fetch_reason(&call, &url);
    let target = Target {
        page: Some(page),
        site: Some(destination),
        frame: None,
    };
    approve_action(call, key, target, Some(reason), None);
}

/// A fetch sent without confirmation got a redirect, which may lead to another origin: following
/// it is confirmed, showing the request.
pub(super) fn approve_redirect(mut call: Call, key: u64) {
    let Some((_, tab)) = find_tab(key) else {
        return call.finish(Err("the tab has been closed".into()));
    };
    let page = tab_site(&tab);
    if call.page.as_ref() != Some(&page) {
        return call.finish(Err(MOVED_AWAY.into()));
    }
    let Ok(url) = url::Url::parse(&text_argument(&call.arguments, "url")) else {
        return call.finish(Err("not a valid URL".into()));
    };
    call.arguments[FOLLOW_ARGUMENT] = json!(true);
    let reason = format!(
        "{}\n{}",
        tr!("agent-risk-fetch-redirect"),
        super::requests::fetch_reason(&call, &url)
    );
    approve_action(call, key, Target::page(page), Some(reason), None);
}

/// Whether a fetch the user confirmed may follow redirects.
pub(super) fn follows_redirects(call: &Call) -> bool {
    call.arguments[FOLLOW_ARGUMENT] == true
}

/// The tab left the page an action was decided for before a later step of it.
pub(super) const MOVED_AWAY: &str = "the tab moved to another page before the action was done, so it was not done; read the page again and retry if it is still needed";

/// Whether the tab still shows the page `call` was decided for, and not a Noctis or extension
/// page.
pub(super) fn still_on_page(call: &Call, key: u64) -> bool {
    find_tab(key).is_some_and(|(_, tab)| {
        !shows_internal_page(&tab.web_view)
            && call
                .page
                .as_ref()
                .is_none_or(|page| tab_site(&tab) == *page)
    })
}

/// Answering OK to a confirm or a prompt is always confirmed, showing the question; the answer
/// goes only to the dialog that was asked about.
fn approve_dialog(mut call: Call, key: u64, target: Target, tab: &AgentTab) {
    let Some(dialog) = crate::prompts::open_dialog(&tab.web_view) else {
        return call.finish(Err("no dialog is open in this tab".into()));
    };
    call.arguments[DIALOG_ARGUMENT] = json!(dialog.id);
    let reason = dialog_reason(
        &dialog,
        call.arguments["accept"] == true,
        call.arguments["text"].as_str(),
    );
    approve_action(call, key, target, reason, None);
}

/// Asks before a script runs: every time for scripts `script_risk` flags, and otherwise once per
/// conversation, space and site, whatever the site permission and confirmation settings.
fn approve_script(call: Call, key: u64, target: Target) {
    let site = target.site();
    let site = site.as_deref();
    let code = call.arguments["code"].as_str().unwrap_or_default();
    let shown = script_for_confirmation(code);
    let risk = script_risk(code);
    let space = with_session(call.session, |s| s.space().clone());
    let grant = site.zip(space).map(|(site, space)| ScriptGrant {
        session: call.session,
        connection: call.connection,
        space,
        site: site.to_owned(),
    });
    let denied = grant
        .as_ref()
        .is_some_and(|g| crate::site_permissions::agent_allowed(&g.space, &g.site) == Some(false));
    let granted = grant
        .as_ref()
        .is_some_and(|g| SCRIPT_GRANTS.with(|all| all.borrow().contains(g)));
    match script_step(risk.is_some(), grant.is_some(), denied, granted) {
        ScriptStep::AskEveryTime => {
            let reason = format!("{}\n{shown}", risk.unwrap_or_default());
            approve_action(call, key, target, Some(reason), None);
        }
        ScriptStep::AsOtherActions => approve_action(call, key, target, None, None),
        ScriptStep::Run => run_action(call, key),
        ScriptStep::AskFirst => {
            let reason = format!(
                "{}\n{shown}",
                tr!("agent-risk-script-first", site = site.unwrap_or_default())
            );
            approve_action(call, key, target, Some(reason), grant.map(After::Grant));
        }
    }
}

/// How `approve_script` handles a script.
#[derive(Debug, PartialEq, Eq)]
enum ScriptStep {
    /// Flagged by `script_risk`: asked every time, as before per-site script permissions.
    AskEveryTime,
    /// Like other actions: allowed without a site, refused on a site the user does not allow.
    AsOtherActions,
    /// Allowed earlier in this conversation on this site.
    Run,
    /// The first script on the site in this conversation.
    AskFirst,
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "four independent facts about one script, compared in tests"
)]
fn script_step(risky: bool, has_site: bool, denied: bool, granted: bool) -> ScriptStep {
    if risky {
        ScriptStep::AskEveryTime
    } else if !has_site || denied {
        ScriptStep::AsOtherActions
    } else if granted {
        ScriptStep::Run
    } else {
        ScriptStep::AskFirst
    }
}

/// The script as shown in its confirmation: its length, then the code (the start of very long code).
pub(super) fn script_for_confirmation(code: &str) -> String {
    format!(
        "{}\n{}",
        tr!("agent-risk-script-code", length = code.chars().count()),
        shown_in_confirmation(code)
    )
}

/// Text as shown in a confirmation, where it scrolls: the start of very long text.
pub(super) fn shown_in_confirmation(text: &str) -> String {
    let mut shown: String = text.chars().take(MAX_SHOWN_SCRIPT_CHARS).collect();
    if text.chars().count() > MAX_SHOWN_SCRIPT_CHARS {
        shown.push('…');
    }
    shown
}

/// Forgets the scripts allowed in a session's conversations, or in one connection's.
pub(super) fn forget_scripts(session: SessionId, connection: Option<u64>) {
    SCRIPT_GRANTS.with(|all| {
        all.borrow_mut().retain(|grant| {
            grant.session != session || connection.is_some_and(|c| c != grant.connection)
        });
    });
}

/// What to do once the user allows an action.
enum After {
    /// Run the risk checks again; act only if they find the same reason and elements.
    Recheck(Checked),
    /// Let the conversation run scripts on the site without asking again.
    Grant(ScriptGrant),
}

/// Asks for the action as needed and runs it once allowed (see `After`).
fn approve_action(
    call: Call,
    key: u64,
    target: Target,
    reason: Option<String>,
    then: Option<After>,
) {
    // On a page from a file, the files it shows in frames are listed and checked again.
    if matches!(target.page, Some(PageSite::File(_)))
        && let Some((_, tab)) = find_tab(key)
    {
        return file_frames(&tab, move |files| {
            ask_action(call, key, target, reason, then, Some(files));
        });
    }
    ask_action(call, key, target, reason, then, None);
}

fn ask_action(
    call: Call,
    key: u64,
    target: Target,
    reason: Option<String>,
    then: Option<After>,
    files: Option<FileFrames>,
) {
    let session = call.session;
    let tool = call.tool.clone();
    let site = target.site();
    let reason = target.reason(reason);
    let reason = match (reason, files.as_ref().and_then(FileFrames::note)) {
        (Some(reason), Some(note)) => Some(format!("{reason}\n{note}")),
        (reason, note) => reason.or(note),
    };
    set_awaiting(session, key, true);
    super::request_approval(
        session,
        Some(key),
        &tool,
        site.as_deref(),
        reason,
        Box::new(move |answer| {
            if answer != super::Answer::Allowed {
                set_awaiting(session, key, false);
                return call.finish(Err(answer.refusal("this action")));
            }
            let Some((_, tab)) = find_tab(key) else {
                set_awaiting(session, key, false);
                return call.finish(Err("the tab has been closed".into()));
            };
            if let Some(approved) = &target.page
                && tab_site(&tab) != *approved
            {
                set_awaiting(session, key, false);
                return call.finish(Err(
                    "the tab moved to another site while waiting for approval, so the action was not done; check the tab and try again".into(),
                ));
            }
            let Some((number, approved)) = target.frame else {
                return run_unless_new_files(call, key, tab, then, files);
            };
            let web_view = tab.web_view.clone();
            super::frames::list(&web_view, move |frames| {
                let now = frames.iter().find(|f| f.number == number).map(frame_site);
                if now.as_ref() != Some(&approved) {
                    set_awaiting(session, key, false);
                    return call.finish(Err(
                        "the frame moved to another site while waiting for approval, so the action was not done; take a new page_snapshot".into(),
                    ));
                }
                run_unless_new_files(call, key, tab, then, files);
            });
        }),
    );
}

/// [`run_allowed`], unless the page from a file now shows a file the confirmation did not list.
fn run_unless_new_files(
    call: Call,
    key: u64,
    tab: AgentTab,
    then: Option<After>,
    files: Option<FileFrames>,
) {
    let Some(files) = files else {
        return run_allowed(call, key, &tab, then);
    };
    let web_view = tab.web_view.clone();
    files_in_frames(&web_view, tab.pending, move |now| {
        if files.covers(&now) {
            run_allowed(call, key, &tab, then);
        } else {
            set_awaiting(call.session, key, false);
            call.finish(Err(NEW_FILE_FRAME.into()));
        }
    });
}

/// Runs an action the user allowed, after checking again what it reaches if `then` says so.
fn run_allowed(call: Call, key: u64, tab: &AgentTab, then: Option<After>) {
    let session = call.session;
    let checked = match then {
        Some(After::Recheck(checked)) => checked,
        Some(After::Grant(grant)) => {
            SCRIPT_GRANTS.with(|all| all.borrow_mut().insert(grant));
            set_awaiting(session, key, false);
            return run_action(call, key);
        }
        None => {
            set_awaiting(session, key, false);
            return run_action(call, key);
        }
    };
    let found = Checked {
        reason: None,
        targets: Vec::new(),
    };
    run_checks(
        tab.web_view.clone(),
        risk_calls(&call).into(),
        found,
        Box::new(move |again| {
            set_awaiting(session, key, false);
            let again = match again {
                Ok(again) => again,
                Err(message) => return call.finish(Err(message)),
            };
            if again != checked {
                return call.finish(Err(TARGET_CHANGED.into()));
            }
            let mut call = call;
            for (name, target) in TARGET_ARGUMENTS.iter().zip(again.targets) {
                if let Some(target) = target {
                    call.arguments[*name] = json!(target);
                }
            }
            run_action(call, key);
        }),
    );
}

/// Confirmation reason if the script could read page data or send it elsewhere.
/// This is a heuristic: it also flags dynamic code and computed property access, which could hide
/// the other words.
fn script_risk(code: &str) -> Option<String> {
    const SENSITIVE: &[&str] = &[
        "cookie",
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "caches",
        "fetch(",
        "XMLHttpRequest",
        "sendBeacon",
        "WebSocket",
        "EventSource",
        "credentials",
        "Image(",
        ".src",
        "location",
        "open(",
        "postMessage",
        "eval(",
        "Function(",
        "import(",
        "atob(",
        "fromCharCode",
        "\\x",
        "\\u",
        "](",
        "window[",
        "document[",
        "globalThis[",
        "self[",
        "Reflect.",
        ".click(",
        "dispatchEvent",
        "submit",
    ];
    // Without whitespace, and also without comments, so that `fetch (` and `fetch/**/(` match.
    let compact = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_lowercase()
    };
    let forms = [compact(code), compact(&without_comments(code))];
    SENSITIVE
        .iter()
        .any(|word| {
            let word = word.to_lowercase();
            forms.iter().any(|form| form.contains(&word))
        })
        .then(|| tr!("agent-risk-script"))
}

/// JavaScript with block and line comments (including `<!--` and `-->` lines) removed, read
/// naively: comment markers inside strings also count, which only finds more words.
fn without_comments(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while !rest.is_empty() {
        let block = rest.find("/*");
        let line = ["//", "<!--", "-->"]
            .iter()
            .filter_map(|m| rest.find(m))
            .min();
        match (block, line) {
            (Some(b), l) if l.is_none_or(|l| b < l) => {
                out.push_str(&rest[..b]);
                rest = rest[b + 2..]
                    .split_once("*/")
                    .map_or("", |(_, after)| after);
            }
            (_, Some(l)) => {
                out.push_str(&rest[..l]);
                rest = rest[l..].split_once('\n').map_or("", |(_, after)| after);
                out.push('\n');
            }
            _ => {
                out.push_str(rest);
                rest = "";
            }
        }
    }
    out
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
    let handle = with_session(session, |s| s.scope.handle_for(key, &tab.scope)).flatten()?;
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
    match find_tab(key) {
        Some((_, tab)) => super::flows::with_locators(call, key, tab.web_view, run_action_now),
        None => call.finish(Err("the tab has been closed".into())),
    }
}

fn run_action_now(call: Call, key: u64) {
    let Some((controller, tab)) = find_tab(key) else {
        return call.finish(Err("the tab has been closed".into()));
    };
    if matches!(
        call.tool.as_str(),
        "devtools_command" | "network_mock" | "emulate" | "performance"
    ) {
        return super::devtools::run_action(call, &controller, &tab);
    }
    if call.tool == "cookies" {
        return super::cookies::run(call, &tab.web_view);
    }
    let web_view = tab.web_view.clone();
    let text = |name: &str| text_argument(&call.arguments, name);
    let action = match call.tool.as_str() {
        "click" => Some(PageCall::Click {
            reference: optional_text(&call.arguments, "ref"),
            x: call.arguments["x"].as_f64(),
            y: call.arguments["y"].as_f64(),
            button: text("button"),
            count: number(&call.arguments["count"], 1),
            modifiers: text("modifiers"),
        }),
        "hover" => Some(PageCall::Hover {
            reference: optional_text(&call.arguments, "ref"),
            x: call.arguments["x"].as_f64(),
            y: call.arguments["y"].as_f64(),
        }),
        "drag" => Some(PageCall::Drag {
            reference: optional_text(&call.arguments, "ref"),
            x: call.arguments["x"].as_f64(),
            y: call.arguments["y"].as_f64(),
            to_ref: optional_text(&call.arguments, "to_ref"),
            to_x: call.arguments["to_x"].as_f64(),
            to_y: call.arguments["to_y"].as_f64(),
            modifiers: text("modifiers"),
        }),
        "type" => Some(PageCall::Type {
            reference: text("ref"),
            text: text("text"),
            submit: call.arguments["submit"] == true,
        }),
        "press_key" => Some(PageCall::PressKey {
            key: text("key"),
            modifiers: text("modifiers"),
        }),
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
        return super::input::run(call, web_view, action);
    }
    let tool = call.tool.clone();
    match tool.as_str() {
        "run_javascript" => super::inspect::run_javascript(call, &web_view),
        "fetch" => super::requests::run_fetch(call, key, &web_view),
        "upload_file" => super::requests::run_upload(call, web_view),
        "upload_image" => super::capture::run_upload_image(call, web_view),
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
        "handle_dialog" => answer_dialog(call, web_view),
        "close_tab" => {
            super::release_closed_tab(call.session, key);
            controller.close_tab_by_id(tab.id);
            let closed = json!({ "closed": call.arguments["tab"] });
            call.text(&closed);
        }
        other => call.finish(Err(format!("unknown action {other}"))),
    }
}

fn answer_dialog(call: Call, web_view: Retained<WKWebView>) {
    let accept = call.arguments["accept"] == true;
    let id = call.arguments[DIALOG_ARGUMENT].as_u64().unwrap_or_default();
    let kind = crate::prompts::open_dialog(&web_view)
        .filter(|d| d.id == id)
        .map(|d| d.kind);
    let text = call.arguments["text"].as_str().map(str::to_owned);
    match kind {
        Some(kind) if crate::prompts::answer_dialog(&web_view, id, accept, text.as_deref()) => {
            let verb = if accept { "accepted" } else { "dismissed" };
            settle(call, web_view, format!("{verb} the {} dialog", kind.name()));
        }
        _ => call.finish(Err(
            "the dialog was answered or closed meanwhile, so it was not answered; read the page again".into(),
        )),
    }
}

/// Waits for the page to settle (and for any load that started to finish) before replying.
pub(super) fn settle(call: Call, web_view: Retained<WKWebView>, done: String) {
    let deadline = Instant::now() + Duration::from_secs_f64(LOAD_TIMEOUT);
    when_settled(web_view, SETTLE_LOADS, deadline, move |web_view| {
        when_loaded(web_view, seconds_until(deadline), move |web_view| {
            if crate::https_only::is_warning(&web_view) {
                return call.finish(Err(format!(
                    "{done}, but Noctis stopped the page: HTTPS-only mode is on and the site could not be opened over https. Only the user can choose to open it over http (on the warning page shown in the tab); tell the user if the page is needed"
                )));
            }
            if crate::security::shows_certificate_warning(&web_view) {
                return call.finish(Err(format!(
                    "{done}, but Noctis stopped the page: the site's certificate could not be verified, so the page may not be from the real site. Only the user can choose to show it anyway (on the warning page shown in the tab, then in Noctis's confirmation); tell the user if the page is needed"
                )));
            }
            if shows_internal_page(&web_view) {
                return call.finish(Err(format!("{done}, but {INTERNAL_PAGE}")));
            }
            if let Some(dialog) = agent_dialog(&web_view) {
                return call.finish(Ok(vec![Content::Text(format!(
                    "Done: {done}.\n\nThen the page opened {}, and it is paused until the dialog is answered. Answer it with handle_dialog (accept or dismiss); the user can also answer it on screen.",
                    dialog_description(&dialog)
                ))]));
            }
            // Attach the new page outline so the agent can continue without calling page_snapshot again.
            let target = web_view.clone();
            super::frames::snapshot(&target, move |result| {
                let outline = if let Ok(outline) = result {
                    outline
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

/// Calls `f` once the page's settle script finishes. While a load is under way (already, or
/// started meanwhile, which drops the script's completion), waits for it and settles the new page.
fn when_settled<F: FnOnce(Retained<WKWebView>) + 'static>(
    web_view: Retained<WKWebView>,
    loads: u32,
    deadline: Instant,
    f: F,
) {
    if web_view.is_loading() && loads > 0 {
        return when_loaded(web_view, seconds_until(deadline), move |web_view| {
            when_settled(web_view, loads - 1, deadline, f);
        });
    }
    let f = Rc::new(Cell::new(Some(f)));
    let after_script = f.clone();
    let target = web_view.clone();
    run_page_function_async(&web_view, &PageCall::Settle, move |_| {
        if let Some(f) = after_script.take() {
            f(target);
        }
    });
    watch_settle(web_view, loads, deadline, SETTLE_TIMEOUT, f);
}

fn watch_settle<F: FnOnce(Retained<WKWebView>) + 'static>(
    web_view: Retained<WKWebView>,
    loads: u32,
    deadline: Instant,
    remaining: f64,
    f: Rc<Cell<Option<F>>>,
) {
    after(SETTLE_POLL_INTERVAL, move || {
        let Some(next) = f.take() else { return };
        if web_view.is_loading() && loads > 0 {
            when_loaded(web_view, seconds_until(deadline), move |web_view| {
                when_settled(web_view, loads - 1, deadline, next);
            });
        } else if remaining <= SETTLE_POLL_INTERVAL {
            next(web_view);
        } else {
            f.set(Some(next));
            watch_settle(
                web_view,
                loads,
                deadline,
                remaining - SETTLE_POLL_INTERVAL,
                f,
            );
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
    let hidden = call.arguments["hidden"].as_bool().unwrap_or(false);
    super::request_approval(
        session,
        None,
        "open_tab",
        site.as_deref(),
        None,
        Box::new(move |answer| {
            if answer != super::Answer::Allowed {
                return call.finish(Err(answer.refusal("opening this site")));
            }
            let Some(space) = with_session(session, |s| s.space().clone()) else {
                return call.finish(Err("this session has ended".into()));
            };
            // Prefer a window with tabs in that space, else the frontmost normal window.
            let controllers = all_controllers();
            let controller = controllers
                .iter()
                .find(|c| {
                    c.agent_tabs()
                        .iter()
                        .any(|t| t.scope.space() == Some(&space))
                })
                .or_else(|| controllers.iter().find(|c| !c.is_private()))
                .cloned();
            let Some(controller) = controller else {
                return call.finish(Err("no browser window is open".into()));
            };
            let (id, web_view) = controller.open_background_tab(&space, hidden);
            let handle = with_session(session, |s| {
                s.scope.handle_for(id.raw(), &Scope::Space(space.clone()))
            })
            .flatten();
            let Some(handle) = handle else {
                return call.finish(Err("could not open the tab".into()));
            };
            with_session(session, |s| s.last_tab = Some(id.raw()));
            if let Err(message) = super::lock_tab(session, id.raw()) {
                return call.finish(Err(message));
            }
            // Recording starts before the first load, so it includes that load's traffic.
            let target = web_view.clone();
            super::devtools::touch(session, id.raw(), &target, move || {
                crate::webkit::load(&web_view, &url);
                crate::app::save_all_sessions();
                settle(
                    call,
                    web_view,
                    format!(
                        "opened {url} in a new {} tab {handle}",
                        if hidden { "hidden" } else { "background" }
                    ),
                );
            });
        }),
    );
}

/// Waits until every given condition holds, or loading finishes when none is given.
fn wait_for(call: Call, web_view: Retained<WKWebView>) {
    let timeout = call.arguments["timeout_ms"]
        .as_u64()
        .unwrap_or(DEFAULT_WAIT_MS)
        .min(MAX_WAIT_MS);
    #[expect(clippy::cast_precision_loss, reason = "an integer at most MAX_WAIT_MS")]
    let timeout = timeout as f64 / 1000.0;
    let arguments = &call.arguments;
    let condition = WaitCondition {
        text: optional_text(arguments, "text"),
        selector: optional_text(arguments, "selector"),
        role: optional_text(arguments, "role"),
        name: optional_text(arguments, "name"),
        url: optional_text(arguments, "url"),
        state: text_argument(arguments, "state"),
    };
    let none = condition.text.is_none()
        && condition.selector.is_none()
        && condition.role.is_none()
        && condition.url.is_none();
    if none {
        when_loaded(web_view, timeout, move |web_view| {
            if web_view.is_loading() {
                call.finish(Err("timed out while the page was still loading".into()));
            } else {
                call.text(&json!({ "loaded": true }));
            }
        });
        return;
    }
    poll_condition(call, web_view, PageCall::WaitFor(condition), timeout);
}

fn poll_condition(call: Call, web_view: Retained<WKWebView>, check: PageCall, remaining: f64) {
    let target = web_view.clone();
    run_page_function(&target, &check.clone(), move |result| {
        // A failed check during navigation (the page is being replaced) is retried.
        let matched = match result.and_then(decode::<WaitState>) {
            Ok(state) => state.matched,
            Err(message) if !web_view.is_loading() && remaining <= 0.0 => {
                return call.finish(Err(message));
            }
            Err(_) => false,
        };
        if matched {
            let url = web_view
                .url()
                .and_then(|u| u.absoluteString())
                .map_or_default(|u| u.to_string());
            call.text(&json!({ "matched": true, "url": url }));
        } else if remaining <= 0.0 {
            call.finish(Err("timed out before the condition was met".into()));
        } else {
            after(POLL_INTERVAL, move || {
                poll_condition(call, web_view, check, remaining - POLL_INTERVAL);
            });
        }
    });
}

fn seconds_until(deadline: Instant) -> f64 {
    deadline
        .saturating_duration_since(Instant::now())
        .as_secs_f64()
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
    after(LOAD_POLL_INTERVAL, move || {
        when_loaded(web_view, timeout - LOAD_POLL_INTERVAL, f);
    });
}

pub(super) use crate::cocoa::after;

/// Decodes a page helper result into its contract type.
pub(super) fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("{UNEXPECTED_RESULT}{e}"))
}

/// A non-empty string argument.
pub(super) fn optional_text(arguments: &Value, name: &str) -> Option<String> {
    arguments[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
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

/// Calls an agent page helper and passes its JSON return value. Calls with a frame's ref
/// (`f2e5`) run in that frame.
pub(super) fn run_page_function(
    web_view: &WKWebView,
    call: &PageCall,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    match super::frames::route(web_view, call) {
        Ok((frame, call)) => run_value_in(web_view, frame.map(|f| f.info).as_deref(), &call, done),
        Err(message) => done(Err(message)),
    }
}

/// [`run_page_function`] in a given frame (`None` for the main frame), without routing refs.
pub(super) fn run_page_function_in(
    web_view: &WKWebView,
    frame: Option<&WKFrameInfo>,
    call: &PageCall,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let call = serde_json::to_value(call).unwrap_or_default();
    run_value_in(web_view, frame, &call, done);
}

fn run_value_in(
    web_view: &WKWebView,
    frame: Option<&WKFrameInfo>,
    call: &Value,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let page = scripts::PAGE_AGENT;
    let expression = scripts::page_call_value(call);
    let script = format!(
        "{page}\n;(() => {{ try {{ return JSON.stringify({{ ok: {expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }} }})()"
    );
    let world = agent_world(web_view);
    evaluate_in(web_view, frame, &script, &world, done);
}

/// Async variant of run_page_function: awaits the returned Promise.
pub(super) fn run_page_function_async(
    web_view: &WKWebView,
    call: &PageCall,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    if shows_internal_page(web_view) {
        return done(Err(INTERNAL_PAGE.into()));
    }
    let (frame, call) = match super::frames::route(web_view, call) {
        Ok(routed) => routed,
        Err(message) => return done(Err(message)),
    };
    let page = scripts::PAGE_AGENT;
    let expression = scripts::page_call_value(&call);
    let body = format!(
        "{page}\n;try {{ return JSON.stringify({{ ok: await {expression} }}); }} \
         catch (e) {{ return JSON.stringify({{ error: String((e && e.message) || e) }}); }}"
    );
    let world = agent_world(web_view);
    let Some(pending) = in_flight(web_view, done) else {
        return;
    };
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with a result or nil and an error or nil.
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        complete(&pending, parse_result(result, error));
    });
    let frame = frame.map(|f| f.info);
    // SAFETY: Passes the function body, no arguments, the frame (nil for the main frame), the
    // world and a correctly typed handler.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(&body),
            None,
            frame.as_deref(),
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
    evaluate_in(web_view, None, script, world, done);
}

/// [`evaluate`] in a given frame (`None` for the main frame).
fn evaluate_in(
    web_view: &WKWebView,
    frame: Option<&WKFrameInfo>,
    script: &str,
    world: &WKContentWorld,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    if shows_internal_page(web_view) {
        return done(Err(INTERNAL_PAGE.into()));
    }
    let Some(pending) = in_flight(web_view, done) else {
        return;
    };
    let completion = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit calls this on the main thread with a result or nil and an error or nil.
        let (result, error) = unsafe { (result.as_ref(), error.as_ref()) };
        complete(&pending, parse_result(result, error));
    });
    // SAFETY: Passes the source, the frame (nil for the main frame), the world and a correctly
    // typed handler.
    unsafe {
        web_view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(script),
            frame,
            world,
            Some(&completion),
        );
    }
}

/// Appended to errors from actions that may have taken effect before the result was lost.
const MAY_HAVE_ACTED: &str = "\n\nThe action may have been performed anyway: the page did not return a result, as happens when a click or key press submits a form or navigates. Read the page again (page_snapshot) before retrying, so it is not done twice.";

/// Prefix of errors from WebKit, as opposed to errors the page script reports.
const SCRIPT_FAILED: &str = "script failed: ";

/// Prefix of `decode` errors, such as for an empty result from a page that went away.
const UNEXPECTED_RESULT: &str = "unexpected result from the page: ";

/// Reports an action's error, adding MAY_HAVE_ACTED when it may have been carried out anyway.
pub(super) fn finish_action_error(call: Call, message: String) {
    let message = if may_have_acted(&call.tool, &call.arguments, &message) {
        format!("{message}{MAY_HAVE_ACTED}")
    } else {
        message
    };
    call.finish(Err(message));
}

/// Whether an action that can submit or navigate failed after it may have been carried out: the
/// script's result was lost rather than the script reporting an error before acting.
fn may_have_acted(tool: &str, arguments: &Value, message: &str) -> bool {
    let submits = match tool {
        "click" | "press_key" | "select_option" => true,
        "type" => arguments["submit"] == true,
        _ => false,
    };
    submits && (message.starts_with(SCRIPT_FAILED) || message.starts_with(UNEXPECTED_RESULT))
}

/// Parses `{ ok: value }` or `{ error: message }`.
pub(super) fn parse_result(
    result: Option<&AnyObject>,
    error: Option<&NSError>,
) -> Result<Value, String> {
    if let Some(error) = error {
        return Err(format!("{SCRIPT_FAILED}{}", error.localizedDescription()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_open_only_web_urls() {
        assert!(web_url_of("https://a.example/x").is_ok());
        assert!(web_url_of("http://a.example/").is_ok());
        for other in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "noctis://settings",
            "mailto:a@example.com",
            "data:text/html,x",
            "about:blank",
            "a.example",
            "",
        ] {
            assert!(web_url_of(other).is_err(), "{other} was accepted");
        }
    }

    fn dialog(
        kind: crate::prompts::DialogKind,
        default_text: Option<&str>,
    ) -> crate::prompts::DialogInfo {
        crate::prompts::DialogInfo {
            id: 1,
            kind,
            message: "Delete everything?".into(),
            default_text: default_text.map(str::to_owned),
            host: "example.com".into(),
        }
    }

    #[test]
    fn file_frames_cover_only_what_was_listed() {
        let frames = |urls: &[&str], complete| FileFrames {
            urls: urls.iter().map(|u| (*u).to_owned()).collect(),
            complete,
        };
        let asked = frames(&["file:///a/b.html"], true);
        assert!(asked.covers(&frames(&[], true)));
        assert!(asked.covers(&frames(&["file:///a/b.html"], true)));
        assert!(!asked.covers(&frames(&["file:///secret.html"], true)));
        assert!(
            !asked.covers(&frames(&["file:///a/b.html"], false)),
            "no longer fully checked"
        );
        assert!(
            frames(&[], false).covers(&frames(&[], false)),
            "the user was told"
        );
        assert!(frames(&[], true).note().is_none());
        let note = frames(&["file:///a/b.html"], false).note().unwrap();
        assert!(note.contains("file:///a/b.html"));
        assert_eq!(note.lines().count(), 3);
    }

    #[test]
    fn only_answering_ok_to_a_confirm_or_prompt_is_confirmed() {
        use crate::prompts::DialogKind;
        let confirm = dialog(DialogKind::Confirm, None);
        let reason = dialog_reason(&confirm, true, None).expect("OK to a confirm is confirmed");
        assert!(reason.contains("Delete everything?"), "{reason}");
        assert_eq!(dialog_reason(&confirm, false, None), None, "cancel");
        let alert = dialog(DialogKind::Alert, None);
        assert_eq!(dialog_reason(&alert, true, None), None, "alert");
        let prompt = dialog(DialogKind::Prompt, Some("yes"));
        let reason = dialog_reason(&prompt, true, None).expect("entering text is confirmed");
        assert!(
            reason.contains("yes"),
            "the default text is shown: {reason}"
        );
        let reason =
            dialog_reason(&prompt, true, Some("typed")).expect("entering text is confirmed");
        assert!(
            reason.contains("typed"),
            "the given text is shown: {reason}"
        );
        assert_eq!(dialog_reason(&prompt, false, Some("typed")), None, "cancel");
    }

    #[test]
    fn dialog_errors_quote_the_dialog() {
        let confirm = dialog(crate::prompts::DialogKind::Prompt, Some("a \"b\""));
        for during in [false, true] {
            let error = dialog_error(&confirm, during);
            assert!(
                error.contains("a prompt dialog from example.com"),
                "{error}"
            );
            assert!(error.contains("\"Delete everything?\""), "{error}");
            assert!(error.contains(r#"(default text "a \"b\"")"#), "{error}");
            assert!(error.contains("handle_dialog"), "{error}");
        }
        assert!(dialog_error(&confirm, false).contains("nothing was done"));
    }

    #[test]
    fn long_dialog_text_is_cut_in_confirmations() {
        let long = "x".repeat(MAX_SHOWN_DIALOG_CHARS + 10);
        let shown = shown_dialog_text(&long);
        assert_eq!(shown.chars().count(), MAX_SHOWN_DIALOG_CHARS + 1);
        assert!(shown.ends_with('…'));
        assert_eq!(shown_dialog_text("short"), "short");
    }

    #[test]
    fn lost_results_of_submitting_actions_are_flagged() {
        let lost = "script failed: A JavaScript exception occurred";
        assert!(may_have_acted("click", &json!({}), lost));
        assert!(may_have_acted(
            "type",
            &json!({ "submit": true }),
            "unexpected result from the page: invalid type: null"
        ));
        assert!(!may_have_acted("type", &json!({}), lost), "no submit");
        assert!(
            !may_have_acted("click", &json!({}), "e3 is not on the page"),
            "reported by the page"
        );
        assert!(!may_have_acted("scroll", &json!({}), lost), "cannot submit");
    }

    fn checks_of(tool: &str, arguments: Value) -> Vec<Value> {
        let call = Call::nested(
            Origin {
                session: SessionId::from_raw(1),
                connection: 0,
                stops: 0,
            },
            tool.into(),
            arguments,
            Box::new(|_| {}),
        );
        risk_calls(&call)
            .iter()
            .map(|c| serde_json::to_value(c).unwrap())
            .collect()
    }

    #[test]
    fn actions_that_press_controls_are_checked() {
        let drag = checks_of("drag", json!({ "ref": "e1", "to_ref": "e2" }));
        assert_eq!(drag.len(), 2, "both ends of a drag");
        assert_eq!(drag[0]["args"]["tool"], "click");
        assert_eq!(drag[0]["args"]["ref"], "e1");
        assert_eq!(drag[1]["args"]["ref"], "e2");
        let points = checks_of(
            "drag",
            json!({ "x": 1.0, "y": 2.0, "to_x": 3.0, "to_y": 4.0 }),
        );
        assert_eq!(points[1]["args"]["x"], 3.0);
        let key = checks_of("press_key", json!({ "key": " " }));
        assert_eq!(
            key[0]["args"]["key"], " ",
            "Space is judged as well as Enter"
        );
        let stray = checks_of(
            "press_key",
            json!({ "key": "Enter", "ref": "f99e1", "x": 1.0, "y": 2.0 }),
        );
        assert_eq!(
            stray[0]["args"]["ref"],
            Value::Null,
            "press_key takes no ref"
        );
        assert_eq!(stray[0]["args"]["x"], Value::Null);
        let typed = checks_of("type", json!({ "ref": "e1", "submit": true }));
        assert_eq!(typed[0]["args"]["submit"], true);
        assert_eq!(checks_of("scroll", json!({})), Vec::<Value>::new());
    }

    #[test]
    fn pages_are_approved_for_their_real_origin() {
        let site = |origin: &str| PageSite::Site(origin.to_owned());
        assert_eq!(page_site("https://a.com/x?y", None), site("https://a.com"));
        assert_eq!(
            page_site("blob:https://a.com/1234", None),
            site("https://a.com"),
            "a blob: URL belongs to the origin that made it"
        );
        assert!(matches!(
            page_site("blob:null/1234", None),
            PageSite::Unknown(_)
        ));
        assert!(matches!(
            page_site("file:///Users/a/b.html", None),
            PageSite::File(_)
        ));
        assert!(matches!(
            page_site("data:text/html,hi", None),
            PageSite::Unknown(_)
        ));
        assert_eq!(page_site("about:blank", None), PageSite::Blank);
        assert_eq!(page_site("", None), PageSite::Blank, "a new tab");
        assert_eq!(
            page_site("about:blank", Some("https://a.com")),
            site("https://a.com"),
            "a blank page belongs to the page that opened it"
        );
        assert!(matches!(page_site("", Some("file://")), PageSite::File(_)));
        assert!(matches!(
            page_site("about:blank", Some("://")),
            PageSite::Unknown(_)
        ));
    }

    #[test]
    fn pages_without_a_site_say_why_they_are_asked() {
        let file = Target::page(PageSite::File("file:///a.html".into()));
        let reason = file.reason(None).expect("asked every time");
        assert!(reason.contains("file:///a.html"));
        let both = file.reason(Some("risky".into())).unwrap();
        assert!(both.starts_with(&reason) && both.ends_with("risky"));
        assert_eq!(Target::page(PageSite::Blank).reason(None), None);
        assert_eq!(
            Target::page(PageSite::Site("https://a.com".into())).reason(None),
            None
        );
        let fetch = Target {
            page: Some(PageSite::Unknown("data:,".into())),
            site: Some("https://b.com".into()),
            frame: None,
        };
        assert_eq!(fetch.reason(None), None, "looked up for its own site");
    }

    #[test]
    fn actions_in_frames_are_approved_for_the_frame() {
        let target = Target {
            page: Some(PageSite::Site("https://shop.com".into())),
            site: None,
            frame: Some((2, PageSite::Site("https://ads.com".into()))),
        };
        assert_eq!(target.site().as_deref(), Some("https://ads.com"));
        assert_eq!(
            target.reason(None),
            None,
            "asked like other actions on the site"
        );
        let reason = target.reason(Some("upload".into())).unwrap();
        assert!(reason.contains("https://ads.com") && reason.contains("https://shop.com"));
        assert!(target.recipient().contains("https://ads.com"));
        let opaque = Target {
            frame: Some((3, PageSite::Unknown("://".into()))),
            ..target
        };
        assert_eq!(opaque.site(), None, "not the page's site");
        assert!(opaque.reason(None).is_some(), "asked every time");
    }

    #[test]
    fn noctis_pages_are_internal() {
        assert!(is_internal_page("noctis://downloads"));
        assert!(is_internal_page("webkit-extension://ABC/options.html"));
        assert!(!is_internal_page("https://example.com/"));
        assert!(!is_internal_page(""), "blank tab");
    }

    #[test]
    fn script_risk_sees_through_spacing_and_comments() {
        for code in [
            "fetch ('https://x')",
            "fetch\n('https://x')",
            "fetch/* no */('https://x')",
            "fetch // no\n('https://x')",
            "document . cookie",
            "new Image ()",
            "el .click ()",
            "const u = 'https://a'; fetch('https://x')",
            "x\n<!-- y\nfetch('https://x')",
        ] {
            assert!(script_risk(code).is_some(), "{code}");
        }
        assert!(script_risk("return document.title // the title").is_none());
        assert!(script_risk("/* list */ return [1, 2].length").is_none());
    }

    #[test]
    fn script_steps() {
        use ScriptStep::{AsOtherActions, AskEveryTime, AskFirst, Run};
        assert_eq!(
            script_step(true, true, true, false),
            AskEveryTime,
            "flagged, site denied"
        );
        assert_eq!(
            script_step(true, true, false, true),
            AskEveryTime,
            "flagged, granted"
        );
        assert_eq!(
            script_step(false, true, true, false),
            AsOtherActions,
            "site denied"
        );
        assert_eq!(
            script_step(false, true, true, true),
            AsOtherActions,
            "denied after granting"
        );
        assert_eq!(
            script_step(false, false, false, false),
            AsOtherActions,
            "no site"
        );
        assert_eq!(script_step(false, true, false, true), Run);
        assert_eq!(script_step(false, true, false, false), AskFirst);
    }

    #[test]
    fn line_breaks_in_typed_text_are_judged_like_enter() {
        let typed = checks_of("type", json!({ "ref": "e1", "text": "a\nb" }));
        assert_eq!(typed[0]["args"]["key"], "Enter");
        let typed = checks_of("type", json!({ "ref": "e1", "text": "a\rb" }));
        assert_eq!(typed[0]["args"]["key"], "Enter");
        let plain = checks_of("type", json!({ "ref": "e1", "text": "ab" }));
        assert_eq!(plain[0]["args"]["key"], Value::Null);
    }

    #[test]
    fn comments_are_removed() {
        assert_eq!(without_comments("a/* b */c// d\ne"), "ac\ne");
        assert_eq!(without_comments("a/* open"), "a");
    }

    #[test]
    fn script_grants_are_per_conversation() {
        let grant = |session, connection| ScriptGrant {
            session: SessionId::from_raw(session),
            connection,
            space: SpaceId::new("s"),
            site: "https://a.example".into(),
        };
        SCRIPT_GRANTS.with(|all| {
            let mut all = all.borrow_mut();
            all.insert(grant(1, 1));
            all.insert(grant(1, 2));
            all.insert(grant(2, 0));
        });
        forget_scripts(SessionId::from_raw(1), Some(1));
        let left = || SCRIPT_GRANTS.with(|all| all.borrow().len());
        assert_eq!(left(), 2, "only the closed connection's grant goes");
        assert!(SCRIPT_GRANTS.with(|all| all.borrow().contains(&grant(1, 2))));
        forget_scripts(SessionId::from_raw(1), None);
        assert_eq!(left(), 1, "the session's grants go when it ends");
        forget_scripts(SessionId::from_raw(2), None);
    }

    #[test]
    fn script_risk_flags_data_access() {
        assert!(script_risk("document.cookie").is_some(), "cookie");
        assert!(script_risk("fetch('https://x')").is_some(), "network");
        assert!(script_risk("document.title").is_none(), "harmless");
        assert!(
            script_risk("return document.querySelectorAll('img').length").is_none(),
            "harmless query"
        );
    }

    #[test]
    fn script_risk_flags_hidden_access_and_actions() {
        assert!(
            script_risk(r#"document["coo"+"kie"]"#).is_some(),
            "computed"
        );
        assert!(
            script_risk(r#"window["fe"+"tch"]("/x")"#).is_some(),
            "computed call"
        );
        assert!(script_risk("eval(atob('Zm9v'))").is_some(), "dynamic code");
        assert!(script_risk("new Image().src = u").is_some(), "beacon");
        assert!(script_risk("button.click()").is_some(), "click");
        assert!(script_risk("form.requestSubmit()").is_some(), "submit");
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
