// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AI エージェント統合（Agent Integration Layer）のうち、アプリ側の部分。
//!
//! - セッション: 1 つの会話。作るときに 1 つのワークスペースに固定し、変えられない
//! - `server`: エージェントが起動する中継（`noctis-agent`）からの接続を受けるソケット
//! - `exec`: ツールの実行（メインスレッドで、セッションのワークスペースの中だけ）
//!
//! 中継はトークンだけを送る。どのワークスペースを触るかは、トークンからこちらが決める。

mod exec;
mod server;

use std::cell::{Cell, RefCell};
use std::io::Read;

use block2::RcBlock;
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
    scope: SessionScope,
    /// 中継が最初に送るトークン
    token: String,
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

/// `workspace` に固定したセッションを作る。ソケットを開けなければ None
pub(crate) fn create_session(workspace: &str) -> Option<(SessionId, Endpoint)> {
    let socket = server::start()?;
    let id = SessionId(LAST_SESSION_ID.with(|last| {
        last.set(last.get() + 1);
        last.get()
    }));
    let token = random_token()?;
    server::allow(&token, id);
    SESSIONS.with(|sessions| {
        sessions.borrow_mut().push(Session {
            id,
            scope: SessionScope::new(workspace),
            token: token.clone(),
            last_tab: None,
            log: Vec::new(),
        });
    });
    Some((id, Endpoint { socket, token }))
}

/// セッションを閉じる（トークンを無効にし、中継との接続を切る）
pub(crate) fn close_session(id: SessionId) {
    let removed = SESSIONS.with(|sessions| {
        let mut sessions = sessions.borrow_mut();
        let index = sessions.iter().position(|s| s.id == id)?;
        Some(sessions.remove(index))
    });
    if let Some(session) = removed {
        server::revoke(&session.token, session.id);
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
        close_session(id);
    }
}

/// 終了するとき、ソケットのファイルを消す
pub(crate) fn shutdown() {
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

/// 推測できないトークン（32 バイトの乱数を 16 進にしたもの）
fn random_token() -> Option<String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .ok()?;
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

/// 動作確認用: 環境変数 `NOCTIS_AGENT_DEBUG` にワークスペースの ID（カンマ区切りで複数可）を入れて起動すると、
/// そのワークスペースのセッションを作り、中継の接続先を標準エラーに出す（チャットの画面ができるまでの間）
pub(crate) fn start_debug_session() {
    let Some(workspaces) = std::env::var("NOCTIS_AGENT_DEBUG").ok() else {
        return;
    };
    for workspace in workspaces
        .split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty())
    {
        if let Some((_, endpoint)) = create_session(workspace) {
            eprintln!(
                "noctis: agent debug session workspace={workspace} NOCTIS_AGENT_SOCKET={} NOCTIS_AGENT_TOKEN={}",
                endpoint.socket.display(),
                endpoint.token
            );
        }
    }
}
