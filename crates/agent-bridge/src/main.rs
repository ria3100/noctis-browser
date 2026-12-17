// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `noctis-agent`: エージェント（Claude Code・agy）が MCP のサーバーとして起動する小さな中継。
//!
//! 標準入出力と noctis のソケットを 1 行ずつつなぐだけで、MCP の中身は解釈しない。
//! 最初の 1 行でセッションのトークンを送り、noctis はそのトークンからセッションとスペースを決める。
//! どのスペースを触るかを、エージェントやこのプログラムが選ぶことはできない。
//!
//! 環境変数:
//! - `NOCTIS_AGENT_TOKEN`: セッションのトークン。省くと（noctis の外のエージェントの設定に登録したとき）、
//!   トークンの代わりに `noctis-agent-client` を送る。noctis はこのプログラムを起動したプログラムを調べ、
//!   初めてなら利用者に承認とスペースを尋ねる
//! - `NOCTIS_AGENT_SOCKET`: noctis のソケットのパス。省くと、
//!   `~/Library/Application Support/noctis/agent/` のソケットから、受け付けるものを探す

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

/// noctis がトークンを受け付けたときに最初に返す行
const ACCEPTED: &str = "noctis-agent-accepted";

/// トークンを持たないとき（noctis の外のエージェントの設定から起動したとき）に送る最初の行
const CLIENT_HELLO: &str = "noctis-agent-client";

fn main() -> ExitCode {
    let token = std::env::var("NOCTIS_AGENT_TOKEN")
        .ok()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| CLIENT_HELLO.to_owned());
    let sockets = match std::env::var_os("NOCTIS_AGENT_SOCKET") {
        Some(socket) => vec![PathBuf::from(socket)],
        None => running_sockets(),
    };
    let Some((mut stream, reader)) = sockets.iter().find_map(|socket| connect(socket, &token))
    else {
        eprintln!(
            "noctis-agent: noctis did not accept the connection (open noctis and allow this program, or check that the chat for this connection still exists)"
        );
        return ExitCode::FAILURE;
    };

    // noctis → 標準出力（noctis が切ったら終わる）
    let upstream = std::thread::spawn(move || {
        let mut stdout = std::io::stdout().lock();
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if writeln!(stdout, "{line}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                break;
            }
        }
        std::process::exit(0);
    });

    // 標準入力 → noctis（エージェントが閉じたら終わる）
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if writeln!(stream, "{line}").is_err() {
            break;
        }
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
    let _ = upstream.join();
    ExitCode::SUCCESS
}

/// ソケットにつなぎ、トークンを送る。受け付けられたら、続きを読むためのリーダーと一緒に返す
/// （トークンが無効なら、noctis は何も返さずに切る）
fn connect(socket: &PathBuf, token: &str) -> Option<(UnixStream, BufReader<UnixStream>)> {
    let mut stream = UnixStream::connect(socket).ok()?;
    writeln!(stream, "{token}").ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    (first.trim_end() == ACCEPTED).then_some((stream, reader))
}

/// 動いている noctis のソケット（新しいものから）
fn running_sockets() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let dir = PathBuf::from(home).join("Library/Application Support/noctis/agent");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut sockets: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "sock"))
        .map(|path| {
            let modified = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (modified, path)
        })
        .collect();
    sockets.sort_by_key(|s| std::cmp::Reverse(s.0));
    sockets.into_iter().map(|(_, path)| path).collect()
}
