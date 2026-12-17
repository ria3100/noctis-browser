// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 中継（`noctis-agent`）からの接続を受ける Unix ドメインソケット。
//!
//! ソケットは本人だけが入れるディレクトリ（0700）に置く。接続の最初の 1 行がトークンで、
//! 知らないトークンなら切る。以降は MCP の JSON-RPC を 1 行ずつ受け、ツールの呼び出しはメインスレッドで実行する。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, mpsc};

use noctis_agent::mcp::{self, Incoming};

use super::SessionId;

/// トークンを受け付けたときに最初に返す行（中継はこれを読み捨てる）
const ACCEPTED: &str = "noctis-agent-accepted";

/// 開いたソケットのパス（一度だけ開く。開けなかったら None のまま）
static SOCKET: OnceLock<Option<PathBuf>> = OnceLock::new();

/// 有効なトークンとそのセッション
static TOKENS: Mutex<Option<HashMap<String, SessionId>>> = Mutex::new(None);

/// セッションごとの接続（セッションを閉じるときに切る）
static CONNECTIONS: Mutex<Vec<(SessionId, UnixStream)>> = Mutex::new(Vec::new());

/// ソケットを開いてパスを返す（2 回目からは開いたものを返す）
pub(super) fn start() -> Option<PathBuf> {
    SOCKET
        .get_or_init(|| match listen() {
            Ok(path) => Some(path),
            Err(error) => {
                eprintln!("noctis: エージェントのソケットを開けませんでした: {error}");
                None
            }
        })
        .clone()
}

/// ソケットのファイルを消す（終了するとき）
pub(super) fn remove_socket() {
    if let Some(Some(path)) = SOCKET.get() {
        let _ = std::fs::remove_file(path);
    }
}

/// ソケットのディレクトリ（`~/Library/Application Support/noctis/agent`）
fn directory() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/noctis/agent"))
}

fn listen() -> std::io::Result<PathBuf> {
    let dir = directory().ok_or_else(|| std::io::Error::other("HOME is not set"))?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    remove_stale_sockets(&dir);
    let path = dir.join(format!("{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    std::thread::Builder::new()
        .name("noctis-agent-listener".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = std::thread::Builder::new()
                    .name("noctis-agent-connection".into())
                    .spawn(move || serve(stream));
            }
        })?;
    Ok(path)
}

/// 前に落ちた noctis が残したソケット（つながらないもの）を消す
fn remove_stale_sockets(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "sock") && UnixStream::connect(&path).is_err() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// トークンを有効にする
pub(super) fn allow(token: &str, session: SessionId) {
    let mut tokens = TOKENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    tokens
        .get_or_insert_with(HashMap::new)
        .insert(token.to_owned(), session);
}

/// トークンを無効にし、そのセッションの接続を切る
pub(super) fn revoke(token: &str, session: SessionId) {
    if let Some(tokens) = TOKENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        tokens.remove(token);
    }
    disconnect(session);
}

/// セッションの中継との接続を切る
pub(super) fn disconnect(session: SessionId) {
    let mut connections = CONNECTIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    connections.retain(|(id, stream)| {
        if *id == session {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            false
        } else {
            true
        }
    });
}

fn session_for(token: &str) -> Option<SessionId> {
    TOKENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()?
        .get(token)
        .copied()
}

/// 1 つの接続を受け持つ（接続ごとのスレッドで動く）
fn serve(stream: UnixStream) {
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut lines = BufReader::new(read_half).lines();
    let Some(Ok(token)) = lines.next() else {
        return;
    };
    let token = token.trim();
    let session = if token == super::clients::CLIENT_HELLO {
        // noctis の外のエージェント（設定に登録したもの）。つないできたプログラムを調べ、承認を待つ
        let Some(client) = super::clients::identify(&stream) else {
            return;
        };
        let (answer, answered) = mpsc::channel();
        super::on_main(move || super::clients::authorize(&client, &answer));
        let Ok(Some(session)) = answered.recv() else {
            return;
        };
        session
    } else {
        let Some(session) = session_for(token) else {
            return;
        };
        session
    };
    if let Ok(clone) = stream.try_clone() {
        CONNECTIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((session, clone));
    }

    // 返答は 1 本のスレッドから書く（メインスレッドを書き込みで止めない）
    let (reply, replies) = mpsc::channel::<String>();
    // トークンを受け付けたことを、MCP の行より先に知らせる（中継がソケットを探すときに使う）
    let _ = reply.send(ACCEPTED.to_owned());
    let mut write_half = stream;
    std::thread::spawn(move || {
        for line in replies {
            if writeln!(write_half, "{line}")
                .and_then(|()| write_half.flush())
                .is_err()
            {
                break;
            }
        }
    });

    for line in lines {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        match mcp::parse(&line) {
            Incoming::Reply(text) => {
                let _ = reply.send(text);
            }
            Incoming::Ignore => {}
            Incoming::Call {
                id,
                name,
                arguments,
            } => {
                let reply = reply.clone();
                super::on_main(move || {
                    super::exec::call(
                        session,
                        id,
                        &name,
                        arguments,
                        super::exec::Reply::new(reply),
                    );
                });
            }
        }
    }
    super::on_main(move || super::disconnected(session));
}
