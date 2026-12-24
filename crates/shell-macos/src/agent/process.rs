// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Spawning agent processes (Claude Code, agy) and their I/O.
//!
//! Each session gets a private (0700) folder whose empty `cwd` subfolder is the working directory;
//! the agent's file tools are disabled, but nothing is placed there anyway. Spawning (including the
//! login-shell executable lookup) and stdout reading run on a background thread; lines are handed
//! to the adapter on the main thread.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::OnceLock;

use noctis_agent::adapter::acp::AcpAdapter;
use noctis_agent::adapter::claude::ClaudeAdapter;
use noctis_agent::adapter::{AgentEvent, AgentKind, Bridge, ModelSettings, Output};
use noctis_agent::instructions::Instructions;

use noctis_core::spaces::is_valid_id;

use super::{Endpoint, SessionId, on_main, with_session};
use crate::space::SpaceId;

/// In the space's folder.
const CONVERSATIONS_DIR: &str = "conversations";

/// In the temp folder, for the temporary profile.
const TEMPORARY_CONVERSATIONS_DIR: &str = "noctis-conversations";

/// Claude Code names a project folder after its working folder with `/` replaced by `-`; session
/// folders are inside a `conversations` folder.
const CLAUDE_PROJECT_MARKER: &str = "-conversations-";

thread_local! {
    static NEXT_SERIAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) enum Adapter {
    Claude(ClaudeAdapter),
    Acp(Box<AcpAdapter>),
}

impl Adapter {
    fn prompt(&mut self, text: &str) -> Vec<String> {
        match self {
            Self::Claude(adapter) => adapter.prompt(text),
            Self::Acp(adapter) => adapter.prompt(text),
        }
    }

    fn cancel(&mut self) -> Output {
        match self {
            Self::Claude(adapter) => Output {
                replies: adapter.cancel(),
                ..Output::default()
            },
            Self::Acp(adapter) => adapter.cancel(),
        }
    }

    fn handle(&mut self, line: &str) -> Output {
        match self {
            Self::Claude(adapter) => adapter.handle(line),
            Self::Acp(adapter) => adapter.handle(line),
        }
    }

    fn start(&mut self) -> Vec<String> {
        match self {
            Self::Claude(_) => Vec::new(),
            Self::Acp(adapter) => adapter.start(),
        }
    }
}

pub(super) struct Running {
    /// Per-spawn number, so late lines or exits from a killed process aren't mistaken for the new one's.
    serial: u64,
    adapter: Adapter,
    /// `None` until spawned; prompts meanwhile go to `queued`.
    io: Option<(Child, ChildStdin)>,
    queued: Vec<String>,
}

impl Running {
    fn write(&mut self, lines: &[String]) {
        if lines.is_empty() {
            return;
        }
        match &mut self.io {
            Some((_, stdin)) => {
                for line in lines {
                    let _ = writeln!(stdin, "{line}");
                }
                let _ = stdin.flush();
            }
            None => self.queued.extend_from_slice(lines),
        }
    }

    pub(super) fn kill(&mut self) {
        if let Some((child, _)) = &mut self.io {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.io = None;
    }
}

/// The space's saved conversations, one folder per session key; `None` in a temporary profile.
pub(super) fn conversations_dir(space: &SpaceId) -> Option<PathBuf> {
    crate::profile::space_file(space, CONVERSATIONS_DIR)
}

/// The session's folder: in its space's folder, or in the temp folder for the temporary profile
/// (agents need a working folder). `None` once the space is deleted.
pub(super) fn session_dir(space: &SpaceId, key: &str) -> Option<PathBuf> {
    if !is_valid_id(key) {
        return None;
    }
    if crate::profile::is_temporary() {
        return Some(
            std::env::temp_dir()
                .join(TEMPORARY_CONVERSATIONS_DIR)
                .join(key),
        );
    }
    Some(conversations_dir(space)?.join(key))
}

pub(super) fn write_session_files(space: &SpaceId, key: &str, meta: &str, chat: &str) {
    let Some(dir) = session_dir(space, key) else {
        return;
    };
    if create_private_dir(&dir).is_err() {
        return;
    }
    for (name, contents) in [("session.json", meta), ("chat.json", chat)] {
        // Write to a temporary file and rename, so a crash mid-write keeps the old contents.
        let temporary = dir.join(format!(".{name}.tmp"));
        if write_private_file(&temporary, contents).is_ok() {
            let _ = std::fs::rename(&temporary, dir.join(name));
        }
    }
}

pub(super) fn append_tool_log(space: &SpaceId, key: &str, line: &str) {
    let Some(dir) = session_dir(space, key) else {
        return;
    };
    if create_private_dir(&dir).is_err() {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(dir.join("tools.jsonl"))
    {
        let _ = writeln!(file, "{line}");
    }
}

/// Kept in the session folder: what the conversation was given when it started.
const INSTRUCTIONS_FILE: &str = "instructions.json";

/// `conversation` is the conversation ID to resume (for Claude Code, new conversation IDs are chosen up front too).
/// A new conversation is given `instructions`, which are kept so that resuming it gives the same
/// (conversations started without any get none).
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is a separate part of the launch"
)]
pub(super) fn spawn(
    session: SessionId,
    kind: AgentKind,
    dir: Option<PathBuf>,
    endpoint: &Endpoint,
    conversation: &str,
    resume: bool,
    settings: &ModelSettings,
    instructions: impl FnOnce() -> Instructions,
) -> Result<Running, String> {
    let dir = dir.ok_or("the session has no folder")?;
    let cwd = dir.join("cwd");
    create_private_dir(&cwd).map_err(|e| format!("cannot create the session folder: {e}"))?;
    let kept = dir.join(INSTRUCTIONS_FILE);
    let instructions = if resume {
        std::fs::read_to_string(&kept)
            .ok()
            .and_then(|text| Instructions::from_json(&text))
    } else {
        let given = instructions();
        if let Err(error) = write_private_file(&kept, &given.to_json()) {
            eprintln!("noctis: could not keep the agent's instructions: {error}");
        }
        Some(given)
    };
    let bridge = Bridge {
        program: bridge_path().ok_or("noctis-agent is missing from the app")?,
        env: vec![
            (
                "NOCTIS_AGENT_SOCKET".into(),
                endpoint.socket.display().to_string(),
            ),
            ("NOCTIS_AGENT_TOKEN".into(), endpoint.token.clone()),
        ],
    };
    let (adapter, args) = match kind {
        AgentKind::External => {
            return Err(
                "an external agent connects by itself; it cannot be started from noctis".into(),
            );
        }
        AgentKind::ClaudeCode => {
            let config = dir.join("mcp.json");
            write_private_file(&config, &ClaudeAdapter::mcp_config(&bridge))
                .map_err(|e| format!("cannot write the MCP settings: {e}"))?;
            (
                Adapter::Claude(ClaudeAdapter::new()),
                ClaudeAdapter::arguments(
                    &config.display().to_string(),
                    conversation,
                    resume,
                    settings,
                    instructions.as_ref(),
                ),
            )
        }
        AgentKind::Agy => {
            let data = dir.join("agy");
            let agy_settings = data.join("antigravity-cli");
            create_private_dir(&agy_settings)
                .map_err(|e| format!("cannot create the agent folder: {e}"))?;
            write_private_file(
                &agy_settings.join("settings.json"),
                AcpAdapter::AGY_SETTINGS,
            )
            .map_err(|e| format!("cannot write the agent settings: {e}"))?;
            let resume = resume.then(|| conversation.to_owned());
            (
                Adapter::Acp(Box::new(AcpAdapter::new(
                    &cwd.display().to_string(),
                    bridge,
                    resume,
                    settings.clone(),
                    instructions.map(|i| i.system),
                ))),
                AcpAdapter::agy_arguments(&data.display().to_string()),
            )
        }
    };
    let serial = NEXT_SERIAL.with(|next| {
        let serial = next.get() + 1;
        next.set(serial);
        serial
    });
    let mut running = Running {
        serial,
        adapter,
        io: None,
        queued: Vec::new(),
    };
    let start = running.adapter.start();
    running.write(&start);

    let log = dir.join("agent.log");
    std::thread::Builder::new()
        .name("noctis-agent-process".into())
        .spawn(move || run(session, serial, kind, &args, &cwd, &log))
        .map_err(|e| e.to_string())?;
    Ok(running)
}

/// Background thread: finds and spawns the executable, then forwards stdout line by line to the main thread.
fn run(session: SessionId, serial: u64, kind: AgentKind, args: &[String], cwd: &Path, log: &Path) {
    let Some(program) = find_program(kind.program()) else {
        let message = tr!(
            "agent-not-found",
            agent = kind.title(),
            program = kind.program()
        );
        on_main(move || failed(session, serial, message));
        return;
    };
    let stderr = std::fs::File::create(log).map_or_else(|_| Stdio::null(), Stdio::from);
    let mut command = Command::new(&program);
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(stderr)
        // Don't inherit variables set when Noctis itself was launched from Claude Code.
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT");
    if kind == AgentKind::ClaudeCode {
        // Page titles and text reach the user message, where `@path` would attach local files.
        command.env("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1");
    }
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let message = format!("could not start {}: {error}", kind.program());
            on_main(move || failed(session, serial, message));
            return;
        }
    };
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return;
    };
    on_main(move || attach(session, serial, child, stdin));
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        on_main(move || received(session, serial, &line));
    }
    on_main(move || exited(session, serial));
}

/// Main thread: the process started; flush queued lines.
fn attach(session: SessionId, serial: u64, child: Child, stdin: ChildStdin) {
    let mut io = Some((child, stdin));
    with_session(session, |s| {
        if let Some(running) = s.agent.as_mut().filter(|r| r.serial == serial) {
            running.io = io.take();
            let queued = std::mem::take(&mut running.queued);
            running.write(&queued);
        }
    });
    // The session was closed first, so stop the process.
    if let Some((mut child, _)) = io {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn received(session: SessionId, serial: u64, line: &str) {
    let events = with_session(session, |s| {
        let running = s.agent.as_mut().filter(|r| r.serial == serial)?;
        let output = running.adapter.handle(line);
        running.write(&output.replies);
        Some(output.events)
    })
    .flatten()
    .unwrap_or_default();
    for event in events {
        super::agent_event(session, &event);
    }
}

fn exited(session: SessionId, serial: u64) {
    let was_running = with_session(session, |s| {
        if s.agent.as_ref().is_some_and(|r| r.serial == serial) {
            s.agent = None;
            true
        } else {
            false
        }
    });
    if was_running == Some(true) {
        super::agent_event(session, &AgentEvent::Error("the agent has stopped".into()));
    }
}

fn failed(session: SessionId, serial: u64, message: String) {
    let current = with_session(session, |s| {
        let current = s.agent.as_ref().is_some_and(|r| r.serial == serial);
        if current {
            s.agent = None;
        }
        current
    });
    if current != Some(true) {
        return;
    }
    super::agent_event(session, &AgentEvent::Error(message));
}

pub(super) fn prompt(running: &mut Running, text: &str) {
    let lines = running.adapter.prompt(text);
    running.write(&lines);
}

/// Changes model and thinking depth on the fly; false if a restart is required.
pub(super) fn set_settings(running: &mut Running, settings: ModelSettings) -> bool {
    match &mut running.adapter {
        Adapter::Acp(adapter) => {
            let lines = adapter.set_settings(settings);
            running.write(&lines);
            true
        }
        Adapter::Claude(_) => false,
    }
}

/// Returns events to handle once the session is no longer borrowed.
pub(super) fn cancel(running: &mut Running) -> Vec<AgentEvent> {
    let output = running.adapter.cancel();
    running.write(&output.replies);
    output.events
}

pub(super) fn bridge_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let bridge = exe.parent()?.join("noctis-agent");
    bridge.is_file().then(|| bridge.display().to_string())
}

/// The login shell's PATH; apps launched from Finder get a short PATH that misses the agents.
pub(super) fn login_path() -> Option<String> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let output = Command::new(shell)
            .args(["-l", "-c", "printf %s \"$PATH\""])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let path = String::from_utf8(output.stdout).ok()?;
        (!path.trim().is_empty()).then(|| path.trim().to_owned())
    })
    .clone()
}

/// Searches the login shell's PATH and common install locations.
pub(super) fn find_program(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let path = login_path()
        .or_else(|| std::env::var("PATH").ok())
        .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = path
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    if let Some(home) = &home {
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join(".claude/local"));
    }
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    dirs.into_iter()
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

fn write_private_file(path: &Path, contents: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(contents.as_bytes())
}

/// Removes the session folder and the conversation log Claude Code keeps in its own directory.
/// The folder is already gone when the space was deleted.
pub(super) fn remove_data(space: &SpaceId, key: &str, kind: AgentKind, conversation: Option<&str>) {
    if let Some(dir) = session_dir(space, key) {
        let _ = std::fs::remove_dir_all(dir);
    }
    if kind == AgentKind::ClaudeCode
        && let Some(conversation) = conversation
    {
        remove_claude_conversation(conversation);
    }
}

/// Removes `~/.claude/projects/*/<conversation id>.jsonl` and its same-named folder, only in
/// project folders created for Noctis sessions (names containing [`CLAUDE_PROJECT_MARKER`]).
fn remove_claude_conversation(conversation: &str) {
    // Accept only UUIDs generated by Noctis, since the ID becomes part of a path.
    if conversation.len() != 36
        || !conversation
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-')
    {
        return;
    }
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let projects = PathBuf::from(home).join(".claude/projects");
    let Ok(entries) = std::fs::read_dir(&projects) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !entry
            .file_name()
            .to_string_lossy()
            .contains(CLAUDE_PROJECT_MARKER)
        {
            continue;
        }
        let file = dir.join(format!("{conversation}.jsonl"));
        if file.is_file() {
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_dir_all(dir.join(conversation));
            // Remove the project folder if now empty; it exists only for Noctis sessions.
            let _ = std::fs::remove_dir(&dir);
        }
    }
}
