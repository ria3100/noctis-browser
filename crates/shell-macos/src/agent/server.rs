// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unix domain socket that accepts connections from the relay (`noctis-agent`).
//!
//! The socket lives in an owner-only (0700) directory. The first line of a connection is a
//! token; unknown tokens are dropped. After that, MCP JSON-RPC arrives one line at a time and
//! tool calls run on the main thread.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use noctis_agent::mcp::{self, Incoming};

use super::SessionId;

/// First line sent after accepting a token; the relay discards it.
const ACCEPTED: &str = "noctis-agent-accepted";

/// First line sent before closing a refused connection, followed by a space and a `Refusal` code,
/// so the relay can tell the agent why.
const REFUSED: &str = "noctis-agent-refused";

/// Why a connection was refused; the codes are shared with the relay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// Allow Agent Connections is off.
    ConnectionsOff,
    /// The user denied the program, or did not answer.
    Denied,
    /// The peer process could not be identified.
    Unidentified,
    /// The conversation named by NOCTIS_AGENT_SESSION no longer exists.
    ConversationDeleted,
    /// The token is unknown: its conversation was closed or deleted, or noctis restarted.
    UnknownToken,
    /// No space has the key in NOCTIS_SPACE; carries the keys of all spaces.
    UnknownSpace(Vec<String>),
}

impl Refusal {
    /// The code, followed by the space keys for `UnknownSpace`.
    fn line(&self) -> String {
        match self {
            Self::UnknownSpace(keys) => format!("unknown-space {}", keys.join(" ")),
            other => other.code().to_owned(),
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Self::ConnectionsOff => "connections-off",
            Self::Denied => "denied",
            Self::Unidentified => "unidentified",
            Self::ConversationDeleted => "conversation-deleted",
            Self::UnknownToken => "unknown-token",
            Self::UnknownSpace(_) => "unknown-space",
        }
    }
}

fn refuse(mut stream: &UnixStream, refusal: &Refusal) {
    let _ = writeln!(stream, "{REFUSED} {}", refusal.line());
    let _ = stream.flush();
}

/// Opened once; stays `None` if opening failed.
static SOCKET: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Token to session, and whether the session is an external agent's.
static TOKENS: Mutex<Option<HashMap<String, (SessionId, bool)>>> = Mutex::new(None);

/// Dropped when the session closes; the flag marks external agents' connections.
static CONNECTIONS: Mutex<Vec<(SessionId, bool, UnixStream)>> = Mutex::new(Vec::new());

/// Whether external agents may connect (Allow Agent Connections in the agent settings).
static EXTERNAL_ALLOWED: AtomicBool = AtomicBool::new(true);

/// Turning it off also drops external agents' connections. Conversations noctis runs itself are
/// not affected.
pub(super) fn set_external_allowed(allowed: bool) {
    EXTERNAL_ALLOWED.store(allowed, Ordering::Relaxed);
    if !allowed {
        CONNECTIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|(_, external, stream)| {
                if *external {
                    let _ = stream.shutdown(std::net::Shutdown::Both);
                }
                !*external
            });
    }
}

fn external_allowed() -> bool {
    EXTERNAL_ALLOWED.load(Ordering::Relaxed)
}

pub(super) fn start() -> Option<PathBuf> {
    SOCKET
        .get_or_init(|| match listen() {
            Ok(path) => Some(path),
            Err(error) => {
                eprintln!("noctis: could not open the agent socket: {error}");
                None
            }
        })
        .clone()
}

pub(super) fn remove_socket() {
    if let Some(Some(path)) = SOCKET.get() {
        let _ = std::fs::remove_file(path);
    }
}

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

/// Removes sockets left by a crashed noctis (ones that refuse connections).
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

pub(super) fn allow(token: &str, session: SessionId, external: bool) {
    let mut tokens = TOKENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    tokens
        .get_or_insert_with(HashMap::new)
        .insert(token.to_owned(), (session, external));
}

/// Also drops the session's connections.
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

pub(super) fn disconnect(session: SessionId) {
    let mut connections = CONNECTIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    connections.retain(|(id, _, stream)| {
        if *id == session {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            false
        } else {
            true
        }
    });
}

fn session_for(token: &str) -> Option<(SessionId, bool)> {
    TOKENS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()?
        .get(token)
        .copied()
}

/// Runs on a per-connection thread.
fn serve(stream: UnixStream) {
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut lines = BufReader::new(read_half).lines();
    let Some(Ok(token)) = lines.next() else {
        return;
    };
    let token = token.trim();
    let hello = token
        .strip_prefix(super::clients::CLIENT_HELLO)
        .filter(|rest| rest.is_empty() || rest.starts_with(' '));
    let (session, external) = if let Some(requested) = hello {
        // An external agent without a token: identify the peer process and wait for approval.
        if !external_allowed() {
            return refuse(&stream, &Refusal::ConnectionsOff);
        }
        let Some(client) = super::clients::identify(&stream) else {
            return refuse(&stream, &Refusal::Unidentified);
        };
        let (requested, space) = super::clients::parse_hello(requested);
        let (answer, answered) = mpsc::channel();
        super::on_main(move || {
            super::clients::authorize(&client, requested.as_deref(), space.as_deref(), &answer);
        });
        match answered.recv() {
            Ok(Ok(session)) => (session, true),
            Ok(Err(refusal)) => return refuse(&stream, &refusal),
            Err(_) => return refuse(&stream, &Refusal::Denied),
        }
    } else {
        let Some((session, external)) = session_for(token) else {
            return refuse(&stream, &Refusal::UnknownToken);
        };
        if external && !external_allowed() {
            return refuse(&stream, &Refusal::ConnectionsOff);
        }
        (session, external)
    };
    if let Ok(clone) = stream.try_clone() {
        CONNECTIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((session, external, clone));
    }

    // Replies are written from one thread so the main thread never blocks on writes.
    let (reply, replies) = mpsc::channel::<String>();
    // Sent before any MCP line; the relay uses it when probing for the socket.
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
