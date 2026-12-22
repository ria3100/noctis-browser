// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `noctis-agent`: a small relay that agents (Claude Code, agy) launch as an MCP server.
//!
//! It pipes stdin/stdout to the Noctis socket line by line without interpreting MCP.
//! The first line carries the session token; Noctis derives the session and space from it,
//! so neither the agent nor this program can choose which space it touches. Without a token,
//! the space is the one the user named in `NOCTIS_CONNECT_SPACE` or chose for external agents, and the user
//! approves each program for each space.
//!
//! Environment variables:
//! - `NOCTIS_AGENT_TOKEN`: session token. If unset (registered in an external agent's config),
//!   sends `noctis-agent-client` instead; Noctis inspects the parent process and asks the user
//!   for approval the first time the program connects to each space.
//! - `NOCTIS_CONNECT_SPACE`: without a token, the space to connect to as `profile/space` keys
//!   (`profile/agents` naming a space not made yet asks to make it)
//!   (set in Noctis). If unset or empty, the space chosen for external agents in Noctis Settings > Agent
//!   (on the first connection, Noctis offers to choose it or make one for agents).
//! - `NOCTIS_AGENT_SESSION`: without a token, the conversation to connect to (from Copy Connection
//!   Settings). It is not a secret: the program still needs the user's approval for its space.
//!   It decides the space; `NOCTIS_CONNECT_SPACE` is then ignored.
//! - `NOCTIS_AGENT_SOCKET`: socket path. If unset, tries sockets in
//!   `~/Library/Application Support/noctis/agent/`, launching Noctis in the background when none
//!   answers.
//!
//! When Noctis refuses the connection, the reason is printed to stderr; reasons the user has to
//! act on start with `ACTION_NEEDED`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::ExitCode;

/// First line Noctis sends back when it accepts the token.
const ACCEPTED: &str = "noctis-agent-accepted";

/// First line Noctis sends before closing a refused connection, followed by a reason code.
const REFUSED: &str = "noctis-agent-refused";

/// First line sent when there is no token (launched from an external agent's config).
const CLIENT_HELLO: &str = "noctis-agent-client";

/// Marks messages that need the user to do something.
const ACTION_NEEDED: &str = "[action needed]";

/// Noctis's bundle ID; scripts/bundle.sh reads it from this line.
const BUNDLE_ID: &str = "io.github.ria3100.noctis";

/// How long to wait for a launched Noctis to open its socket.
const LAUNCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
const LAUNCH_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// Outcome of trying one socket.
enum Attempt {
    Accepted(UnixStream, BufReader<UnixStream>),
    /// Noctis answered with a reason code (or closed without one).
    Refused(String),
    /// Nothing is listening.
    Unreachable,
}

fn main() -> ExitCode {
    let variable = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let token = variable("NOCTIS_AGENT_TOKEN").unwrap_or_else(|| {
        let mut hello = CLIENT_HELLO.to_owned();
        if let Some(session) = variable("NOCTIS_AGENT_SESSION") {
            hello.push(' ');
            hello.push_str(&session);
        }
        if let Some(space) = variable("NOCTIS_CONNECT_SPACE").map(|s| s.trim().to_owned()) {
            hello.push_str(" space=");
            hello.push_str(&space);
        }
        hello
    });
    let fixed_socket = std::env::var_os("NOCTIS_AGENT_SOCKET").map(PathBuf::from);
    let mut attempt = try_sockets(fixed_socket.as_ref(), &token);
    if matches!(attempt, Attempt::Unreachable) && fixed_socket.is_none() && launch_noctis() {
        let deadline = std::time::Instant::now() + LAUNCH_TIMEOUT;
        while matches!(attempt, Attempt::Unreachable) && std::time::Instant::now() < deadline {
            std::thread::sleep(LAUNCH_POLL);
            attempt = try_sockets(None, &token);
        }
    }
    let (mut stream, reader) = match attempt {
        Attempt::Accepted(stream, reader) => (stream, reader),
        Attempt::Refused(reason) => {
            eprintln!("noctis-agent: {}", refusal_message(&reason));
            return ExitCode::FAILURE;
        }
        Attempt::Unreachable => {
            eprintln!(
                "noctis-agent: {}",
                unreachable_message(fixed_socket.is_some())
            );
            return ExitCode::FAILURE;
        }
    };

    // Noctis -> stdout; exits when Noctis disconnects.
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

    // stdin -> Noctis; ends when the agent closes stdin.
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

/// Tries `socket`, or each running Noctis's socket; the first acceptance wins, else the first
/// refusal.
fn try_sockets(socket: Option<&PathBuf>, token: &str) -> Attempt {
    let sockets = socket.map_or_else(running_sockets, |s| vec![s.clone()]);
    let mut refused = None;
    for socket in &sockets {
        match connect(socket, token) {
            Attempt::Accepted(stream, reader) => return Attempt::Accepted(stream, reader),
            Attempt::Refused(reason) => {
                refused.get_or_insert(reason);
            }
            Attempt::Unreachable => {}
        }
    }
    refused.map_or(Attempt::Unreachable, Attempt::Refused)
}

/// Connects and sends the token, then reads Noctis's answer.
fn connect(socket: &PathBuf, token: &str) -> Attempt {
    let Ok(mut stream) = UnixStream::connect(socket) else {
        return Attempt::Unreachable;
    };
    let reader = stream.try_clone().map(BufReader::new);
    let (Ok(()), Ok(mut reader)) = (writeln!(stream, "{token}"), reader) else {
        return Attempt::Refused(String::new());
    };
    let mut first = String::new();
    let _ = reader.read_line(&mut first);
    let first = first.trim_end();
    if first == ACCEPTED {
        return Attempt::Accepted(stream, reader);
    }
    let reason = first
        .strip_prefix(REFUSED)
        .map_or_default(|reason| reason.trim().to_owned());
    Attempt::Refused(reason)
}

/// Starts Noctis without bringing it to the front.
fn launch_noctis() -> bool {
    std::process::Command::new("/usr/bin/open")
        .args(["-g", "-b", BUNDLE_ID])
        .status()
        .is_ok_and(|status| status.success())
}

/// The `profile/space` values Noctis sent, comma-separated.
fn space_list(detail: &str) -> String {
    detail.split_whitespace().collect::<Vec<_>>().join(", ")
}

fn refusal_message(reason: &str) -> String {
    let (reason, detail) = reason.split_once(' ').unwrap_or((reason, ""));
    match reason {
        "malformed-space" => format!(
            "{ACTION_NEEDED} NOCTIS_CONNECT_SPACE must be a profile key and a space key joined by a slash, such as main/space. Set it to one of these, or remove it to connect to the space chosen for external agents in Noctis Settings > Agent: {}",
            space_list(detail)
        ),
        "unknown-space" => format!(
            "{ACTION_NEEDED} no Noctis space has the keys in NOCTIS_CONNECT_SPACE. Set it to one of these (profile key/space key), or to a profile key followed by /agents to have Noctis offer to create a space for agents in that profile, or remove it to connect to the space chosen for external agents in Noctis Settings > Agent: {}",
            space_list(detail)
        ),
        "connections-off" => format!(
            "{ACTION_NEEDED} agent connections are turned off in Noctis. Turn on Allow Agent Connections in Noctis Settings > Agent > External Agents, then reconnect."
        ),
        "denied" => format!(
            "{ACTION_NEEDED} Noctis did not allow this program to connect to the space (the request was denied or not answered). Reconnect and choose Allow in the dialog Noctis shows. Programs are asked once for each space, and again after their permission is removed in Settings > Agent > External Agents."
        ),
        "conversation-deleted" => format!(
            "{ACTION_NEEDED} the Noctis conversation named by NOCTIS_AGENT_SESSION no longer exists. Copy the connection settings again from the conversation's \"…\" menu in Noctis, or remove NOCTIS_AGENT_SESSION to connect to the space's external agent conversation."
        ),
        "unknown-token" => format!(
            "{ACTION_NEEDED} Noctis no longer accepts this terminal's connection key: its conversation was closed or deleted, or Noctis was restarted. Start the agent again in a new Noctis terminal."
        ),
        "space-failed" => format!(
            "{ACTION_NEEDED} Noctis could not create or save the space chosen for this connection, so it did not connect. Reconnect to choose again."
        ),
        "unidentified" => "Noctis could not identify the program that started noctis-agent, so it refused the connection. Start noctis-agent from the agent's MCP configuration.".to_owned(),
        _ => "Noctis refused the connection. Update Noctis and noctis-agent to the same version.".to_owned(),
    }
}

fn unreachable_message(fixed_socket: bool) -> String {
    if fixed_socket {
        format!(
            "{ACTION_NEEDED} the Noctis that opened this terminal is no longer running. Start the agent again in a new Noctis terminal."
        )
    } else {
        format!(
            "{ACTION_NEEDED} Noctis is not running and did not start within {} seconds. Open Noctis, then reconnect.",
            LAUNCH_TIMEOUT.as_secs()
        )
    }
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
