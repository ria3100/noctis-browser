// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Authorization of connections from external agents that have noctis in their config.
//!
//! External configs contain no token. The relay (`noctis-agent`) sends `CLIENT_HELLO` instead, and noctis
//! identifies the connecting program from the parent process of the socket peer. The space is the one
//! whose key the relay passes from `NOCTIS_SPACE`, else the default space chosen in the agent settings.
//! Each program is approved by the user once per space; it then connects to that space's external agent
//! session without asking again (revocable in the agent settings). Programs are identified by path,
//! plus the script path for interpreters such as node.

use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use noctis_agent::adapter::AgentKind;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertStyle, NSApplication};
use objc2_foundation::{NSString, NSUserDefaults};
use serde_json::{Value, json};

use super::SessionId;
use super::server::Refusal;

/// First line the relay sends in place of a token.
pub(super) const CLIENT_HELLO: &str = "noctis-agent-client";

/// NSUserDefaults key; a JSON array.
const DEFAULTS_CLIENTS: &str = "AgentClients";

/// NSUserDefaults key; the id of the space agents connect to without `NOCTIS_SPACE`.
const DEFAULTS_DEFAULT_SPACE: &str = "AgentDefaultSpace";

/// Prefix of the space key in the hello line.
const HELLO_SPACE: &str = "space=";

/// Interpreters whose script path is part of the identity.
const INTERPRETERS: [&str; 6] = ["node", "bun", "deno", "python", "ruby", "perl"];

/// Pass-through launchers; when one of these is found, its parent is the connecting program.
const LAUNCHERS: [&str; 6] = ["sh", "bash", "zsh", "dash", "env", "npx"];

/// Maximum number of ancestors to walk.
const MAX_ANCESTORS: usize = 4;

/// getsockopt option for the peer pid of a Unix domain socket (SOL_LOCAL, LOCAL_PEERPID in sys/un.h).
const SOL_LOCAL: i32 = 0;
const LOCAL_PEERPID: i32 = 2;

/// proc_pidinfo flavor PROC_PIDTBSDINFO, plus the size of struct proc_bsdinfo and the offset of pbi_ppid.
const PROC_PIDTBSDINFO: i32 = 3;
const PROC_BSDINFO_SIZE: usize = 136;
const PBI_PPID_OFFSET: usize = 16;

/// PROC_PIDPATHINFO_MAXSIZE.
const PATH_MAX_SIZE: usize = 4096;

unsafe extern "C" {
    fn getsockopt(socket: i32, level: i32, name: i32, value: *mut c_void, len: *mut u32) -> i32;
    fn proc_pidinfo(pid: i32, flavor: i32, arg: u64, buffer: *mut c_void, size: i32) -> i32;
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

/// A connecting program.
#[derive(Clone)]
pub(super) struct Client {
    /// Identity: the executable path, plus the script path for interpreters.
    key: String,
    name: String,
    path: String,
}

/// Process id of the socket peer (the relay).
fn peer_pid(stream: &UnixStream) -> Option<i32> {
    let mut pid: i32 = 0;
    let mut len = u32::try_from(std::mem::size_of::<i32>()).ok()?;
    // SAFETY: Passes an open socket descriptor and a writable i32 with its size.
    let result = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_LOCAL,
            LOCAL_PEERPID,
            (&raw mut pid).cast(),
            &raw mut len,
        )
    };
    (result == 0 && pid > 0).then_some(pid)
}

fn parent_pid(pid: i32) -> Option<i32> {
    let mut info = [0u8; PROC_BSDINFO_SIZE];
    let size = i32::try_from(PROC_BSDINFO_SIZE).ok()?;
    // SAFETY: Passes a buffer of struct proc_bsdinfo's size and that size.
    let written = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size) };
    if written != size {
        return None;
    }
    let bytes: [u8; 4] = info[PBI_PPID_OFFSET..PBI_PPID_OFFSET + 4].try_into().ok()?;
    let parent = i32::try_from(u32::from_ne_bytes(bytes)).ok()?;
    (parent > 1).then_some(parent)
}

fn executable(pid: i32) -> Option<String> {
    let mut buffer = vec![0u8; PATH_MAX_SIZE];
    let size = u32::try_from(PATH_MAX_SIZE).ok()?;
    // SAFETY: Passes a buffer of PROC_PIDPATHINFO_MAXSIZE bytes and that size.
    let written = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), size) };
    let written = usize::try_from(written).ok().filter(|n| *n > 0)?;
    buffer.truncate(written);
    String::from_utf8(buffer).ok()
}

/// The interpreter's script: the first argument not starting with `-`.
fn script_of(pid: i32) -> Option<String> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-o", "args=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let args = String::from_utf8_lossy(&output.stdout);
    args.split_whitespace()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .map(str::to_owned)
}

/// Identifies the connecting program from the socket peer. Runs on the connection thread.
pub(super) fn identify(stream: &UnixStream) -> Option<Client> {
    let mut parent = parent_pid(peer_pid(stream)?)?;
    let mut path = executable(parent)?;
    for _ in 0..MAX_ANCESTORS {
        let file = path.rsplit('/').next().unwrap_or(&path);
        if !LAUNCHERS.contains(&file) {
            break;
        }
        parent = parent_pid(parent)?;
        path = executable(parent)?;
    }
    let file = path.rsplit('/').next().unwrap_or(&path).to_owned();
    // Also match versioned names such as python3.12.
    let interpreter = INTERPRETERS.iter().any(|name| {
        file.strip_prefix(name)
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
    });
    let script = interpreter.then(|| script_of(parent)).flatten();
    let name = if let Some(app) = path.split('/').find_map(|part| part.strip_suffix(".app")) {
        app.to_owned()
    } else if let Some(script) = &script {
        let base = script.rsplit('/').next().unwrap_or(script);
        base.split('.').next().unwrap_or(base).to_owned()
    } else {
        file
    };
    let (key, shown) = match script {
        Some(script) => (
            format!("{}\t{}", without_versions(&path), without_versions(&script)),
            format!("{path} {script}"),
        ),
        None => (without_versions(&path), path),
    };
    Some(Client {
        key,
        name,
        path: shown,
    })
}

/// Replaces version components (starting with a digit and containing `.`) with `*`, so updates
/// that change versioned folders keep the same identity.
fn without_versions(path: &str) -> String {
    path.split('/')
        .map(|part| {
            if part.starts_with(|c: char| c.is_ascii_digit()) && part.contains('.') {
                "*"
            } else {
                part
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Clone)]
pub(crate) struct Approved {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) space: String,
    /// `session_key` to connect to.
    session: String,
}

impl Approved {
    pub(crate) fn session_key(&self) -> &str {
        &self.session
    }
}

thread_local! {
    /// Approvals made in a temporary profile; never persisted.
    static TEMPORARY: std::cell::RefCell<Vec<Approved>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Default space chosen in a temporary profile; never persisted.
    static TEMPORARY_DEFAULT_SPACE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// What follows `CLIENT_HELLO`: the conversation key from `NOCTIS_AGENT_SESSION` and the space key
/// from `NOCTIS_SPACE` (`<session> space=<key>`, both optional).
pub(super) fn parse_hello(rest: &str) -> (Option<String>, Option<String>) {
    let rest = rest.trim();
    let (session, space) = match rest.strip_prefix(HELLO_SPACE) {
        Some(space) => ("", Some(space)),
        None => match rest.split_once(&format!(" {HELLO_SPACE}")) {
            Some((session, space)) => (session, Some(space)),
            None => (rest, None),
        },
    };
    let text = |value: &str| Some(value.trim().to_owned()).filter(|v| !v.is_empty());
    (text(session), space.and_then(text))
}

/// Space agents connect to without `NOCTIS_SPACE`: the chosen one if it still exists, else the first.
pub(crate) fn default_space() -> String {
    let chosen = if crate::profile::is_temporary() {
        TEMPORARY_DEFAULT_SPACE.with(|d| d.borrow().clone())
    } else {
        NSUserDefaults::standardUserDefaults()
            .stringForKey(&NSString::from_str(DEFAULTS_DEFAULT_SPACE))
            .map(|id| id.to_string())
    };
    chosen
        .filter(|id| crate::space::get(id).is_some())
        .unwrap_or_else(crate::space::first_id)
}

pub(crate) fn set_default_space(id: &str) {
    if crate::profile::is_temporary() {
        TEMPORARY_DEFAULT_SPACE.with(|d| *d.borrow_mut() = Some(id.to_owned()));
        return;
    }
    // SAFETY: Stores an NSString, which is a valid property-list value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(id)),
            &NSString::from_str(DEFAULTS_DEFAULT_SPACE),
        );
    }
}

pub(crate) fn approved() -> Vec<Approved> {
    if crate::profile::is_temporary() {
        return TEMPORARY.with(|t| t.borrow().clone());
    }
    let Some(json) =
        NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str(DEFAULTS_CLIENTS))
    else {
        return Vec::new();
    };
    let Ok(Value::Array(items)) = serde_json::from_str(&json.to_string()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let text = |name: &str| item.get(name)?.as_str().map(str::to_owned);
            Some(Approved {
                key: text("key")?,
                name: text("name")?,
                path: text("path")?,
                space: text("space")?,
                session: text("session")?,
            })
        })
        .collect()
}

fn save(list: Vec<Approved>) {
    if crate::profile::is_temporary() {
        TEMPORARY.with(|t| *t.borrow_mut() = list);
        return;
    }
    let json = Value::Array(
        list.iter()
            .map(|a| {
                json!({ "key": a.key, "name": a.name, "path": a.path, "space": a.space, "session": a.session })
            })
            .collect(),
    );
    // SAFETY: Stores an NSString, which is a valid property-list value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(&json.to_string())),
            &NSString::from_str(DEFAULTS_CLIENTS),
        );
    }
}

/// Revokes a program's approval for a space and disconnects it there; the conversation is kept.
pub(crate) fn revoke(key: &str, space: &str) {
    let mut list = approved();
    let Some(index) = list.iter().position(|a| a.key == key && a.space == space) else {
        return;
    };
    let removed = list.remove(index);
    save(list);
    if let Some(id) = super::session_for_key(&removed.session) {
        super::server::disconnect(id);
    }
}

/// Removes approvals that connect to a deleted space.
pub(super) fn space_removed(space: &str) {
    let mut list = approved();
    list.retain(|a| a.space != space);
    save(list);
}

/// Checks approval, asking the user if needed (main thread), and sends the session to connect
/// to on `reply`. `requested` is the key of an external agent conversation to connect to instead of
/// the approval's own; it decides the space. Otherwise `space_key` (from `NOCTIS_SPACE`) does, else
/// the default space.
pub(super) fn authorize(
    client: &Client,
    requested: Option<&str>,
    space_key: Option<&str>,
    reply: &mpsc::Sender<Result<SessionId, Refusal>>,
) {
    let named = requested.is_some();
    let requested = requested.and_then(|key| {
        let id = super::session_for_key(key)?;
        let space = super::with_session(id, |s| {
            (s.kind == AgentKind::External && !s.terminal).then(|| s.space().to_owned())
        })??;
        Some((id, space))
    });
    if named && requested.is_none() {
        let _ = reply.send(Err(Refusal::ConversationDeleted));
        return;
    }
    let space = match (&requested, space_key) {
        (Some((_, space)), _) => space.clone(),
        (None, Some(key)) => {
            let Some(space) = crate::space::by_key(key) else {
                let keys = crate::space::all().into_iter().map(|s| s.key).collect();
                let _ = reply.send(Err(Refusal::UnknownSpace(keys)));
                return;
            };
            space.id
        }
        (None, None) => default_space(),
    };
    let mut list = approved();
    let index = list
        .iter()
        .position(|a| a.key == client.key && a.space == space);
    if let Some(index) = index {
        let session = if let Some((id, _)) = requested {
            Some(id)
        } else {
            let record = &mut list[index];
            let session = super::session_for_key(&record.session).or_else(|| {
                // If the conversation was deleted, recreate it in the same space.
                let id = super::create_session(&record.space, AgentKind::External)?;
                record.session = super::session_key(id)?;
                Some(id)
            });
            save(list);
            session
        };
        let _ = reply.send(session.ok_or(Refusal::Denied));
        return;
    }
    let session = ask(client, &space)
        .then(|| {
            let id = match requested {
                Some((id, _)) => id,
                None => super::create_session(&space, AgentKind::External)?,
            };
            let mut list = approved();
            list.push(Approved {
                key: client.key.clone(),
                name: client.name.clone(),
                path: client.path.clone(),
                space,
                session: super::session_key(id)?,
            });
            save(list);
            Some(id)
        })
        .flatten();
    crate::window::agent_client_settings::refresh();
    let _ = reply.send(session.ok_or(Refusal::Denied));
}

/// Asks whether the program may connect to `space`.
fn ask(client: &Client, space: &str) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let space = crate::space::get(space).map_or_default(|s| s.name);
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&tr!(
        "agent-client-connect-title",
        name = client.name.as_str()
    )));
    alert.setInformativeText(&NSString::from_str(&tr!(
        "agent-client-connect-message",
        path = client.path.as_str(),
        space = space
    )));
    alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-allow")));
    alert
        .addButtonWithTitle(&NSString::from_str(&tr!("agent-client-deny")))
        .setKeyEquivalent(&NSString::from_str("\u{1b}"));
    NSApplication::sharedApplication(mtm).activate();
    // The first button (allow) returns NSAlertFirstButtonReturn (1000).
    alert.runModal() == 1000
}

#[cfg(test)]
mod tests {
    use super::parse_hello;

    #[test]
    fn hello_carries_session_and_space() {
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(parse_hello(""), (None, None));
        assert_eq!(parse_hello(" abc"), (some("abc"), None));
        assert_eq!(parse_hello(" space=work"), (None, some("work")));
        assert_eq!(parse_hello(" abc space=work"), (some("abc"), some("work")));
        assert_eq!(parse_hello(" space="), (None, None));
    }
}
