// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェント（Claude Code・agy）のプロセスの起動と入出力。
//!
//! セッションごとに専用のフォルダ（本人だけが入れる 0700）を作り、その中の空のフォルダを作業フォルダにする。
//! エージェントのファイルの道具は外しているが、念のため作業フォルダにも何も置かない。
//! 起動（ログインシェルでの実行ファイル探しを含む）と標準出力の読み取りは別のスレッドで行い、
//! 届いた行はメインスレッドでアダプタに渡す。

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::OnceLock;

use noctis_agent::adapter::acp::AcpAdapter;
use noctis_agent::adapter::claude::ClaudeAdapter;
use noctis_agent::adapter::{AgentEvent, AgentKind, Bridge, ModelSettings, Output};

use super::{Endpoint, SessionId, on_main, with_session};

thread_local! {
    /// 最後に使った起動の番号
    static NEXT_SERIAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// アダプタ（エージェントの種類ごと）
pub(super) enum Adapter {
    Claude(ClaudeAdapter),
    Acp(AcpAdapter),
}

impl Adapter {
    fn prompt(&mut self, text: &str) -> Vec<String> {
        match self {
            Self::Claude(adapter) => adapter.prompt(text),
            Self::Acp(adapter) => adapter.prompt(text),
        }
    }

    fn cancel(&mut self) -> Vec<String> {
        match self {
            Self::Claude(adapter) => adapter.cancel(),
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

/// 動いているエージェント
pub(super) struct Running {
    /// 起動ごとの番号（止めた前のプロセスから遅れて届く行や終了を、新しいプロセスのものと取り違えない）
    serial: u64,
    adapter: Adapter,
    /// 起動が終わるまでは None（その間のプロンプトは `queued` にためる）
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

    /// プロセスを止める
    pub(super) fn kill(&mut self) {
        if let Some((child, _)) = &mut self.io {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.io = None;
    }
}

/// セッションのフォルダを置く場所（`~/Library/Application Support/noctis/agent-sessions`）
pub(super) fn sessions_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/agent-sessions"))
}

/// セッションのフォルダ
pub(super) fn session_dir(key: &str) -> Option<PathBuf> {
    Some(sessions_root()?.join(key))
}

/// セッションの情報と履歴を書く（`session.json`・`chat.json`）
pub(super) fn write_session_files(key: &str, meta: &str, chat: &str) {
    let Some(dir) = session_dir(key) else { return };
    if create_private_dir(&dir).is_err() {
        return;
    }
    for (name, contents) in [("session.json", meta), ("chat.json", chat)] {
        // 書きかけで落ちても前の内容が残るよう、別の名前に書いてから置き換える
        let temporary = dir.join(format!(".{name}.tmp"));
        if write_private_file(&temporary, contents).is_ok() {
            let _ = std::fs::rename(&temporary, dir.join(name));
        }
    }
}

/// ツールを呼んだ記録を 1 行足す（`tools.jsonl`）
pub(super) fn append_tool_log(key: &str, line: &str) {
    let Some(dir) = session_dir(key) else { return };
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

/// エージェントを起動する。`conversation` は続きから始める会話の ID（Claude Code では新しい会話の ID も先に決める）
pub(super) fn spawn(
    session: SessionId,
    kind: AgentKind,
    key: &str,
    endpoint: &Endpoint,
    conversation: &str,
    resume: bool,
    settings: &ModelSettings,
) -> Result<Running, String> {
    let dir = session_dir(key).ok_or("HOME is not set")?;
    let cwd = dir.join("cwd");
    create_private_dir(&cwd).map_err(|e| format!("cannot create the session folder: {e}"))?;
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
                Adapter::Acp(AcpAdapter::new(
                    &cwd.display().to_string(),
                    bridge,
                    resume,
                    settings.clone(),
                )),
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

/// 別のスレッドで: 実行ファイルを探して起動し、標準出力を 1 行ずつメインスレッドへ送る
fn run(session: SessionId, serial: u64, kind: AgentKind, args: &[String], cwd: &Path, log: &Path) {
    let Some(program) = find_program(kind.program()) else {
        let message = format!(
            "{}（{}）が見つかりません。インストールしてサインインしてから、もう一度送ってください。",
            kind.title(),
            kind.program()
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
        // noctis を Claude Code の中から起動したときの変数を引き継がない
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT");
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

/// 起動できた（メインスレッド）。ためていた行を送る
fn attach(session: SessionId, serial: u64, child: Child, stdin: ChildStdin) {
    let mut io = Some((child, stdin));
    with_session(session, |s| {
        if let Some(running) = s.agent.as_mut().filter(|r| r.serial == serial) {
            running.io = io.take();
            let queued = std::mem::take(&mut running.queued);
            running.write(&queued);
        }
    });
    // セッションが先に閉じられていたら、起動したプロセスは止める
    if let Some((mut child, _)) = io {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// 1 行届いた（メインスレッド）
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

/// 終わった（メインスレッド）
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

/// ユーザーの発言を送る
pub(super) fn prompt(running: &mut Running, text: &str) {
    let lines = running.adapter.prompt(text);
    running.write(&lines);
}

/// 動いたままモデルと思考の深さを変える。起動し直さないと変えられなければ false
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

/// 返答を止める
pub(super) fn cancel(running: &mut Running) {
    let lines = running.adapter.cancel();
    running.write(&lines);
}

/// アプリの中の中継（Contents/MacOS/noctis-agent）
pub(super) fn bridge_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let bridge = exe.parent()?.join("noctis-agent");
    bridge.is_file().then(|| bridge.display().to_string())
}

/// ログインシェルの PATH（Finder から起動すると PATH が短く、エージェントが見つからないため）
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

/// 実行ファイルを PATH（ログインシェルのもの）とよくある場所から探す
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

/// セッションのデータを消す（専用のフォルダと、Claude Code が自分の場所に残した会話の記録）
pub(super) fn remove_data(key: &str, kind: AgentKind, conversation: Option<&str>) {
    if let Some(dir) = session_dir(key) {
        let _ = std::fs::remove_dir_all(dir);
    }
    if kind == AgentKind::ClaudeCode
        && let Some(conversation) = conversation
    {
        remove_claude_conversation(conversation);
    }
}

/// `~/.claude/projects/*/<会話の ID>.jsonl` と、同じ名前のフォルダを消す。
/// noctis のセッションのフォルダから起動した会話の置き場所（名前に agent-sessions を含む）だけを探す
fn remove_claude_conversation(conversation: &str) {
    // 会話の ID は noctis が作った UUID だけを受け付ける（パスに使うため）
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
            .contains("agent-sessions")
        {
            continue;
        }
        let file = dir.join(format!("{conversation}.jsonl"));
        if file.is_file() {
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_dir_all(dir.join(conversation));
            // 空になったら置き場所ごと消す（noctis のセッション専用なので）
            let _ = std::fs::remove_dir(&dir);
        }
    }
}
