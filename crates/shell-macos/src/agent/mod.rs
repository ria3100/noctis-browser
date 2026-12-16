// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AI エージェント統合（Agent Integration Layer）のうち、アプリ側の部分。
//!
//! - セッション: 1 つの会話。作るときに 1 つのワークスペースに固定し、変えられない
//! - `server`: エージェントが起動する中継（`noctis-agent`）からの接続を受けるソケット
//! - `exec`: ツールの実行（メインスレッドで、セッションのワークスペースの中だけ）
//! - `process`: エージェント（Claude Code・agy）のプロセスの起動と入出力
//!
//! 中継はトークンだけを送る。どのワークスペースを触るかは、トークンからこちらが決める。

mod exec;
mod process;
mod server;

use std::cell::{Cell, RefCell};
use std::io::Read;

use block2::RcBlock;
use noctis_agent::adapter::{AgentEvent, AgentKind, uuid_v4};
use noctis_agent::scope::{SessionScope, TabKey};
use objc2_foundation::NSOperationQueue;

/// セッションの ID（アプリの中で一意）
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SessionId(u64);

/// ツールを呼んだ記録の 1 件
#[derive(Debug, Clone)]
#[expect(dead_code, reason = "チャットの画面で表示する（次の段階）")]
pub(crate) struct LogEntry {
    /// UNIX 時間の秒
    pub(crate) time: i64,
    pub(crate) tool: String,
    /// 引数（JSON）
    pub(crate) arguments: String,
    /// 失敗したなら、その理由
    pub(crate) error: Option<String>,
}

/// 1 つの会話
pub(crate) struct Session {
    pub(crate) id: SessionId,
    /// 保存に使う ID（UUID。セッションのフォルダの名前にもする）
    key: String,
    kind: AgentKind,
    scope: SessionScope,
    endpoint: Endpoint,
    /// エージェント側の会話の ID（一度でも始まっていれば Some。次に起動するときは続きから）
    conversation: Option<String>,
    /// 動いているエージェント（止まっていれば None。次の発言で起動し直す）
    agent: Option<process::Running>,
    /// 返答の途中か
    busy: bool,
    /// 最後に使ったタブ（tab を省いたときに使う）
    last_tab: Option<TabKey>,
    log: Vec<LogEntry>,
}

impl Session {
    /// セッションのワークスペースの ID
    pub(crate) fn workspace(&self) -> &str {
        self.scope.workspace()
    }
}

thread_local! {
    /// 開いているセッション（メインスレッドだけで使う）
    static SESSIONS: RefCell<Vec<Session>> = const { RefCell::new(Vec::new()) };
    static LAST_SESSION_ID: Cell<u64> = const { Cell::new(0) };
}

/// 中継に渡す接続先（ソケットのパスとトークン）
pub(crate) struct Endpoint {
    pub(crate) socket: std::path::PathBuf,
    pub(crate) token: String,
}

/// エージェントからの知らせを受け取る関数（チャットの画面が登録する）
type Observer = Box<dyn Fn(SessionId, &AgentEvent)>;

thread_local! {
    static OBSERVER: RefCell<Option<Observer>> = const { RefCell::new(None) };
}

/// エージェントからの知らせを受け取る関数を登録する
pub(crate) fn set_observer(observer: impl Fn(SessionId, &AgentEvent) + 'static) {
    OBSERVER.with(|cell| *cell.borrow_mut() = Some(Box::new(observer)));
}

/// `workspace` に固定したセッションを作る。ソケットを開けなければ None
pub(crate) fn create_session(workspace: &str, kind: AgentKind) -> Option<SessionId> {
    let socket = server::start()?;
    let id = SessionId(LAST_SESSION_ID.with(|last| {
        last.set(last.get() + 1);
        last.get()
    }));
    let token = random_token()?;
    let key = uuid_v4(random_bytes()?);
    server::allow(&token, id);
    SESSIONS.with(|sessions| {
        sessions.borrow_mut().push(Session {
            id,
            key,
            kind,
            scope: SessionScope::new(workspace),
            endpoint: Endpoint { socket, token },
            conversation: None,
            agent: None,
            busy: false,
            last_tab: None,
            log: Vec::new(),
        });
    });
    Some(id)
}

/// ユーザーの発言を送る。エージェントが止まっていれば起動する（会話があれば続きから）
pub(crate) fn send_prompt(id: SessionId, text: &str) {
    let error = with_session(id, |session| {
        if session.agent.is_none() {
            let (conversation, resume) = match &session.conversation {
                Some(conversation) => (conversation.clone(), true),
                // Claude Code は会話の ID をこちらで決める（あとで記録を消すため）
                None => (uuid_v4(random_bytes()?), false),
            };
            match process::spawn(
                id,
                session.kind,
                &session.key,
                &session.endpoint,
                &conversation,
                resume,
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
    if let Some(error) = error {
        agent_event(id, &AgentEvent::Error(error));
    }
}

/// 返答を止める
#[expect(dead_code, reason = "チャットの画面の停止ボタンで使う（次の段階）")]
pub(crate) fn cancel(id: SessionId) {
    with_session(id, |session| {
        if let Some(running) = &mut session.agent {
            process::cancel(running);
        }
    });
}

/// エージェントからの知らせ（メインスレッド）。セッションの状態を進めてから画面に渡す
fn agent_event(id: SessionId, event: &AgentEvent) {
    with_session(id, |session| match event {
        AgentEvent::Ready { conversation } => session.conversation = Some(conversation.clone()),
        AgentEvent::TurnEnd { .. } | AgentEvent::Error(_) => session.busy = false,
        _ => {}
    });
    OBSERVER.with(|cell| {
        if let Some(observer) = cell.borrow().as_ref() {
            observer(id, event);
        }
    });
}

/// セッションを閉じる（エージェントを止め、トークンを無効にし、中継との接続を切る）。
/// `forget` なら会話の記録も消す（/clear やワークスペースの削除）
pub(crate) fn close_session(id: SessionId, forget: bool) {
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
        process::remove_data(&session.key, session.kind, session.conversation.as_deref());
    }
}

/// ワークスペースを消したとき、そのワークスペースのセッションをすべて閉じる
pub(crate) fn workspace_removed(workspace: &str) {
    let ids: Vec<SessionId> = SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .iter()
            .filter(|s| s.workspace() == workspace)
            .map(|s| s.id)
            .collect()
    });
    for id in ids {
        close_session(id, true);
    }
}

/// 終了するとき、エージェントを止めてソケットのファイルを消す
pub(crate) fn shutdown() {
    let ids: Vec<SessionId> =
        SESSIONS.with(|sessions| sessions.borrow().iter().map(|s| s.id).collect());
    for id in ids {
        close_session(id, false);
    }
    server::remove_socket();
}

/// セッションのツールの記録
#[expect(dead_code, reason = "チャットの画面で表示する（次の段階）")]
pub(crate) fn session_log(id: SessionId) -> Vec<LogEntry> {
    with_session(id, |session| session.log.clone()).unwrap_or_default()
}

/// 開いているセッションで `f` を実行する（閉じていれば None）
fn with_session<R>(id: SessionId, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSIONS.with(|sessions| sessions.borrow_mut().iter_mut().find(|s| s.id == id).map(f))
}

/// 乱数
fn random_bytes<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// 推測できないトークン（32 バイトの乱数を 16 進にしたもの）
fn random_token() -> Option<String> {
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

/// どのスレッドからでも、メインスレッドで `work` を一度だけ動かす
fn on_main(work: impl FnOnce() + Send + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: メインキューはブロックをメインスレッドで一度だけ動かす。中身は Send に限っている
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// 動作確認用（チャットの画面ができるまでの間）。
///
/// - `NOCTIS_AGENT_DEBUG=<ワークスペース>,…`: セッションを作り、中継の接続先を標準エラーに出す
/// - `NOCTIS_AGENT_DEBUG_PROMPT=<claude|agy>:<ワークスペース>:<発言>`: エージェントを起動して発言を送り、
///   届いた知らせを標準エラーに出す
pub(crate) fn start_debug_session() {
    if let Ok(workspaces) = std::env::var("NOCTIS_AGENT_DEBUG") {
        for workspace in workspaces
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
        {
            if let Some(id) = create_session(workspace, AgentKind::ClaudeCode) {
                with_session(id, |s| {
                    eprintln!(
                        "noctis: agent debug session workspace={workspace} NOCTIS_AGENT_SOCKET={} NOCTIS_AGENT_TOKEN={}",
                        s.endpoint.socket.display(),
                        s.endpoint.token
                    );
                });
            }
        }
    }
    if let Ok(spec) = std::env::var("NOCTIS_AGENT_DEBUG_PROMPT") {
        let mut parts = spec.splitn(3, ':');
        let (Some(kind), Some(workspace), Some(text)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let Some(kind) = AgentKind::from_key(kind) else {
            return;
        };
        set_observer(|id, event| eprintln!("noctis: agent {id:?} {event:?}"));
        if let Some(id) = create_session(workspace, kind) {
            send_prompt(id, text);
        }
    }
}
