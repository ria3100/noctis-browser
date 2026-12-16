// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `noctis-agent`: エージェント（Claude Code・agy）が MCP のサーバーとして起動する小さな中継。
//!
//! 標準入出力と noctis のソケットを 1 行ずつつなぐだけで、MCP の中身は解釈しない。
//! 最初の 1 行でセッションのトークンを送り、noctis はそのトークンからセッションとワークスペースを決める。
//! どのワークスペースを触るかを、エージェントやこのプログラムが選ぶことはできない。
//!
//! 環境変数:
//! - `NOCTIS_AGENT_SOCKET`: noctis のソケットのパス
//! - `NOCTIS_AGENT_TOKEN`: セッションのトークン

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

fn main() -> ExitCode {
    let (Some(socket), Some(token)) = (
        std::env::var_os("NOCTIS_AGENT_SOCKET"),
        std::env::var("NOCTIS_AGENT_TOKEN").ok(),
    ) else {
        eprintln!("noctis-agent: NOCTIS_AGENT_SOCKET and NOCTIS_AGENT_TOKEN must be set");
        return ExitCode::FAILURE;
    };
    let mut stream = match UnixStream::connect(&socket) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("noctis-agent: cannot connect to noctis: {error}");
            return ExitCode::FAILURE;
        }
    };
    if writeln!(stream, "{token}").is_err() {
        return ExitCode::FAILURE;
    }
    let Ok(reader) = stream.try_clone() else {
        return ExitCode::FAILURE;
    };

    // noctis → 標準出力（noctis が切ったら終わる）
    let upstream = std::thread::spawn(move || {
        let mut stdout = std::io::stdout().lock();
        let mut received = false;
        for line in BufReader::new(reader).lines() {
            received = true;
            let Ok(line) = line else { break };
            if writeln!(stdout, "{line}")
                .and_then(|()| stdout.flush())
                .is_err()
            {
                break;
            }
        }
        if !received {
            // トークンが無効（セッションが閉じた）なら、noctis は何も返さずに切る
            eprintln!("noctis-agent: noctis closed the connection (the session may have ended)");
            std::process::exit(1);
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
