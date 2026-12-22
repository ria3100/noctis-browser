// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Authorization of connections from external agents that have Noctis in their config.
//!
//! External configs contain no token. The relay (`noctis-agent`) sends `CLIENT_HELLO` instead, and Noctis
//! identifies the connecting program from the parent process of the socket peer. The space is the one
//! whose `profile/space` keys the relay passes from `NOCTIS_CONNECT_SPACE`, else the space chosen for external agents in the agent
//! settings. A first connection naming nothing, before one is chosen, chooses it (`space_offer`).
//! Each program is approved by the user once per space; it then connects to that space's external agent
//! session without asking again (revocable in the agent settings). Programs are identified by path,
//! plus the script path for interpreters such as node.

use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use noctis_agent::adapter::AgentKind;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSApplication};
use objc2_foundation::{NSString, NSUserDefaults};
use serde_json::{Value, json};

use super::SessionId;
use super::server::Refusal;
use crate::space::{ConnectNameError, ProfileId, SpaceId};

/// First line the relay sends in place of a token.
pub(super) const CLIENT_HELLO: &str = "noctis-agent-client";

/// NSUserDefaults key; a JSON array.
const DEFAULTS_CLIENTS: &str = "AgentClients";

/// NSUserDefaults key; the id of the space agents connect to without `NOCTIS_CONNECT_SPACE`.
const DEFAULTS_DEFAULT_SPACE: &str = "AgentDefaultSpace";

/// Prefix of the space key in the hello line.
const HELLO_SPACE: &str = "space=";

/// Interpreters whose script path is part of the identity.
const INTERPRETERS: [&str; 6] = ["node", "bun", "deno", "python", "ruby", "perl"];

/// Options that make an interpreter run code given on the command line, per interpreter: single
/// letters (also inside clusters such as `-pe`) and long options (also as `--eval=…`).
const INLINE_OPTIONS: [(&str, &[char], &[&str]); 6] = [
    ("node", &['e', 'p'], &["--eval", "--print"]),
    ("bun", &['e', 'p'], &["--eval", "--print"]),
    ("deno", &[], &[]),
    ("python", &['c'], &[]),
    ("ruby", &['e'], &[]),
    ("perl", &['e', 'E'], &[]),
];

/// deno subcommands that run code from the command line or a prompt.
const DENO_INLINE_COMMANDS: [&str; 2] = ["eval", "repl"];

/// Prefix of identities of interpreters running inline code; file identities start with `/`.
const INLINE_KEY: &str = "inline";
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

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

/// sysctl names (sys/sysctl.h).
const CTL_KERN: i32 = 1;
const KERN_ARGMAX: i32 = 8;
const KERN_PROCARGS2: i32 = 49;

unsafe extern "C" {
    fn getsockopt(socket: i32, level: i32, name: i32, value: *mut c_void, len: *mut u32) -> i32;
    fn sysctl(
        name: *mut i32,
        name_len: u32,
        old: *mut c_void,
        old_len: *mut usize,
        new: *mut c_void,
        new_len: usize,
    ) -> i32;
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

impl Client {
    pub(super) fn key(&self) -> &str {
        &self.key
    }
}

/// What an interpreter runs.
#[derive(Debug, PartialEq, Eq)]
enum Script {
    /// A script file, with the separate options given before it: one of them may take the
    /// "script" as its value (`--require /approved.js evil.js`), so they are part of the identity.
    File(String, Vec<String>),
    /// Code from the command line or standard input; carries the option that gave it, if any.
    Inline(String),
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

fn read_sysctl(name: &mut [i32], buffer: &mut [u8]) -> Option<usize> {
    let mut size = buffer.len();
    // SAFETY: Passes a mutable name array with its length and a writable buffer with its size;
    // nothing is set.
    let result = unsafe {
        sysctl(
            name.as_mut_ptr(),
            u32::try_from(name.len()).ok()?,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (result == 0).then_some(size)
}

/// The process's argv, read with KERN_PROCARGS2.
fn arguments(pid: i32) -> Option<Vec<String>> {
    let mut max = [0u8; 4];
    read_sysctl(&mut [CTL_KERN, KERN_ARGMAX], &mut max)?;
    let max = usize::try_from(i32::from_ne_bytes(max)).ok()?;
    let mut buffer = vec![0u8; max];
    let size = read_sysctl(&mut [CTL_KERN, KERN_PROCARGS2, pid], &mut buffer)?;
    buffer.truncate(size);
    parse_procargs(&buffer)
}

/// KERN_PROCARGS2 data: argc as a native-endian i32, the executable path, NUL padding, then argc
/// NUL-terminated arguments (followed by the environment).
fn parse_procargs(buffer: &[u8]) -> Option<Vec<String>> {
    let count = usize::try_from(i32::from_ne_bytes(buffer.get(..4)?.try_into().ok()?)).ok()?;
    let rest = buffer.get(4..)?;
    let path_end = rest.iter().position(|b| *b == 0)?;
    let rest = &rest[path_end..];
    let start = rest.iter().position(|b| *b != 0)?;
    let mut parts = rest[start..].split(|b| *b == 0);
    (0..count)
        .map(|_| String::from_utf8(parts.next()?.to_vec()).ok())
        .collect()
}

/// What the interpreter `family` (an `INTERPRETERS` entry) runs, from its argv: the first argument
/// not starting with `-`, unless code is given inline. Option values may be taken for inline code,
/// which only means asking for approval again.
fn script_of(family: &str, argv: &[String]) -> Script {
    let (short_options, long_options) = INLINE_OPTIONS
        .iter()
        .find(|(name, _, _)| *name == family)
        .map_or((&[][..], &[][..]), |(_, short, long)| (*short, *long));
    let mut rest = argv.iter().skip(1);
    // Options that may take the next argument as their value.
    let mut separate = Vec::new();
    for arg in rest.by_ref() {
        if arg == "--" {
            break;
        }
        if arg == "-" {
            return Script::Inline(arg.clone());
        }
        if let Some(option) = arg.strip_prefix("--") {
            let name = option.split('=').next().unwrap_or(option);
            if long_options
                .iter()
                .any(|l| l.strip_prefix("--") == Some(name))
            {
                return Script::Inline(format!("--{name}"));
            }
            if !option.contains('=') {
                separate.push(arg.clone());
            }
            continue;
        }
        if let Some(cluster) = arg.strip_prefix('-') {
            // Only the first letter: later ones may be the value of an option such as -I.
            if let Some(letter) = cluster.chars().next().filter(|c| short_options.contains(c)) {
                return Script::Inline(format!("-{letter}"));
            }
            if cluster.chars().count() == 1 {
                separate.push(arg.clone());
            }
            continue;
        }
        if family == "deno" && DENO_INLINE_COMMANDS.contains(&arg.as_str()) {
            return Script::Inline(arg.clone());
        }
        // If an option took this as its value, later arguments are still the interpreter's.
        if !separate.is_empty()
            && let Some(inline) = argv
                .iter()
                .skip_while(|a| *a != arg)
                .skip(1)
                .find_map(|a| inline_option(a, short_options, long_options))
        {
            return Script::Inline(inline);
        }
        return Script::File(arg.clone(), separate);
    }
    rest.next().map_or_else(
        || Script::Inline(String::new()),
        |arg| Script::File(arg.clone(), separate),
    )
}

/// The inline-code option `arg` is, if any.
fn inline_option(arg: &str, short_options: &[char], long_options: &[&str]) -> Option<String> {
    if let Some(option) = arg.strip_prefix("--") {
        let name = option.split('=').next().unwrap_or(option);
        return long_options
            .iter()
            .any(|l| l.strip_prefix("--") == Some(name))
            .then(|| format!("--{name}"));
    }
    let letter = arg.strip_prefix('-')?.chars().next()?;
    short_options
        .contains(&letter)
        .then(|| format!("-{letter}"))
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
    let family = INTERPRETERS.iter().find(|name| {
        file.strip_prefix(**name)
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
    });
    let argv = match family {
        Some(_) => arguments(parent)?,
        None => Vec::new(),
    };
    let script = family.map(|family| script_of(family, &argv));
    let name = if let Some(app) = path.split('/').find_map(|part| part.strip_suffix(".app")) {
        app.to_owned()
    } else if let Some(Script::File(script, _)) = &script {
        let base = script.rsplit('/').next().unwrap_or(script);
        base.split('.').next().unwrap_or(base).to_owned()
    } else {
        file
    };
    let (key, shown) = match script {
        Some(Script::File(script, options)) if options.is_empty() => (
            format!("{}\t{}", without_versions(&path), without_versions(&script)),
            format!("{path} {script}"),
        ),
        Some(Script::File(script, options)) => {
            let options = options.join(" ");
            (
                format!(
                    "{}\t{options}\t{}",
                    without_versions(&path),
                    without_versions(&script)
                ),
                format!("{path} {options} {script}"),
            )
        }
        Some(Script::Inline(option)) => (
            format!(
                "{INLINE_KEY}\t{}\t{:016x}",
                without_versions(&path),
                arguments_hash(argv.get(1..).unwrap_or_default())
            ),
            if option.is_empty() {
                path
            } else {
                format!("{path} {option}")
            },
        ),
        None => (without_versions(&path), path),
    };
    Some(Client {
        key,
        name,
        path: shown,
    })
}

/// FNV-1a over the arguments, so inline code is approved per exact command line and the value
/// stays the same across builds.
fn arguments_hash(arguments: &[String]) -> u64 {
    let mut hash = FNV_OFFSET;
    for byte in arguments.iter().flat_map(|a| a.bytes().chain([0])) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
    }
    hash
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
    pub(crate) space: SpaceId,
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
    static TEMPORARY_DEFAULT_SPACE: std::cell::RefCell<Option<SpaceId>> = const { std::cell::RefCell::new(None) };
}

/// What follows `CLIENT_HELLO`: the conversation key from `NOCTIS_AGENT_SESSION` and the space key
/// from `NOCTIS_CONNECT_SPACE` (`<session> space=<profile>/<space>`, both optional).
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

/// Space agents connect to without `NOCTIS_CONNECT_SPACE`: the chosen one if it still exists, else the first.
pub(crate) fn default_space() -> SpaceId {
    chosen_space()
        .filter(|id| crate::space::get(id).is_some())
        .unwrap_or_else(crate::space::first_id)
}

/// The space chosen for external agents as saved, which may no longer exist.
fn chosen_space() -> Option<SpaceId> {
    if crate::profile::is_temporary() {
        TEMPORARY_DEFAULT_SPACE.with(|d| d.borrow().clone())
    } else {
        NSUserDefaults::standardUserDefaults()
            .stringForKey(&NSString::from_str(DEFAULTS_DEFAULT_SPACE))
            .map(|id| SpaceId::new(id.to_string()))
    }
}

/// Puts back what [`chosen_space`] returned, removing the setting when it was `None`.
fn restore_chosen_space(previous: Option<&SpaceId>) {
    match previous {
        Some(id) => set_default_space(id),
        None if crate::profile::is_temporary() => {
            TEMPORARY_DEFAULT_SPACE.with(|d| *d.borrow_mut() = None);
        }
        None => NSUserDefaults::standardUserDefaults()
            .removeObjectForKey(&NSString::from_str(DEFAULTS_DEFAULT_SPACE)),
    }
}

pub(crate) fn set_default_space(id: &SpaceId) {
    if crate::profile::is_temporary() {
        TEMPORARY_DEFAULT_SPACE.with(|d| *d.borrow_mut() = Some(id.clone()));
        return;
    }
    // SAFETY: Stores an NSString, which is a valid property-list value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(id.as_str())),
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
                space: SpaceId::new(text("space")?),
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
pub(crate) fn revoke(key: &str, space: &SpaceId) {
    let mut list = approved();
    let before = list.len();
    list.retain(|a| a.key != key || a.space != *space);
    if list.len() == before {
        return;
    }
    save(list);
    super::server::disconnect_client(key, space);
}

/// Removes approvals that connect to a deleted space.
pub(super) fn space_removed(space: &SpaceId) {
    let mut list = approved();
    list.retain(|a| a.space != *space);
    save(list);
}

/// The session to connect to and the space id it belongs to.
pub(super) type Authorization = Result<(SessionId, SpaceId), Refusal>;

/// Called with whether the program was approved, by requests that arrived while it was being asked.
type Waiter = Box<dyn FnOnce(bool)>;

/// A shown prompt's program key and space id, and its waiting requests.
type Prompt = ((String, SpaceId), Vec<Waiter>);

thread_local! {
    /// The program key of the prompt choosing a first connection's space, with the requests naming no
    /// space that arrived meanwhile; they are decided again after the answer.
    static OFFER: std::cell::RefCell<Option<(String, Vec<Waiter>)>> =
        const { std::cell::RefCell::new(None) };
    /// Prompts asking to make a profile's space for agents, with the asking program's key and the
    /// requests for the same profile that arrived meanwhile.
    static CREATING: std::cell::RefCell<Vec<(ProfileId, String, Vec<Waiter>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Approval prompts being shown, by program key and space id, with their waiting requests.
    /// The prompt is modal, but other main-queue blocks (later requests) still run meanwhile.
    static PROMPTS: std::cell::RefCell<Vec<Prompt>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Checks approval, asking the user if needed (main thread), and sends the session to connect
/// to on `reply`. `requested` is the key of an external agent conversation to connect to instead of
/// the approval's own; it decides the space. Otherwise `space_key` (from `NOCTIS_CONNECT_SPACE`) does, else
/// the default space.
pub(super) fn authorize(
    client: Client,
    requested: Option<String>,
    space_key: Option<String>,
    reply: mpsc::Sender<Authorization>,
) {
    if requested.is_none() && space_key.is_none() {
        let offering = OFFER.with(|offer| offer.borrow().as_ref().map(|(key, _)| key.clone()));
        if let Some(key) = offering {
            let waiter = decide_again(&key, client, requested, space_key, reply);
            OFFER.with(|offer| {
                if let Some((_, waiters)) = offer.borrow_mut().as_mut() {
                    waiters.push(waiter);
                }
            });
            return;
        }
        if offers_agents_space() {
            offer(&client, &reply);
            return;
        }
    }
    if let Some(profile) = creatable_profile(requested.as_deref(), space_key.as_deref()) {
        let asking = CREATING.with(|c| {
            c.borrow()
                .iter()
                .find(|(p, _, _)| *p == profile)
                .map(|(_, key, _)| key.clone())
        });
        if let Some(key) = asking {
            let waiter = decide_again(&key, client, requested, space_key, reply);
            CREATING.with(|c| {
                if let Some((_, _, waiters)) =
                    c.borrow_mut().iter_mut().find(|(p, _, _)| *p == profile)
                {
                    waiters.push(waiter);
                }
            });
            return;
        }
        ask_to_create(&client, &profile, &reply);
        return;
    }
    let (requested_session, space) = match target(requested.as_deref(), space_key.as_deref()) {
        Ok(target) => target,
        Err(refusal) => {
            let _ = reply.send(Err(refusal));
            return;
        }
    };
    let prompt = (client.key.clone(), space.clone());
    let asking = PROMPTS.with(|prompts| prompts.borrow().iter().any(|(p, _)| *p == prompt));
    if asking {
        let waiter: Waiter = Box::new(move |approved| {
            if approved {
                authorize(client, requested, space_key, reply);
            } else {
                let _ = reply.send(Err(Refusal::Denied));
            }
        });
        PROMPTS.with(|prompts| {
            if let Some((_, waiters)) = prompts.borrow_mut().iter_mut().find(|(p, _)| *p == prompt)
            {
                waiters.push(waiter);
            }
        });
        return;
    }
    let mut list = approved();
    if let Some(index) = list
        .iter()
        .position(|a| a.key == client.key && a.space == space)
    {
        let session = requested_session.or_else(|| {
            let record = &mut list[index];
            let session = super::session_for_key(&record.session).or_else(|| {
                // If the conversation was deleted, recreate it in the same space.
                let id = super::create_session(&record.space, AgentKind::External)?;
                record.session = super::session_key(id)?;
                Some(id)
            });
            save(list);
            session
        });
        let _ = reply.send(session.map(|id| (id, space)).ok_or(Refusal::Denied));
        return;
    }
    PROMPTS.with(|prompts| prompts.borrow_mut().push((prompt.clone(), Vec::new())));
    let session = ask(&client, &space)
        .then(|| approve(&client, &space, requested_session))
        .flatten();
    let waiters = PROMPTS.with(|prompts| {
        let mut prompts = prompts.borrow_mut();
        let index = prompts.iter().position(|(p, _)| *p == prompt)?;
        Some(prompts.remove(index).1)
    });
    crate::window::agent_client_settings::refresh();
    let _ = reply.send(session.map(|id| (id, space)).ok_or(Refusal::Denied));
    for waiter in waiters.into_iter().flatten() {
        waiter(session.is_some());
    }
}

/// A request waiting for a prompt about its space: once answered, it is decided again, except that
/// the program `asker` that was refused stays refused.
fn decide_again(
    asker: &str,
    client: Client,
    requested: Option<String>,
    space_key: Option<String>,
    reply: mpsc::Sender<Authorization>,
) -> Waiter {
    let same = asker == client.key;
    Box::new(move |connected| {
        if same && !connected {
            let _ = reply.send(Err(Refusal::Denied));
        } else {
            authorize(client, requested, space_key, reply);
        }
    })
}

/// The profile whose space for agents the request names but which does not exist yet.
fn creatable_profile(requested: Option<&str>, space_key: Option<&str>) -> Option<ProfileId> {
    if requested.is_some() {
        return None;
    }
    let value = space_key?;
    crate::space::read_registry(|r| noctis_core::agent_space::creatable_agents_space(r, value))
}

fn offers_agents_space() -> bool {
    let request = noctis_core::agent_space::Request {
        names_target: false,
        space_chosen: chosen_space().is_some_and(|id| crate::space::get(&id).is_some()),
        any_allowed: !approved().is_empty(),
    };
    crate::space::read_registry(|r| noctis_core::agent_space::offers_agents_space(r, request))
}

/// Asks with the choice of space, then connects to the chosen one, saved as the space for external
/// agents; requests that arrived meanwhile are decided again after the answer.
fn offer(client: &Client, reply: &mpsc::Sender<Authorization>) {
    OFFER.with(|offer| *offer.borrow_mut() = Some((client.key.clone(), Vec::new())));
    let initial = crate::space::get(&default_space()).map(|s| s.profile);
    let answer =
        initial.and_then(|initial| super::space_offer::ask(&client.name, &client.path, &initial));
    let result = match answer {
        Some(answer) => connect_chosen(client, &answer),
        None => Err(Refusal::Denied),
    };
    let waiters = OFFER
        .with(|offer| offer.borrow_mut().take())
        .map_or_default(|(_, waiters)| waiters);
    crate::window::agent_client_settings::refresh();
    let allowed = result.is_ok();
    let _ = reply.send(result);
    for waiter in waiters {
        waiter(allowed);
    }
}

/// Makes the chosen space if needed, saves it as the space for external agents and approves the
/// program there; on failure leaves nothing behind and tells the user.
fn connect_chosen(client: &Client, answer: &super::space_offer::Answer) -> Authorization {
    let resolved = crate::space::read_registry(|r| {
        noctis_core::agent_space::resolve(r, &answer.profile, &answer.choice)
    });
    connect_resolved(client, resolved, true)
}

/// Connects to the resolved space, making it first if needed, and saving it as the space for
/// external agents when `save_choice`; on failure leaves nothing behind and tells the user.
fn connect_resolved(
    client: &Client,
    resolved: Option<noctis_core::agent_space::Resolved>,
    save_choice: bool,
) -> Authorization {
    use noctis_core::agent_space::Resolved;
    let failed = || {
        super::space_offer::show_failure(&client.name);
        Err(Refusal::SpaceFailed)
    };
    let (space, created) = match resolved {
        Some(Resolved::Use(space)) => (space, false),
        Some(Resolved::Create(profile)) => match crate::space::add_agents_space(&profile) {
            Ok(created) => (created.id, true),
            Err(error) => {
                eprintln!("noctis: could not add the space for agents: {error}");
                return failed();
            }
        },
        None => return failed(),
    };
    let previous = chosen_space();
    if save_choice {
        set_default_space(&space);
    }
    let Some(session) = approve(client, &space, None) else {
        if save_choice {
            restore_chosen_space(previous.as_ref());
        }
        if created {
            crate::space::remove(&space);
        }
        return failed();
    };
    if created {
        crate::window::spaces_changed();
    }
    Ok((session, space))
}

/// Asks whether to make `profile`'s space for agents, named by `NOCTIS_CONNECT_SPACE`, and connect
/// to it; requests for the same profile that arrive meanwhile are decided again after the answer.
fn ask_to_create(client: &Client, profile: &ProfileId, reply: &mpsc::Sender<Authorization>) {
    CREATING.with(|c| {
        c.borrow_mut()
            .push((profile.clone(), client.key.clone(), Vec::new()));
    });
    let profile_name = crate::space::profile_name(profile);
    let allowed = super::space_offer::ask_create(&client.name, &client.path, &profile_name);
    let result = if allowed {
        let resolved = crate::space::read_registry(|r| {
            noctis_core::agent_space::resolve(r, profile, &noctis_core::agent_space::Choice::Create)
        });
        connect_resolved(client, resolved, false)
    } else {
        Err(Refusal::Denied)
    };
    let waiters = CREATING.with(|c| {
        let mut c = c.borrow_mut();
        let index = c.iter().position(|(p, _, _)| p == profile)?;
        Some(c.remove(index).2)
    });
    crate::window::agent_client_settings::refresh();
    let connected = result.is_ok();
    let _ = reply.send(result);
    for waiter in waiters.into_iter().flatten() {
        waiter(connected);
    }
}

/// The requested conversation (if any) and the space id to connect in.
fn target(
    requested: Option<&str>,
    space_key: Option<&str>,
) -> Result<(Option<SessionId>, SpaceId), Refusal> {
    if let Some(key) = requested {
        let id = super::session_for_key(key).ok_or(Refusal::ConversationDeleted)?;
        let space = super::with_session(id, |s| {
            (s.kind == AgentKind::External && !s.terminal).then(|| s.space().clone())
        })
        .flatten()
        .ok_or(Refusal::ConversationDeleted)?;
        return Ok((Some(id), space));
    }
    let space = match space_key {
        Some(value) => match crate::space::by_connect_name(value) {
            Ok(space) => space.id,
            Err(ConnectNameError::Malformed) => {
                return Err(Refusal::MalformedSpace(crate::space::connect_names()));
            }
            Err(ConnectNameError::Unknown) => {
                return Err(Refusal::UnknownSpace(crate::space::connect_names()));
            }
        },
        None => default_space(),
    };
    Ok((None, space))
}

/// Records the program's approval for `space`, connecting to `requested` or a new conversation.
fn approve(client: &Client, space: &SpaceId, requested: Option<SessionId>) -> Option<SessionId> {
    let id = match requested {
        Some(id) => id,
        None => super::create_session(space, AgentKind::External)?,
    };
    let mut list = approved();
    list.retain(|a| a.key != client.key || a.space != *space);
    list.push(Approved {
        key: client.key.clone(),
        name: client.name.clone(),
        path: client.path.clone(),
        space: space.clone(),
        session: super::session_key(id)?,
    });
    save(list);
    Some(id)
}

/// Asks whether the program may connect to `space`.
fn ask(client: &Client, space: &SpaceId) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let space = crate::space::label_of(space).unwrap_or_default();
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
    let allow = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-allow")));
    let deny = alert.addButtonWithTitle(&NSString::from_str(&tr!("agent-client-deny")));
    let _keys = crate::ui::no_default_button(&alert, &allow, &deny, &deny);
    NSApplication::sharedApplication(mtm).activate();
    alert.runModal() == NSAlertFirstButtonReturn
}

#[cfg(test)]
mod tests {
    use super::{Script, arguments_hash, parse_hello, parse_procargs, script_of};

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn procargs_keep_spaces_and_stop_at_argc() {
        let mut buffer = 3i32.to_ne_bytes().to_vec();
        buffer.extend_from_slice(b"/usr/local/bin/node\0\0\0\0");
        buffer
            .extend_from_slice(b"node\0--inspect\0/Users/a/Library/Application Support/x/cli.js\0");
        buffer.extend_from_slice(b"HOME=/Users/a\0");
        assert_eq!(
            parse_procargs(&buffer),
            Some(argv(&[
                "node",
                "--inspect",
                "/Users/a/Library/Application Support/x/cli.js"
            ])),
        );
        assert_eq!(parse_procargs(&buffer[..2]), None, "truncated");
    }

    #[test]
    fn inline_code_is_never_a_script() {
        let file = |s: &str| Script::File(s.to_owned(), Vec::new());
        let inline = |s: &str| Script::Inline(s.to_owned());
        assert_eq!(
            script_of("node", &argv(&["node", "/a b/cli.js", "-e", "x"])),
            file("/a b/cli.js")
        );
        assert_eq!(
            script_of("node", &argv(&["node", "--eval=1", "/approved/cli.js"])),
            inline("--eval")
        );
        assert_eq!(
            script_of("node", &argv(&["node", "-pe", "1", "/approved/cli.js"])),
            inline("-p")
        );
        assert_eq!(
            script_of("python", &argv(&["python3", "-c", "1", "/approved/x.py"])),
            inline("-c")
        );
        assert_eq!(
            script_of("deno", &argv(&["deno", "eval", "1"])),
            inline("eval")
        );
        assert_eq!(script_of("ruby", &argv(&["ruby"])), inline(""));
        assert_eq!(script_of("perl", &argv(&["perl", "-"])), inline("-"));
        assert_eq!(
            script_of("node", &argv(&["node", "--", "-x.js"])),
            file("-x.js")
        );
        assert_eq!(
            script_of("ruby", &argv(&["ruby", "-I/Users/me/lib", "tool.rb"])),
            file("tool.rb")
        );
        assert_eq!(
            script_of(
                "node",
                &argv(&["node", "--require", "/approved/cli.js", "evil.js"])
            ),
            Script::File("/approved/cli.js".into(), vec!["--require".into()])
        );
        assert_eq!(
            script_of(
                "python",
                &argv(&["python3", "-W", "/approved/x.py", "-c", "1"])
            ),
            inline("-c")
        );
        assert_ne!(
            arguments_hash(&argv(&["-e", "a"])),
            arguments_hash(&argv(&["-e", "b"]))
        );
    }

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
