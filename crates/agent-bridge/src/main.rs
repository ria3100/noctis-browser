// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `noctis-agent`: a small relay that agents (Claude Code, agy) launch as an MCP server.
//!
//! It pipes stdin/stdout to the noctis socket line by line without interpreting MCP.
//! The first line carries the session token; noctis derives the session and space from it,
//! so neither the agent nor this program can choose which space it touches.
//!
//! Environment variables:
//! - `NOCTIS_AGENT_TOKEN`: session token. If unset (registered in an external agent's config),
//!   sends `noctis-agent-client` instead; noctis inspects the parent process and asks the user
//!   for approval and a space the first time.
//! - `NOCTIS_AGENT_SESSION`: without a token, the conversation to connect to (from Copy Connection
//!   Settings). It is not a secret: the program still needs the user's approval for its space.
//! - `NOCTIS_AGENT_SOCKET`: socket path. If unset, tries sockets in
//!   `~/Library/Application Support/noctis/agent/`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

/// First line noctis sends back when it accepts the token.
const ACCEPTED: &str = "noctis-agent-accepted";

/// First line sent when there is no token (launched from an external agent's config).
const CLIENT_HELLO: &str = "noctis-agent-client";

fn main() -> ExitCode {
    let variable = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let token = variable("NOCTIS_AGENT_TOKEN").unwrap_or_else(|| {
        variable("NOCTIS_AGENT_SESSION").map_or_else(
            || CLIENT_HELLO.to_owned(),
            |session| format!("{CLIENT_HELLO} {session}"),
        )
    });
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

    // noctis -> stdout; exits when noctis disconnects.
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

    // stdin -> noctis; ends when the agent closes stdin.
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

/// Connects and sends the token. Returns the stream and a reader if accepted;
/// noctis closes the connection silently on an invalid token.
fn connect(socket: &PathBuf, token: &str) -> Option<(UnixStream, BufReader<UnixStream>)> {
    let mut stream = UnixStream::connect(socket).ok()?;
    writeln!(stream, "{token}").ok()?;
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    (first.trim_end() == ACCEPTED).then_some((stream, reader))
}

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
