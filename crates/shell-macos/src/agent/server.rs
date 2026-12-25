// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Unix domain socket that accepts connections from the relay (`noctis-agent`).
//!
//! The socket lives in an owner-only (0700) directory. The first line of a connection is a
//! token; unknown tokens are dropped. After that, MCP JSON-RPC arrives one line at a time and
//! tool calls run on the main thread.

use crate::space::SpaceId;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use noctis_agent::mcp::{self, Incoming};

use super::SessionId;

/// First line sent after accepting a token; the relay discards it.
const ACCEPTED: &str = "noctis-agent-accepted";

/// First line sent before closing a refused connection, followed by a space and a `Refusal` code,
/// so the relay can tell the agent why.
const REFUSED: &str = "noctis-agent-refused";
/// Under the temporary folder, for a test build.
const TEST_SOCKET_FOLDER: &str = "noctis-agent";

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
    /// The token is unknown: its conversation was closed or deleted, or Noctis restarted.
    UnknownToken,
    /// NOCTIS_CONNECT_SPACE is not `profile/space`; carries every space's value.
    MalformedSpace(Vec<String>),
    /// No space has the keys in NOCTIS_CONNECT_SPACE; carries every space's value.
    UnknownSpace(Vec<String>),
    /// The space chosen for the first connection could not be made or saved.
    SpaceFailed,
}

impl Refusal {
    /// The code, followed by the values that name spaces for `MalformedSpace` and `UnknownSpace`.
    fn line(&self) -> String {
        match self {
            Self::MalformedSpace(values) | Self::UnknownSpace(values) => {
                format!("{} {}", self.code(), values.join(" "))
            }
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
            Self::MalformedSpace(_) => "malformed-space",
            Self::UnknownSpace(_) => "unknown-space",
            Self::SpaceFailed => "space-failed",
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

/// Open relay connections; removed when they close.
static CONNECTIONS: Mutex<Vec<Connection>> = Mutex::new(Vec::new());

static NEXT_CONNECTION: AtomicU64 = AtomicU64::new(1);

struct Connection {
    id: u64,
    session: SessionId,
    external: bool,
    /// Approved program key and space id, for connections authorized by a hello.
    client: Option<(String, SpaceId)>,
    stream: UnixStream,
}

impl Connection {
    fn shutdown(&self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

fn connections() -> std::sync::MutexGuard<'static, Vec<Connection>> {
    CONNECTIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shuts down and forgets the connections matching `matches`.
fn drop_connections(matches: impl Fn(&Connection) -> bool) {
    connections().retain(|connection| {
        if matches(connection) {
            connection.shutdown();
            false
        } else {
            true
        }
    });
}

/// Records a connection; refused if it is external and external agents were turned off meanwhile.
/// Checked under the lock so `set_external_allowed` either sees this connection or it sees the flag.
fn register(
    session: SessionId,
    external: bool,
    client: Option<(String, SpaceId)>,
    stream: &UnixStream,
) -> Result<Option<u64>, Refusal> {
    let mut connections = connections();
    if external && !external_allowed() {
        return Err(Refusal::ConnectionsOff);
    }
    let Ok(stream) = stream.try_clone() else {
        return Ok(None);
    };
    let id = NEXT_CONNECTION.fetch_add(1, Ordering::Relaxed);
    connections.push(Connection {
        id,
        session,
        external,
        client,
        stream,
    });
    Ok(Some(id))
}

/// Forgets a closed connection; true if it was the session's last one.
fn unregister(id: Option<u64>, session: SessionId) -> bool {
    let mut connections = connections();
    connections.retain(|connection| Some(connection.id) != id);
    !connections.iter().any(|c| c.session == session)
}

fn connected(session: SessionId) -> bool {
    connections().iter().any(|c| c.session == session)
}

/// Whether external agents may connect (Allow Agent Connections in the agent settings).
static EXTERNAL_ALLOWED: AtomicBool = AtomicBool::new(true);

/// Turning it off also drops external agents' connections. Conversations Noctis runs itself are
/// not affected.
pub(super) fn set_external_allowed(allowed: bool) {
    EXTERNAL_ALLOWED.store(allowed, Ordering::Relaxed);
    if !allowed {
        drop_connections(|connection| connection.external);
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

/// The sockets' folder, where `noctis-agent` looks for them. A test build's are elsewhere, so the
/// installed app's agents never reach it.
fn directory() -> Option<PathBuf> {
    if crate::profile::is_test_build() {
        return Some(std::env::temp_dir().join(TEST_SOCKET_FOLDER));
    }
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

/// Removes sockets left by a crashed Noctis (ones that refuse connections).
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
    drop_connections(|connection| connection.session == session);
}

/// Drops the connections a program made after being approved for `space`.
pub(super) fn disconnect_client(key: &str, space: &SpaceId) {
    drop_connections(|connection| {
        connection
            .client
            .as_ref()
            .is_some_and(|(k, s)| k == key && s == space)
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
    let (session, external, client) = if let Some(requested) = hello {
        // An external agent without a token: identify the peer process and wait for approval.
        if !external_allowed() {
            return refuse(&stream, &Refusal::ConnectionsOff);
        }
        let Some(client) = super::clients::identify(&stream) else {
            return refuse(&stream, &Refusal::Unidentified);
        };
        let (requested, space) = super::clients::parse_hello(requested);
        let key = client.key().to_owned();
        let (answer, answered) = mpsc::channel();
        super::on_main(move || {
            super::clients::authorize(client, requested, space, answer);
        });
        match answered.recv() {
            Ok(Ok((session, space))) => (session, true, Some((key, space))),
            Ok(Err(refusal)) => return refuse(&stream, &refusal),
            Err(_) => return refuse(&stream, &Refusal::Denied),
        }
    } else {
        let Some((session, external)) = session_for(token) else {
            return refuse(&stream, &Refusal::UnknownToken);
        };
        (session, external, None)
    };
    let connection = match register(session, external, client, &stream) {
        Ok(connection) => connection,
        Err(refusal) => return refuse(&stream, &refusal),
    };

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
                // Each connection of an external agent is its own conversation.
                let conversation = (session, if external { connection.unwrap_or(0) } else { 0 });
                super::on_main(move || {
                    super::exec::call(
                        conversation,
                        id,
                        &name,
                        arguments,
                        super::exec::Reply::new(reply),
                    );
                });
            }
        }
    }
    if external && let Some(connection) = connection {
        super::on_main(move || super::exec::forget_scripts(session, Some(connection)));
    }
    // Another connection may have opened since; only the session's last one cleans up.
    if unregister(connection, session) {
        super::on_main(move || {
            if !connected(session) {
                super::disconnected(session);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::os::unix::net::UnixStream;

    use super::{
        SessionId, SpaceId, connections, disconnect_client, register, set_external_allowed,
    };

    fn is_closed(peer: &mut UnixStream) -> bool {
        let mut byte = [0_u8; 1];
        matches!(peer.read(&mut byte), Ok(0))
    }

    fn is_registered(id: Option<u64>) -> bool {
        connections().iter().any(|c| Some(c.id) == id)
    }

    /// One test, since the switch is shared by the whole process.
    #[test]
    fn turning_external_agents_off_refuses_and_drops_them_and_only_them() {
        let (external, mut external_peer) = UnixStream::pair().unwrap();
        let (own, own_peer) = UnixStream::pair().unwrap();
        set_external_allowed(true);
        let external_id = register(SessionId(9001), true, None, &external).unwrap();
        let own_id = register(SessionId(9002), false, None, &own).unwrap();

        set_external_allowed(false);
        assert!(!is_registered(external_id));
        assert!(is_closed(&mut external_peer));
        assert!(is_registered(own_id));

        let (late, _late_peer) = UnixStream::pair().unwrap();
        assert!(register(SessionId(9003), true, None, &late).is_err());

        set_external_allowed(true);
        drop(own_peer);
        connections().retain(|c| Some(c.id) != own_id);
    }

    #[test]
    fn revoking_disconnects_only_that_program_in_that_space() {
        let client = |key: &str, space: &str| Some((key.to_owned(), SpaceId::new(space)));
        let (a_work, mut a_work_peer) = UnixStream::pair().unwrap();
        let (a_home, _a_home_peer) = UnixStream::pair().unwrap();
        let (b_work, _b_work_peer) = UnixStream::pair().unwrap();
        let ids = [
            register(SessionId(9101), false, client("revoke-a", "work"), &a_work).unwrap(),
            register(SessionId(9102), false, client("revoke-a", "home"), &a_home).unwrap(),
            register(SessionId(9103), false, client("revoke-b", "work"), &b_work).unwrap(),
        ];
        disconnect_client("revoke-a", &SpaceId::new("work"));
        assert!(!is_registered(ids[0]));
        assert!(is_closed(&mut a_work_peer));
        assert!(is_registered(ids[1]));
        assert!(is_registered(ids[2]));
        connections().retain(|c| !ids.contains(&Some(c.id)));
    }
}
