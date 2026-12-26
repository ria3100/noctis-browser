// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! App side of the AI agent integration.
//!
//! - Session: one conversation, bound to a single space at creation and never moved.
//! - `server`: socket that accepts connections from the relay (`noctis-agent`) agents launch.
//! - `exec`: tool execution, on the main thread and confined to the session's space.
//! - `process`: launching and talking to agent processes (Claude Code, agy).
//!
//! The relay only sends a token; Noctis decides the space from it.

pub(crate) mod capture;
pub(crate) mod client_config;
pub(crate) mod clients;
mod cookies;
mod devtools;
mod exec;
mod flows;
mod frames;
mod input;
mod inspect;
mod process;
mod program;
mod requests;
mod server;
mod space_offer;
pub(crate) mod translate;

pub(crate) use input::is_agent_key_event;

use std::cell::{Cell, RefCell};
use std::io::Read;

use block2::RcBlock;
use noctis_agent::adapter::{AgentEvent, AgentKind, ModelSettings, ToolStatus, uuid_v4};
use noctis_agent::instructions::Instructions;
use noctis_agent::scope::{SessionScope, TabKey};

use crate::space::SpaceId;
use noctis_agent::transcript::{Approval, Change, Item, Notice, NoticeLevel, Transcript};
use objc2_foundation::NSOperationQueue;
use serde_json::{Value, json};

/// Unique for the app's lifetime, starting at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SessionId(u64);

impl SessionId {
    pub(crate) fn raw(self) -> u64 {
        self.0
    }

    pub(crate) fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "busy, auto-approve, restart-pending and terminal change independently"
)]
pub(crate) struct Session {
    pub(crate) id: SessionId,
    /// UUID used for persistence; also the session folder name.
    key: String,
    kind: AgentKind,
    scope: SessionScope,
    endpoint: Endpoint,
    /// Unix seconds.
    created: i64,
    /// Agent-side conversation ID once started; the next launch resumes it.
    conversation: Option<String>,
    /// `None` when stopped; relaunched on the next message.
    agent: Option<process::Running>,
    busy: bool,
    /// Used when a tool call omits `tab`.
    last_tab: Option<TabKey>,
    transcript: Transcript,
    /// Operate without asking; chosen per session by the user.
    auto_approve: bool,
    settings: ModelSettings,
    /// The model changed, so restart Claude Code after the current turn.
    restart_after_turn: bool,
    /// Tabs this session is operating; other sessions cannot touch them. Released after the turn.
    locked_tabs: Vec<TabKey>,
    approvals: Vec<(String, ApprovalReply)>,
    next_approval: u64,
    /// Session used by the external agent in the space's terminal (one per space).
    terminal: bool,
    /// The recipe that started this conversation: confirmations wait longer and are notified.
    recipe: Option<String>,
    /// Times the user stopped the agent; calls started before the last stop do not run more steps.
    stops: u64,
}

impl Session {
    pub(crate) fn space(&self) -> &SpaceId {
        self.scope.space()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SessionSummary {
    pub(crate) id: SessionId,
    pub(crate) space: SpaceId,
    pub(crate) kind: AgentKind,
    pub(crate) title: String,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Update {
    Changed(SessionId, Change),
    /// Redraw the whole transcript (/clear).
    Reset(SessionId),
    /// Busy state changed.
    State(SessionId),
    List,
}

thread_local! {
    static SESSIONS: RefCell<Vec<Session>> = const { RefCell::new(Vec::new()) };
    static LAST_SESSION_ID: Cell<u64> = const { Cell::new(0) };
    static OBSERVER: RefCell<Option<Observer>> = const { RefCell::new(None) };
}

pub(crate) struct Endpoint {
    pub(crate) socket: std::path::PathBuf,
    pub(crate) token: String,
}

type Observer = Box<dyn Fn(Update)>;

pub(crate) fn set_observer(observer: impl Fn(Update) + 'static) {
    OBSERVER.with(|cell| *cell.borrow_mut() = Some(Box::new(observer)));
}

fn notify(update: Update) {
    OBSERVER.with(|cell| {
        if let Some(observer) = cell.borrow().as_ref() {
            observer(update);
        }
    });
}

/// `None` if the socket cannot be opened.
pub(crate) fn create_session(space: &SpaceId, kind: AgentKind) -> Option<SessionId> {
    create_session_for(space, kind, false, None)
}

/// A conversation started by the recipe named `recipe`.
pub(crate) fn create_recipe_session(
    space: &SpaceId,
    kind: AgentKind,
    recipe: &str,
) -> Option<SessionId> {
    create_session_for(space, kind, false, Some(recipe.to_owned()))
}

fn create_session_for(
    space: &SpaceId,
    kind: AgentKind,
    terminal: bool,
    recipe: Option<String>,
) -> Option<SessionId> {
    let key = uuid_v4(random_bytes()?);
    let id = insert_session(SavedSession {
        key,
        space: space.clone(),
        kind,
        created: crate::library::now(),
        conversation: None,
        transcript: Transcript::default(),
        auto_approve: false,
        settings: ModelSettings::default(),
        had_token: false,
        terminal,
        recipe,
    })?;
    save(id);
    notify(Update::List);
    Some(id)
}

struct SavedSession {
    key: String,
    space: SpaceId,
    kind: AgentKind,
    created: i64,
    conversation: Option<String>,
    transcript: Transcript,
    auto_approve: bool,
    settings: ModelSettings,
    /// The file still holds a connection token from an earlier version, which is removed: tokens
    /// are made at each launch and kept in memory only.
    had_token: bool,
    terminal: bool,
    recipe: Option<String>,
}

fn insert_session(saved: SavedSession) -> Option<SessionId> {
    let socket = server::start()?;
    let id = SessionId(LAST_SESSION_ID.with(|last| {
        last.set(last.get() + 1);
        last.get()
    }));
    let token = random_token()?;
    server::allow(&token, id, saved.kind == AgentKind::External);
    let next_approval = last_item_number(&saved.transcript);
    SESSIONS.with(|sessions| {
        sessions.borrow_mut().push(Session {
            id,
            key: saved.key,
            kind: saved.kind,
            scope: SessionScope::new(saved.space),
            endpoint: Endpoint { socket, token },
            created: saved.created,
            conversation: saved.conversation,
            agent: None,
            busy: false,
            last_tab: None,
            transcript: saved.transcript,
            auto_approve: saved.auto_approve,
            settings: saved.settings,
            restart_after_turn: false,
            locked_tabs: Vec::new(),
            approvals: Vec::new(),
            next_approval,
            terminal: saved.terminal,
            recipe: saved.recipe,
            stops: 0,
        });
    });
    Some(id)
}

/// Largest `n` among the transcript's `a{n}` approval and `x{n}` tool ids, so new ids never repeat
/// those of a restored transcript.
fn last_item_number(transcript: &Transcript) -> u64 {
    transcript
        .items()
        .iter()
        .filter_map(|item| match item {
            Item::Approval { id, .. } => id.strip_prefix('a'),
            Item::Tool { id, .. } => id.strip_prefix('x'),
            _ => None,
        })
        .filter_map(|number| number.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
}

/// Loads the saved sessions of every space at startup. Also opens the
/// socket so external agents configured with Noctis can connect at any time.
pub(crate) fn load_sessions() {
    server::set_external_allowed(crate::window::settings::agent_connections_allowed());
    server::start();
    if crate::profile::is_temporary() {
        return;
    }
    let mut saved: Vec<SavedSession> = crate::space::all()
        .into_iter()
        .filter_map(|space| {
            let entries = std::fs::read_dir(process::conversations_dir(&space.id)?).ok()?;
            Some((space.id, entries))
        })
        .flat_map(|(space, entries)| {
            entries
                .flatten()
                .filter_map(|entry| read_saved(&entry.path()))
                .filter(move |session| session.space == space)
        })
        .collect();
    saved.sort_by_key(|s| s.created);
    for session in saved {
        let had_token = session.had_token;
        if let Some(id) = insert_session(session)
            && had_token
        {
            save(id);
        }
    }
}

fn read_saved(dir: &std::path::Path) -> Option<SavedSession> {
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("session.json")).ok()?).ok()?;
    let chat: Value = std::fs::read_to_string(dir.join("chat.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    let key = meta["key"].as_str()?.to_owned();
    // Skip folders whose name does not match their key.
    if dir.file_name()?.to_str()? != key {
        return None;
    }
    Some(SavedSession {
        key,
        space: SpaceId::new(meta["space"].as_str()?),
        kind: AgentKind::from_key(meta["kind"].as_str()?)?,
        created: meta["created"].as_i64().unwrap_or_default(),
        conversation: meta["conversation"].as_str().map(str::to_owned),
        transcript: Transcript::from_json(&chat),
        auto_approve: meta["auto_approve"] == true,
        settings: ModelSettings {
            model: meta["model"].as_str().map(str::to_owned),
            effort: meta["effort"].as_str().map(str::to_owned),
            delegate: meta["delegate"] == true,
        },
        had_token: meta.get("token").is_some(),
        terminal: meta["terminal"] == true,
        recipe: meta["recipe"].as_str().map(str::to_owned),
    })
}

fn save(id: SessionId) {
    if crate::profile::is_temporary() {
        return;
    }
    with_session(id, |session| {
        let mut meta = json!({
            "key": session.key,
            "space": session.space(),
            "kind": session.kind.key(),
            "created": session.created,
            "conversation": session.conversation,
            "auto_approve": session.auto_approve,
            "model": session.settings.model,
            "effort": session.settings.effort,
            "delegate": session.settings.delegate,
        });
        if session.terminal {
            meta["terminal"] = json!(true);
        }
        if let Some(recipe) = &session.recipe {
            meta["recipe"] = json!(recipe);
        }
        process::write_session_files(
            session.space(),
            &session.key,
            &meta.to_string(),
            &session.transcript.to_json().to_string(),
        );
    });
}

/// Persistent session key, used to save tab-to-chat links.
pub(crate) fn session_key(id: SessionId) -> Option<String> {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.key.clone())
    })
}

pub(crate) fn session_for_key(key: &str) -> Option<SessionId> {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.id)
    })
}

pub(crate) fn sessions() -> Vec<SessionSummary> {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .map(|s| SessionSummary {
                id: s.id,
                space: s.space().clone(),
                kind: s.kind,
                title: s
                    .transcript
                    .first_user_text()
                    .unwrap_or_default()
                    .to_owned(),
            })
            .collect()
    })
}

/// The agent's name in confirmations: the model family for conversations in Noctis, the
/// identified program for external agents.
pub(crate) fn display_name(id: SessionId) -> String {
    let found = with_session(id, |s| {
        let key = s.key.clone();
        (s.kind, s.settings.model.clone(), key)
    });
    let name = match found {
        Some((AgentKind::ClaudeCode, ..)) => Some("Claude".to_owned()),
        Some((AgentKind::Agy, model, _)) => Some(
            model
                .as_deref()
                .and_then(known_agent_name)
                .unwrap_or("Gemini")
                .to_owned(),
        ),
        Some((AgentKind::External, _, key)) => clients::approved()
            .into_iter()
            .find(|a| a.session_key() == key)
            .map(|a| {
                known_agent_name(&a.path)
                    .or_else(|| known_agent_name(&a.name))
                    .map_or(a.name, str::to_owned)
            }),
        None => None,
    };
    name.filter(|n| !n.is_empty())
        .unwrap_or_else(|| tr!("agent-name-unknown"))
}

/// The name of a new conversation's agent of `kind` (its model not chosen yet).
pub(crate) fn kind_display_name(kind: AgentKind) -> String {
    match kind {
        AgentKind::ClaudeCode => "Claude".to_owned(),
        AgentKind::Agy => "Gemini".to_owned(),
        AgentKind::External => tr!("agent-name-unknown"),
    }
}

/// The product name for a model ID or program path that names a known agent.
fn known_agent_name(text: &str) -> Option<&'static str> {
    const NAMES: [(&str, &str); 6] = [
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("cursor", "Cursor"),
        ("gemini", "Gemini"),
        ("opencode", "OpenCode"),
        ("gpt", "GPT"),
    ];
    let text = text.to_lowercase();
    NAMES
        .iter()
        .find(|(word, _)| text.contains(word))
        .map(|(_, name)| *name)
}

pub(crate) fn transcript_json(id: SessionId) -> Value {
    with_session(id, |s| s.transcript.to_json()).unwrap_or(Value::Null)
}

pub(crate) fn item_json(id: SessionId, index: usize) -> Value {
    with_session(id, |s| s.transcript.items().get(index).map(Item::to_json))
        .flatten()
        .unwrap_or(Value::Null)
}

pub(crate) fn is_busy(id: SessionId) -> bool {
    with_session(id, |s| s.busy).unwrap_or(false)
}

/// Whether the conversation waits for the user to confirm an action.
pub(crate) fn session_awaits_approval(id: SessionId) -> bool {
    with_session(id, |s| !s.approvals.is_empty()).unwrap_or(false)
}

/// Whether a conversation in `space` waits for the user to confirm an action.
pub(crate) fn awaits_approval(space: &SpaceId) -> bool {
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .any(|s| s.space() == space && !s.approvals.is_empty())
    })
}

/// Sends a user message, launching the agent if stopped (resuming any conversation).
/// `tabs` are attached tabs; only those in the session's space are passed on, by ID, title and URL.
pub(crate) fn send_prompt(id: SessionId, text: &str, tabs: &[TabKey]) {
    send_prompt_as(id, text, text, tabs);
}

/// Sends `sent` to the agent, showing `shown` as the user's message (the same text without the
/// untrusted-content marks around page text).
pub(crate) fn send_prompt_as(id: SessionId, shown: &str, sent: &str, tabs: &[TabKey]) {
    if with_session(id, |s| s.kind == AgentKind::External).unwrap_or(true) {
        return;
    }
    let attached: Vec<exec::AttachedTab> = tabs
        .iter()
        .filter_map(|key| exec::attach(id, *key))
        .collect();
    let first = with_session(id, |s| s.transcript.is_empty()).unwrap_or(false);
    let change = with_session(id, |s| {
        s.transcript.push(Item::User {
            text: shown.to_owned(),
            tabs: attached.iter().map(|t| t.title.clone()).collect(),
        })
    });
    let prompt = exec::prompt_with_tabs(sent, &attached);
    let text = prompt.as_str();
    if let Some(change) = change {
        notify(Update::Changed(id, change));
    }
    let error = with_session(id, |session| {
        if session.agent.is_none() {
            let (conversation, resume) = match &session.conversation {
                Some(conversation) => (conversation.clone(), true),
                // For Claude Code we choose the conversation ID so its records can be deleted later.
                None => (uuid_v4(random_bytes()?), false),
            };
            match process::spawn(
                id,
                session.kind,
                process::session_dir(session.space(), &session.key),
                &session.endpoint,
                &conversation,
                resume,
                &session.settings,
                || side_panel_instructions(session.space()),
            ) {
                Ok(running) => session.agent = Some(running),
                Err(error) => return Some(error),
            }
        }
        let running = session.agent.as_mut()?;
        process::prompt(running, text);
        session.busy = true;
        None
    })
    .flatten();
    notify(Update::State(id));
    if first {
        notify(Update::List);
    }
    save(id);
    if let Some(error) = error {
        agent_event(id, &AgentEvent::Error(error));
    }
}

/// What a new conversation in `space` is told: the space's name as it is now and the "About this
/// space" section of its AGENTS.md.
fn side_panel_instructions(space: &SpaceId) -> Instructions {
    let name = crate::space::get(space).map_or_default(|s| s.name);
    let about = crate::space::working_folder(space)
        .and_then(|dir| noctis_agent::instructions::read_about(&dir.join("AGENTS.md")));
    Instructions::new(
        &name,
        about.as_ref(),
        crate::window::settings::terminal_enabled(),
    )
}

pub(crate) fn cancel(id: SessionId) {
    stop_running(id);
    let events = with_session(id, |session| session.agent.as_mut().map(process::cancel))
        .flatten()
        .unwrap_or_default();
    for event in events {
        agent_event(id, &event);
    }
}

/// Stops the session's running program, batches and flows: calls made before now run no more
/// steps.
fn stop_running(id: SessionId) {
    with_session(id, |s| s.stops += 1);
    program::release(id);
}

/// The value calls started now carry, compared by [`is_stopped`].
fn stop_count(id: SessionId) -> u64 {
    with_session(id, |s| s.stops).unwrap_or_default()
}

/// Whether the user stopped the agent after a call carrying `stops` started.
fn is_stopped(id: SessionId, stops: u64) -> bool {
    with_session(id, |s| s.stops != stops).unwrap_or(true)
}

/// Handles an agent event on the main thread: updates session state and transcript, then notifies the UI.
fn agent_event(id: SessionId, event: &AgentEvent) {
    let result = with_session(id, |session| {
        let mut state_changed = false;
        match event {
            AgentEvent::Ready { conversation } => session.conversation = Some(conversation.clone()),
            AgentEvent::TurnEnd { .. } | AgentEvent::Error(_) => {
                state_changed = session.busy;
                session.busy = false;
            }
            _ => {}
        }
        (session.transcript.apply(event), state_changed)
    });
    let Some((changes, state_changed)) = result else {
        return;
    };
    for change in changes {
        notify(Update::Changed(id, change));
    }
    if state_changed {
        notify(Update::State(id));
    }
    if matches!(event, AgentEvent::TurnEnd { .. } | AgentEvent::Error(_)) {
        finish_turn(id);
    }
    if matches!(
        event,
        AgentEvent::Ready { .. } | AgentEvent::TurnEnd { .. } | AgentEvent::Error(_)
    ) {
        save(id);
    }
}

/// Seconds to wait for an answer before treating a confirmation as declined.
const APPROVAL_TIMEOUT: f64 = 45.0;

/// The same for conversations started by a recipe, which often run unattended.
const RECIPE_APPROVAL_TIMEOUT: f64 = 60.0 * 60.0;

/// How the user answered a confirmation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Allowed,
    Denied,
    /// Nothing within APPROVAL_TIMEOUT (RECIPE_APPROVAL_TIMEOUT for recipes).
    NoResponse,
}

impl Answer {
    fn from_allowed(allowed: bool) -> Self {
        if allowed { Self::Allowed } else { Self::Denied }
    }

    /// The error for the agent when not allowed; `action` names what was not done.
    pub(super) fn refusal(self, action: &str) -> String {
        if self == Self::NoResponse {
            format!(
                "the user did not respond to the confirmation in time, so {action} was not done; ask the user what to do instead"
            )
        } else {
            format!("the user did not allow {action}; ask the user what to do instead")
        }
    }
}

type ApprovalReply = Box<dyn FnOnce(Answer)>;

/// End of turn: release locked tabs, deny pending approvals and stop recording.
fn finish_turn(id: SessionId) {
    capture::stop_recording(id);
    let (tabs, approvals) = with_session(id, |s| {
        if std::mem::take(&mut s.restart_after_turn) {
            stop_agent(s);
        }
        (
            std::mem::take(&mut s.locked_tabs),
            std::mem::take(&mut s.approvals),
        )
    })
    .unwrap_or_default();
    for key in tabs {
        exec::set_operating(key, false);
    }
    for (approval, done) in approvals {
        set_approval_state(id, &approval, Approval::Denied);
        done(Answer::Denied);
    }
}

/// Locks a tab for this session; fails if another session holds it.
fn lock_tab(id: SessionId, key: TabKey) -> Result<(), String> {
    let taken = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .any(|s| s.id != id && s.locked_tabs.contains(&key))
    });
    if taken {
        return Err(
            "another chat is operating this tab right now; use a different tab or open a new one"
                .into(),
        );
    }
    let newly = with_session(id, |s| {
        if s.locked_tabs.contains(&key) {
            false
        } else {
            s.locked_tabs.push(key);
            true
        }
    })
    .unwrap_or(false);
    if newly {
        exec::set_operating(key, true);
    }
    Ok(())
}

/// Releases the tab and its ID before the agent closes it.
fn release_closed_tab(id: SessionId, key: TabKey) {
    with_session(id, |s| {
        s.locked_tabs.retain(|k| *k != key);
        s.scope.forget(key);
        if s.last_tab == Some(key) {
            s.last_tab = None;
        }
    });
}

/// A tab's page committed. On Noctis and extension pages the inspector agents attached stops
/// recording.
pub(crate) fn page_committed(web_view: &objc2_web_kit::WKWebView) {
    if exec::shows_internal_page(web_view) {
        devtools::detach(web_view);
    }
}

/// A page opened an alert, confirm or prompt: agent calls waiting for its scripts end now
/// instead of waiting for the answer.
pub(crate) fn page_dialog_opened(web_view: &objc2_web_kit::WKWebView) {
    exec::fail_in_flight(web_view);
}

/// The user clicked or typed in a tab: stop recording it and the agent operating it, and tell
/// the chat.
pub(crate) fn user_interacted(key: TabKey) {
    // External agents hold no tab between calls, so recordings stop by tab.
    capture::stop_recording_tab(key);
    let id = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.locked_tabs.contains(&key))
            .map(|s| s.id)
    });
    let Some(id) = id else { return };
    let busy = is_busy(id);
    stop_running(id);
    finish_turn(id);
    if busy {
        cancel(id);
        let change = with_session(id, |s| {
            s.transcript.push(Item::Notice {
                level: NoticeLevel::Info,
                notice: Notice::Interrupted,
            })
        });
        if let Some(change) = change {
            notify(Update::Changed(id, change));
        }
        save(id);
    }
}

/// Approval for a site action: `done(true)` immediately if auto-approve is on or the site is allowed,
/// `done(false)` if the site is recorded as denied, otherwise asks in the chat and waits.
/// `tab` is the tab the action targets, where the confirmation is shown too.
fn request_approval(
    id: SessionId,
    tab: Option<u64>,
    tool: &str,
    site: Option<&str>,
    reason: Option<String>,
    done: ApprovalReply,
) {
    let Some((space, auto)) = with_session(id, |s| (s.space().clone(), s.auto_approve)) else {
        done(Answer::Denied);
        return;
    };
    if !crate::space::has_space(&space) {
        done(Answer::Denied);
        return;
    }
    let recorded = site.and_then(|site| crate::site_permissions::agent_allowed(&space, site));
    let step = approval_step(&ApprovalFacts {
        recorded,
        has_site: site.is_some(),
        has_reason: reason.is_some(),
        risky_only: crate::window::settings::agent_confirms_risky_only(),
        auto,
    });
    match step {
        ApprovalStep::Deny => done(Answer::Denied),
        ApprovalStep::Allow => done(Answer::Allowed),
        ApprovalStep::AllowRecorded => {
            if let Some(site) = site {
                crate::site_permissions::touch_agent(&space, site);
            }
            done(Answer::Allowed);
        }
        ApprovalStep::Ask => ask_approval(id, tab, tool, site.unwrap_or_default(), reason, done),
    }
}

/// What is known when an agent action needs approval.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about one action, compared in tests"
)]
struct ApprovalFacts {
    /// The user's recorded choice for agent actions on the site.
    recorded: Option<bool>,
    /// False on pages without a site (e.g. a blank page), where there is nothing to protect.
    has_site: bool,
    /// The action is risky (e.g. irreversible) and is asked every time.
    has_reason: bool,
    /// Settings confirm only hard-to-undo actions.
    risky_only: bool,
    /// The conversation does not confirm page actions.
    auto: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum ApprovalStep {
    Deny,
    Allow,
    /// Allowed by the user's recorded choice for the site.
    AllowRecorded,
    Ask,
}

/// A site the user set to Don't Allow is refused before anything else; otherwise risky actions
/// are asked every time, and the settings, the conversation and the recorded choice decide.
fn approval_step(facts: &ApprovalFacts) -> ApprovalStep {
    let &ApprovalFacts {
        recorded,
        has_site,
        has_reason,
        risky_only,
        auto,
    } = facts;
    if has_site && recorded == Some(false) {
        ApprovalStep::Deny
    } else if has_reason {
        ApprovalStep::Ask
    } else if !has_site || risky_only {
        ApprovalStep::Allow
    } else if recorded == Some(true) {
        ApprovalStep::AllowRecorded
    } else if auto {
        ApprovalStep::Allow
    } else {
        ApprovalStep::Ask
    }
}

/// `text` as a confirmation may show it: every line break as `\n`, and every other control
/// character, those that reorder text included, as U+FFFD, so it cannot hide or disguise what
/// stands around it.
fn shown_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => '\n',
            '\t' => ' ',
            '\u{61c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => char::REPLACEMENT_CHARACTER,
            c if c.is_control() => char::REPLACEMENT_CHARACTER,
            c => c,
        })
        .collect()
}

/// As `shown_text`, for a name that stays on its line.
pub(crate) fn shown_name(name: &str) -> String {
    shown_text(name).replace('\n', " ")
}

/// What the approval bar says: the agent, the action and the site; or, with a `reason` to ask,
/// the agent and the site first and the reason under its own label. And whether the answer may be
/// remembered for the site.
fn approval_text(agent: &str, tool: &str, site: &str, reason: Option<&str>) -> (String, bool) {
    let agent = shown_name(agent);
    let site = shown_name(site);
    match reason.map(shown_text) {
        Some(reason) if site.is_empty() => (
            tr!("window-agent-approval-risk", agent = agent, reason = reason),
            false,
        ),
        Some(reason) => (
            tr!(
                "window-agent-approval-risk-site",
                agent = agent,
                site = site,
                reason = reason
            ),
            false,
        ),
        None => (
            tr!(
                "window-agent-approval-site",
                agent = agent,
                action = crate::chat::tool_label(tool),
                site = site.as_str()
            ),
            !site.is_empty(),
        ),
    }
}

fn ask_approval(
    id: SessionId,
    tab: Option<u64>,
    tool: &str,
    site: &str,
    reason: Option<String>,
    done: ApprovalReply,
) {
    // The card in the conversation shows it as the bar does.
    let reason = reason.map(|reason| shown_text(&reason));
    let bar = tab.map(|tab| {
        let (text, per_site) = approval_text(&display_name(id), tool, site, reason.as_deref());
        (tab, text, per_site)
    });
    let added = with_session(id, |s| {
        let recipe = s.recipe.clone();
        s.next_approval += 1;
        let approval = format!("a{}", s.next_approval);
        s.approvals.push((approval.clone(), done));
        let change = s.transcript.push(Item::Approval {
            id: approval.clone(),
            tool: tool.to_owned(),
            site: site.to_owned(),
            reason,
            state: Approval::Pending,
        });
        (approval, change, recipe)
    });
    let Some((approval, change, recipe)) = added else {
        return;
    };
    if let Some((tab, text, per_site)) = bar {
        crate::window::approval_bar::show(tab, id, &approval, text, per_site);
    }
    notify(Update::Changed(id, change));
    crate::chat::reveal(id);
    let timeout = match &recipe {
        Some(name) => {
            crate::notifications::notify_agent(
                id.raw(),
                &tr!("recipes-notification-title", name = name.as_str()),
                &tr!("recipes-notification-approval"),
            );
            RECIPE_APPROVAL_TIMEOUT
        }
        None => APPROVAL_TIMEOUT,
    };
    exec::after(timeout, move || expire_approval(id, &approval));
}

/// Declines a confirmation still unanswered after its timeout. A recipe's conversation then stops
/// its turn and says so in a notification.
fn expire_approval(id: SessionId, approval: &str) {
    let done = with_session(id, |s| {
        let index = s.approvals.iter().position(|(a, _)| a == approval)?;
        Some(s.approvals.remove(index).1)
    })
    .flatten();
    let Some(done) = done else {
        return;
    };
    set_approval_state(id, approval, Approval::Denied);
    save(id);
    stop_running(id);
    done(Answer::NoResponse);
    let Some(Some(recipe)) = with_session(id, |s| s.recipe.clone()) else {
        return;
    };
    if is_busy(id) {
        finish_turn(id);
        cancel(id);
    }
    crate::notifications::notify_agent(
        id.raw(),
        &tr!("recipes-notification-title", name = recipe.as_str()),
        &tr!("recipes-notification-unconfirmed"),
    );
}

/// Handles the chat's answer; an allow is recorded as a site permission in the space.
pub(crate) fn resolve_approval(id: SessionId, approval: &str, allow: bool) {
    let found = with_session(id, |s| {
        let index = s.approvals.iter().position(|(a, _)| a == approval)?;
        let (_, done) = s.approvals.remove(index);
        // One-off approvals (those with a reason) are not recorded as site permissions.
        let site = s
            .transcript
            .items()
            .iter()
            .rev()
            .find_map(|item| match item {
                Item::Approval {
                    id,
                    site,
                    reason: None,
                    ..
                } if id == approval && !site.is_empty() => Some(site.clone()),
                _ => None,
            });
        Some((done, site, s.space().clone()))
    })
    .flatten();
    let Some((done, site, space)) = found else {
        return;
    };
    set_approval_state(
        id,
        approval,
        if allow {
            Approval::Allowed
        } else {
            Approval::Denied
        },
    );
    if allow
        && let Some(site) = site
        && crate::space::has_space(&space)
    {
        crate::site_permissions::set_agent_allowed(&space, &site, true);
        crate::site_permissions::touch_agent(&space, &site);
    }
    save(id);
    done(Answer::from_allowed(allow));
}

fn set_approval_state(id: SessionId, approval: &str, state: Approval) {
    crate::window::approval_bar::hide(id, approval);
    let change = with_session(id, |s| s.transcript.set_approval(approval, state)).flatten();
    if let Some(change) = change {
        notify(Update::Changed(id, change));
    }
}

fn stop_agent(session: &mut Session) {
    if let Some(mut running) = session.agent.take() {
        running.kill();
    }
}

pub(crate) fn model_settings(id: SessionId) -> ModelSettings {
    with_session(id, |s| s.settings.clone()).unwrap_or_default()
}

/// agy switches in place; Claude Code is restarted (after the current turn if busy).
pub(crate) fn set_model_settings(id: SessionId, settings: ModelSettings) {
    with_session(id, |s| {
        s.settings = settings.clone();
        let busy = s.busy;
        let Some(running) = &mut s.agent else { return };
        if !process::set_settings(running, settings) {
            if busy {
                s.restart_after_turn = true;
            } else {
                stop_agent(s);
            }
        }
    });
    save(id);
    notify(Update::List);
}

pub(crate) fn auto_approve(id: SessionId) -> bool {
    with_session(id, |s| s.auto_approve).unwrap_or(false)
}

pub(crate) fn set_auto_approve(id: SessionId, auto: bool) {
    with_session(id, |s| s.auto_approve = auto);
    save(id);
}

/// A tool call finished. External agents have no turn boundaries and send no events, so release
/// locked tabs and record the call in the transcript here, per call.
fn finish_call(id: SessionId, tool: &str, failed: bool) {
    let result = with_session(id, |s| {
        if s.kind != AgentKind::External {
            return None;
        }
        s.next_approval += 1;
        let change = s.transcript.push(Item::Tool {
            id: format!("x{}", s.next_approval),
            tool: tool.to_owned(),
            status: if failed {
                ToolStatus::Failed
            } else {
                ToolStatus::Done
            },
        });
        Some((std::mem::take(&mut s.locked_tabs), change))
    })
    .flatten();
    let Some((tabs, change)) = result else {
        return;
    };
    for key in tabs {
        exec::set_operating(key, false);
    }
    notify(Update::Changed(id, change));
    save(id);
}

/// Relay disconnected. For external agents, deny pending approvals.
fn disconnected(id: SessionId) {
    if with_session(id, |s| s.kind == AgentKind::External).unwrap_or(false) {
        devtools::release(id);
        capture::release(id);
        flows::release(id);
        program::release(id);
        finish_turn(id);
        save(id);
    }
}

/// Allow Agent Connections: when off, external agents cannot connect and connected ones are dropped.
pub(crate) fn set_external_connections_allowed(allowed: bool) {
    server::set_external_allowed(allowed);
}

pub(crate) fn bridge_path() -> Option<String> {
    process::bridge_path()
}

/// Setup for external agents: a Claude Code command and JSON for other MCP clients. They name the
/// conversation but carry no token; the program is approved on first connect (`clients.rs`).
pub(crate) fn external_setup(id: SessionId) -> Option<(String, String)> {
    let key = with_session(id, |s| {
        (s.kind == AgentKind::External).then(|| s.key.clone())
    })
    .flatten()?;
    let bridge = process::bridge_path()?;
    let command = format!(
        "claude mcp add noctis -e NOCTIS_AGENT_SESSION={} -- {}",
        shell_quote(&key),
        shell_quote(&bridge)
    );
    let config = serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "noctis": {
                "command": bridge,
                "env": { "NOCTIS_AGENT_SESSION": key },
            }
        }
    }))
    .ok()?;
    Some((command, config))
}

/// Environment for terminal shells; agents inside (e.g. Claude Code) read it via `.mcp.json`
/// to reach the space's single external-agent session. The token is never written to a file.
pub(crate) fn terminal_environment(space: &SpaceId) -> Option<Vec<(String, String)>> {
    let existing = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .find(|s| s.terminal && s.space() == space)
            .map(|s| s.id)
    });
    let id = match existing {
        Some(id) => id,
        None => create_session_for(space, AgentKind::External, true, None)?,
    };
    let (socket, token) = with_session(id, |s| {
        (
            s.endpoint.socket.display().to_string(),
            s.endpoint.token.clone(),
        )
    })?;
    Some(vec![
        ("NOCTIS_AGENT_SOCKET".to_owned(), socket),
        ("NOCTIS_AGENT_TOKEN".to_owned(), token),
        ("NOCTIS_AGENT_BRIDGE".to_owned(), process::bridge_path()?),
    ])
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Appends the call to the session folder's `tools.jsonl`.
fn record_tool_call(id: SessionId, tool: &str, arguments: &Value, error: Option<&String>) {
    with_session(id, |session| {
        let line = json!({
            "time": crate::library::now(),
            "tool": tool,
            "arguments": arguments,
            "error": error,
        });
        process::append_tool_log(session.space(), &session.key, &line.to_string());
    });
}

/// Clears the conversation (/clear), keeping the session's space and agent.
pub(crate) fn clear_session(id: SessionId) {
    stop_running(id);
    finish_turn(id);
    release_page_changes(id);
    let old = with_session(id, |session| {
        if let Some(running) = &mut session.agent {
            running.kill();
        }
        session.agent = None;
        session.busy = false;
        session.transcript = Transcript::default();
        (
            session.space().clone(),
            session.key.clone(),
            session.kind,
            session.conversation.take(),
        )
    });
    let Some((space, key, kind, conversation)) = old else {
        return;
    };
    process::remove_data(&space, &key, kind, conversation.as_deref());
    save(id);
    notify(Update::Reset(id));
    notify(Update::State(id));
    notify(Update::List);
}

/// Undoes what the conversation set up in tabs (inspector changes, recordings, flows, programs)
/// and forgets the scripts it was allowed to run.
fn release_page_changes(id: SessionId) {
    devtools::release(id);
    capture::release(id);
    flows::release(id);
    program::release(id);
    exec::forget_scripts(id, None);
}

pub(crate) fn delete_session(id: SessionId) {
    close_session(id, true);
    notify(Update::List);
}

/// Stops the agent, revokes the token and disconnects the relay. `forget` also deletes the records.
fn close_session(id: SessionId, forget: bool) {
    finish_turn(id);
    release_page_changes(id);
    let removed = SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let index = sessions.iter().position(|s| s.id == id)?;
        Some(sessions.remove(index))
    });
    let Some(mut session) = removed else { return };
    if let Some(running) = &mut session.agent {
        running.kill();
    }
    server::revoke(&session.endpoint.token, session.id);
    if forget || crate::profile::is_temporary() {
        process::remove_data(
            session.space(),
            &session.key,
            session.kind,
            session.conversation.as_deref(),
        );
    }
}

pub(crate) fn space_removed(space: &SpaceId) {
    let ids: Vec<SessionId> = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .filter(|s| s.space() == space)
            .map(|s| s.id)
            .collect()
    });
    for id in ids {
        close_session(id, true);
    }
    clients::space_removed(space);
    notify(Update::List);
}

pub(crate) fn shutdown() {
    let ids: Vec<SessionId> =
        SESSIONS.with(|sessions| sessions.borrow().iter().map(|s| s.id).collect());
    for id in ids {
        close_session(id, false);
    }
    server::remove_socket();
}

fn with_session<R>(id: SessionId, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSIONS.with(|sessions| sessions.borrow_mut().iter_mut().find(|s| s.id == id).map(f))
}

fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// Unguessable token: 32 random bytes as hex.
pub(crate) fn random_token() -> Option<String> {
    let bytes: [u8; 32] = random_bytes()?;
    Some(
        bytes
            .iter()
            .fold(String::with_capacity(64), |mut token, b| {
                use std::fmt::Write as _;
                let _ = write!(token, "{b:02x}");
                token
            }),
    )
}

/// Where `kind`'s program is installed. Slow on first use (asks the login shell for PATH), so
/// call it off the main thread.
pub(crate) fn installed_program(
    kind: noctis_agent::adapter::AgentKind,
) -> Option<std::path::PathBuf> {
    process::find_program(kind.program())
}

/// Runs `work` once on the main thread, from any thread.
pub(crate) fn on_main(work: impl FnOnce() + Send + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: The main queue runs the block once on the main thread; the closure is Send.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// Debug hooks driven by environment variables:
///
/// - `NOCTIS_AGENT_DEBUG=<space>,…`: create sessions and print relay endpoints to stderr.
/// - `NOCTIS_AGENT_DEBUG_PROMPT=<claude|agy>:<space>:<message>`: launch an agent and send a message.
/// - `NOCTIS_AGENT_DEBUG_AUTO_APPROVE`: sessions created above skip page-action approvals.
/// - `NOCTIS_AGENT_DEBUG_MODEL=<model>:<effort>`: model for the prompt session above.
/// - `NOCTIS_AGENT_DEBUG_SHOW_CHAT`: open the chat in the front window at startup.
/// - `NOCTIS_AGENT_DEBUG_EXTERNAL=<space>`: create an external-agent session and print its key and token.
///
/// `<space>` is a space as `profile/space` keys (as in `NOCTIS_CONNECT_SPACE`).
pub(crate) fn start_debug_session() {
    let space_of = |value: &str| {
        crate::space::by_connect_name(value)
            .ok()
            .map(|space| space.id)
    };
    if let Ok(space) = std::env::var("NOCTIS_AGENT_DEBUG_EXTERNAL")
        && let Some(space) = space_of(&space)
        && let Some(id) = create_session(&space, AgentKind::External)
    {
        with_session(id, |s| {
            eprintln!(
                "noctis: agent debug external NOCTIS_AGENT_SESSION={} NOCTIS_AGENT_TOKEN={}",
                s.key, s.endpoint.token
            );
        });
    }
    if let Ok(spaces) = std::env::var("NOCTIS_AGENT_DEBUG") {
        for space in spaces.split(',').filter_map(space_of) {
            if let Some(id) = create_session(&space, AgentKind::ClaudeCode) {
                if std::env::var_os("NOCTIS_AGENT_DEBUG_AUTO_APPROVE").is_some() {
                    set_auto_approve(id, true);
                }
                with_session(id, |s| {
                    eprintln!(
                        "noctis: agent debug session space={space} NOCTIS_AGENT_SOCKET={} NOCTIS_AGENT_TOKEN={}",
                        s.endpoint.socket.display(),
                        s.endpoint.token
                    );
                });
            }
        }
    }
    if let Ok(spec) = std::env::var("NOCTIS_AGENT_DEBUG_PROMPT") {
        let mut parts = spec.splitn(3, ':');
        let (Some(kind), Some(space), Some(text)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let (Some(kind), Some(space)) = (AgentKind::from_key(kind), space_of(space)) else {
            return;
        };
        if let Some(id) = create_session(&space, kind) {
            if std::env::var_os("NOCTIS_AGENT_DEBUG_AUTO_APPROVE").is_some() {
                set_auto_approve(id, true);
            }
            if let Ok(spec) = std::env::var("NOCTIS_AGENT_DEBUG_MODEL") {
                let (model, effort) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
                let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
                set_model_settings(
                    id,
                    ModelSettings {
                        model: some(model),
                        effort: some(effort),
                        delegate: std::env::var_os("NOCTIS_AGENT_DEBUG_DELEGATE").is_some(),
                    },
                );
            }
            send_prompt(id, text, &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn approvals_name_the_agent_the_action_and_the_site() {
        let (text, per_site) = super::approval_text("Helper", "click", "shop.example.com", None);
        assert!(
            text.contains("Helper") && text.contains("shop.example.com"),
            "{text}"
        );
        assert!(text.contains(&crate::chat::tool_label("click")), "{text}");
        assert!(per_site);
        let (risk, per_site) =
            super::approval_text("Helper", "click", "shop.example.com", Some("pays money"));
        assert!(
            risk.contains("Helper") && risk.contains("pays money"),
            "{risk}"
        );
        assert!(!per_site, "a risky action is asked each time");
    }

    #[test]
    fn a_reason_cannot_come_before_the_site_or_disguise_it() {
        let reason =
            "\u{202e}moc.elpmaxe\r\nHelper wants to do this on safe.example\u{2029}\u{2066}x\0";
        let (text, per_site) = super::approval_text(
            "Hel\nper\u{202e}",
            "click",
            "https://shop.example.com",
            Some(reason),
        );
        assert!(!per_site);
        let site = text.find("https://shop.example.com").expect("the site");
        let said = text.find("safe.example").expect("the reason");
        assert!(site < said, "{text}");
        assert!(text[..site].starts_with("Hel per\u{fffd}"), "{text}");
        assert!(!text[..site].contains('\n'), "{text}");
        assert!(
            !text.chars().any(|c| (c.is_control() && c != '\n')
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{2029}')),
            "{text:?}"
        );
    }

    #[test]
    fn a_reason_without_a_site_names_none() {
        let (text, per_site) = super::approval_text("Helper", "click", "", Some("reads a file"));
        assert!(!per_site);
        assert!(!text.contains('\n'), "{text}");
        assert!(text.ends_with("reads a file"), "{text}");
    }

    use super::{ApprovalFacts, ApprovalStep, approval_step};

    #[expect(
        clippy::fn_params_excessive_bools,
        reason = "the facts compared in these tests"
    )]
    fn step(
        recorded: Option<bool>,
        has_reason: bool,
        risky_only: bool,
        auto: bool,
    ) -> ApprovalStep {
        approval_step(&ApprovalFacts {
            recorded,
            has_site: true,
            has_reason,
            risky_only,
            auto,
        })
    }

    #[test]
    fn sites_set_to_dont_allow_are_refused_in_every_mode() {
        for has_reason in [false, true] {
            for risky_only in [false, true] {
                for auto in [false, true] {
                    assert_eq!(
                        step(Some(false), has_reason, risky_only, auto),
                        ApprovalStep::Deny,
                        "reason {has_reason}, risky only {risky_only}, auto {auto}"
                    );
                }
            }
        }
    }

    #[test]
    fn first_script_on_a_denied_site_is_refused_with_risky_only_or_auto() {
        // run_javascript on a denied site goes through like other actions (no reason).
        assert_eq!(step(Some(false), false, true, false), ApprovalStep::Deny);
        assert_eq!(step(Some(false), false, false, true), ApprovalStep::Deny);
    }

    #[test]
    fn other_actions_keep_their_rules() {
        assert_eq!(
            step(None, true, true, true),
            ApprovalStep::Ask,
            "risky, asked every time"
        );
        assert_eq!(step(Some(true), true, false, false), ApprovalStep::Ask);
        assert_eq!(
            step(None, false, true, false),
            ApprovalStep::Allow,
            "risky only"
        );
        assert_eq!(
            step(Some(true), false, false, false),
            ApprovalStep::AllowRecorded
        );
        assert_eq!(
            step(Some(true), false, false, true),
            ApprovalStep::AllowRecorded
        );
        assert_eq!(step(None, false, false, true), ApprovalStep::Allow, "auto");
        assert_eq!(step(None, false, false, false), ApprovalStep::Ask);
        let blank = ApprovalFacts {
            recorded: None,
            has_site: false,
            has_reason: false,
            risky_only: false,
            auto: false,
        };
        assert_eq!(approval_step(&blank), ApprovalStep::Allow, "no site");
    }
}
