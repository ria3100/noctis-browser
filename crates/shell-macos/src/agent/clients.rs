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
//! plus for interpreters such as node the script and every argument before it; when the script
//! cannot be found, by a hash of the whole command line.

use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;

use noctis_agent::adapter::AgentKind;
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_foundation::NSString;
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

/// How an interpreter's command line is read to find what it runs. Option names are compared
/// exactly; a value can also be joined to its option (`--name=value`, `-name:value`, and for
/// single letters `-xVALUE`).
struct Syntax {
    /// Lowercase executable name; versioned names such as `python3.12` match too.
    name: &'static str,
    /// Single-letter options may be grouped (`-uB`, `-pe`).
    clusters: bool,
    /// Options followed by a value.
    takes_value: &'static [&'static str],
    /// Single-letter options whose value, if any, is the rest of the group (`-x/dir`, `-W2`).
    joined_value: &'static [&'static str],
    /// Options whose value is what runs (`python -m module`, `java -jar app.jar`).
    runs_value: &'static [&'static str],
    /// Those of `runs_value` whose value names a module or class, not a file.
    runs_module: &'static [&'static str],
    /// Options that run code from the command line or a prompt.
    inline: &'static [&'static str],
    /// Subcommands before what runs (`deno run`).
    subcommands: &'static [&'static str],
    /// Subcommands that run code from the command line or a prompt.
    inline_subcommands: &'static [&'static str],
}

/// Interpreters whose script, and the arguments before it, are part of the identity.
const INTERPRETERS: [Syntax; 11] = [
    Syntax {
        name: "node",
        clusters: true,
        takes_value: &[
            "-r",
            "--require",
            "--import",
            "--loader",
            "--experimental-loader",
            "-C",
            "--conditions",
            "--env-file",
            "--env-file-if-exists",
            "--inspect-port",
            "--debug-port",
            "--title",
            "--input-type",
            "--openssl-config",
            "--redirect-warnings",
            "--icu-data-dir",
            "--disable-warning",
            "--watch-path",
            "--test-reporter",
            "--test-reporter-destination",
            "--test-name-pattern",
            "--test-skip-pattern",
            "--test-shard",
            "--cpu-prof-dir",
            "--cpu-prof-name",
            "--heap-prof-dir",
            "--heap-prof-name",
            "--diagnostic-dir",
            "--report-dir",
            "--report-directory",
            "--report-filename",
            "--report-signal",
            "--dns-result-order",
            "--experimental-config-file",
            "--secure-heap",
            "--secure-heap-min",
            "--unhandled-rejections",
            "--trace-event-categories",
            "--trace-event-file-pattern",
            "--localstorage-file",
            "--experimental-sea-config",
        ],
        joined_value: &[],
        runs_value: &[],
        runs_module: &[],
        inline: &[
            "-e",
            "--eval",
            "-p",
            "--print",
            "-i",
            "--interactive",
            "--run",
        ],
        subcommands: &["inspect"],
        inline_subcommands: &[],
    },
    Syntax {
        name: "bun",
        clusters: true,
        takes_value: &[
            "-r",
            "--preload",
            "--cwd",
            "-c",
            "--config",
            "--env-file",
            "--tsconfig-override",
            "-d",
            "--define",
            "-l",
            "--loader",
            "--port",
            "--main-fields",
            "--conditions",
            "--extension-order",
            "--jsx-factory",
            "--jsx-fragment",
            "--jsx-import-source",
            "--jsx-runtime",
            "-F",
            "--filter",
            "--elide-lines",
            "--shell",
        ],
        joined_value: &[],
        runs_value: &[],
        runs_module: &[],
        inline: &["-e", "--eval", "-p", "--print"],
        subcommands: &["run", "x", "test"],
        inline_subcommands: &["exec", "repl"],
    },
    Syntax {
        name: "deno",
        clusters: true,
        takes_value: &[
            "-c",
            "--config",
            "--import-map",
            "--lock",
            "--cert",
            "--location",
            "--seed",
            "-L",
            "--log-level",
            "--port",
            "--host",
            "--ext",
            "--filter",
            "--reporter",
            "--junit-path",
            "--preload",
            "--require",
            "--conditions",
            "--node-modules-linker",
            "--min-dep-age",
            "--inspect-publish-uid",
        ],
        joined_value: &[],
        runs_value: &[],
        runs_module: &[],
        inline: &[],
        subcommands: &["run", "watch", "serve", "test", "bench", "task", "x"],
        inline_subcommands: &["eval", "repl", "jupyter", "sandbox"],
    },
    Syntax {
        name: "python",
        clusters: true,
        takes_value: &["-W", "-X", "--check-hash-based-pycs"],
        joined_value: &[],
        runs_value: &["-m"],
        runs_module: &["-m"],
        inline: &["-c"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "ruby",
        clusters: true,
        takes_value: &[
            "-I",
            "-r",
            "-C",
            "-E",
            "-F",
            "--encoding",
            "--external-encoding",
            "--internal-encoding",
            "--enable",
            "--disable",
            "--dump",
            "--backtrace-limit",
            "--crash-report",
        ],
        joined_value: &["-x", "-0", "-W", "-K", "-T", "-i"],
        runs_value: &[],
        runs_module: &[],
        inline: &["-e"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "perl",
        clusters: true,
        takes_value: &["-I"],
        joined_value: &["-M", "-m", "-x", "-i", "-l", "-0", "-C", "-d", "-D", "-V"],
        runs_value: &[],
        runs_module: &[],
        inline: &["-e", "-E"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "php",
        clusters: true,
        takes_value: &["-c", "-d", "-z", "-t"],
        joined_value: &[],
        runs_value: &["-f", "-F"],
        runs_module: &[],
        inline: &["-r", "-a", "-B", "-R", "-E", "-S"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "java",
        clusters: false,
        takes_value: &[
            "-cp",
            "-classpath",
            "--class-path",
            "-p",
            "--module-path",
            "--upgrade-module-path",
            "--add-modules",
            "--enable-native-access",
            "--add-reads",
            "--add-exports",
            "--add-opens",
            "--limit-modules",
            "--patch-module",
            "--source",
        ],
        joined_value: &[],
        runs_value: &["-jar", "-m", "--module"],
        runs_module: &["-m", "--module"],
        inline: &["-d", "--describe-module"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "osascript",
        clusters: false,
        takes_value: &["-l", "-s"],
        joined_value: &[],
        runs_value: &[],
        runs_module: &[],
        inline: &["-e", "-i"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "lua",
        clusters: true,
        takes_value: &["-l"],
        joined_value: &[],
        runs_value: &[],
        runs_module: &[],
        inline: &["-e", "-i"],
        subcommands: &[],
        inline_subcommands: &[],
    },
    Syntax {
        name: "rscript",
        clusters: false,
        takes_value: &[],
        joined_value: &[],
        runs_value: &[],
        runs_module: &[],
        inline: &["-e"],
        subcommands: &[],
        inline_subcommands: &[],
    },
];

/// Prefix of identities of interpreters whose script could not be found; they are approved per
/// exact command line. File identities start with `/`.
const INLINE_KEY: &str = "inline";

/// Most characters of a command line shown when asking.
const MAX_SHOWN_COMMAND_CHARS: usize = 1000;

/// Pass-through launchers; when one of these is found, its parent is the connecting program.
const LAUNCHERS: [&str; 6] = ["sh", "bash", "zsh", "dash", "env", "npx"];

/// Maximum number of ancestors to walk.
const MAX_ANCESTORS: usize = 4;

/// getsockopt option for the peer pid of a Unix domain socket (SOL_LOCAL, LOCAL_PEERPID in sys/un.h).
const SOL_LOCAL: i32 = 0;
const LOCAL_PEERPID: i32 = 2;

/// proc_pidinfo flavor PROC_PIDTBSDINFO, plus the size of struct proc_bsdinfo and the offsets of
/// pbi_ppid, pbi_start_tvsec and pbi_start_tvusec.
const PROC_PIDTBSDINFO: i32 = 3;
const PROC_BSDINFO_SIZE: usize = 136;
const PBI_PPID_OFFSET: usize = 16;
const PBI_START_SEC_OFFSET: usize = 120;
const PBI_START_USEC_OFFSET: usize = 128;

/// proc_pidinfo flavor PROC_PIDVNODEPATHINFO, plus the size of struct proc_vnodepathinfo, the
/// offset of pvi_cdir.vip_path in it and MAXPATHLEN.
const PROC_PIDVNODEPATHINFO: i32 = 9;
const PROC_VNODEPATHINFO_SIZE: usize = 2352;
const CDIR_PATH_OFFSET: usize = 152;
const MAX_PATH_LEN: usize = 1024;
/// CC_SHA256_DIGEST_LENGTH (CommonCrypto/CommonDigest.h).
const CC_SHA256_DIGEST_LENGTH: usize = 32;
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
    fn CC_SHA256(data: *const c_void, len: u32, md: *mut u8) -> *mut u8;
}

/// A connecting program.
#[derive(Clone)]
pub(super) struct Client {
    /// Identity: the executable path, plus for interpreters the script and the arguments before
    /// it, or a hash of the command line.
    key: String,
    name: String,
    path: String,
    /// The relay, and the program that started it, as they were when identified.
    relay: Process,
    program: Process,
}

/// One run of an executable: a process ID is reused only by a process started later.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Process {
    id: i32,
    /// Seconds and microseconds.
    started: (u64, u64),
    executable: String,
}

impl Client {
    /// Whether the relay is still there, and the program that asked still runs the same
    /// executable. What it shows as its arguments may have changed: it may rewrite them.
    pub(super) fn still_running(&self) -> bool {
        [&self.relay, &self.program]
            .into_iter()
            .all(|asked| process(asked.id).as_ref() == Some(asked))
    }

    pub(super) fn key(&self) -> &str {
        &self.key
    }
}

/// What an interpreter runs.
#[derive(Debug, PartialEq, Eq)]
enum Script {
    /// A file, module, class or task, with every argument before it. `file` is false for what
    /// an option names as a module or class.
    Found {
        before: Vec<String>,
        script: String,
        file: bool,
    },
    /// Code from the command line, standard input or a prompt, or a command line that could not
    /// be read.
    Unknown,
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

/// The process's struct proc_bsdinfo.
fn bsd_info(pid: i32) -> Option<[u8; PROC_BSDINFO_SIZE]> {
    let mut info = [0u8; PROC_BSDINFO_SIZE];
    let size = i32::try_from(PROC_BSDINFO_SIZE).ok()?;
    // SAFETY: Passes a buffer of struct proc_bsdinfo's size and that size.
    let written = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size) };
    (written == size).then_some(info)
}

fn parent_pid(pid: i32) -> Option<i32> {
    let info = bsd_info(pid)?;
    let bytes: [u8; 4] = info[PBI_PPID_OFFSET..PBI_PPID_OFFSET + 4].try_into().ok()?;
    let parent = i32::try_from(u32::from_ne_bytes(bytes)).ok()?;
    (parent > 1).then_some(parent)
}

fn process(pid: i32) -> Option<Process> {
    let info = bsd_info(pid)?;
    let word = |offset: usize| {
        let bytes: [u8; 8] = info[offset..offset + 8].try_into().ok()?;
        Some(u64::from_ne_bytes(bytes))
    };
    Some(Process {
        id: pid,
        started: (word(PBI_START_SEC_OFFSET)?, word(PBI_START_USEC_OFFSET)?),
        executable: executable(pid)?,
    })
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

/// What an interpreter with `syntax` runs, from its argv: the first argument that is not an
/// option, an option's value or a subcommand, or what an option such as `-m` names.
fn script_of(syntax: &Syntax, argv: &[String]) -> Script {
    let found = |index: usize, file: bool| Script::Found {
        before: argv[1..index].to_vec(),
        script: argv[index].clone(),
        file,
    };
    let mut subcommand_seen = false;
    let mut index = 1;
    while let Some(arg) = argv.get(index) {
        match read_argument(syntax, arg, subcommand_seen) {
            Argument::Flag => index += 1,
            Argument::Value => index += 2,
            Argument::Subcommand => {
                subcommand_seen = true;
                index += 1;
            }
            Argument::ScriptNext { module } => {
                return if index + 1 < argv.len() {
                    found(index + 1, !module)
                } else {
                    Script::Unknown
                };
            }
            Argument::Script { module } => return found(index, !module),
            Argument::Inline => return Script::Unknown,
        }
    }
    Script::Unknown
}

/// What one argument of an interpreter's command line is.
enum Argument {
    /// An option without a value, or with its value joined to it.
    Flag,
    /// An option whose value is the next argument.
    Value,
    Subcommand,
    /// What runs is the next argument (`--`, `-m module`).
    ScriptNext {
        module: bool,
    },
    /// This argument is what runs, or holds it (`-mmodule`).
    Script {
        module: bool,
    },
    Inline,
}

fn read_argument(syntax: &Syntax, arg: &str, subcommand_seen: bool) -> Argument {
    if arg == "--" {
        return Argument::ScriptNext { module: false };
    }
    if arg == "-" {
        return Argument::Inline;
    }
    if !arg.starts_with('-') {
        if !subcommand_seen && syntax.inline_subcommands.contains(&arg) {
            return Argument::Inline;
        }
        if !subcommand_seen && syntax.subcommands.contains(&arg) {
            return Argument::Subcommand;
        }
        return Argument::Script { module: false };
    }
    let (name, joined) = match arg.find(['=', ':']) {
        Some(at) if arg.starts_with("--") || !syntax.clusters || at > 2 => (&arg[..at], true),
        _ => (arg, false),
    };
    let listed = |list: &[&str]| list.contains(&name);
    if listed(syntax.inline) {
        return Argument::Inline;
    }
    if listed(syntax.runs_value) {
        let module = listed(syntax.runs_module);
        return if joined {
            Argument::Script { module }
        } else {
            Argument::ScriptNext { module }
        };
    }
    if listed(syntax.takes_value) {
        return if joined {
            Argument::Flag
        } else {
            Argument::Value
        };
    }
    if arg.starts_with("--") || !syntax.clusters {
        return Argument::Flag;
    }
    // A group of single letters; the first that takes a value takes the rest of the group, or
    // the next argument when nothing follows it.
    let letters: Vec<char> = arg.chars().skip(1).collect();
    for (at, letter) in letters.iter().enumerate() {
        let option = format!("-{letter}");
        let option = option.as_str();
        let rest_empty = at + 1 == letters.len();
        if syntax.inline.contains(&option) {
            return Argument::Inline;
        }
        if syntax.runs_value.contains(&option) {
            let module = syntax.runs_module.contains(&option);
            return if rest_empty {
                Argument::ScriptNext { module }
            } else {
                Argument::Script { module }
            };
        }
        if syntax.takes_value.contains(&option) {
            return if rest_empty {
                Argument::Value
            } else {
                Argument::Flag
            };
        }
        if syntax.joined_value.contains(&option) {
            // The value may be optional, so later letters may be options again (`perl -le`).
            let inline_later = letters[at + 1..]
                .iter()
                .any(|later| syntax.inline.contains(&format!("-{later}").as_str()));
            return if inline_later {
                Argument::Inline
            } else {
                Argument::Flag
            };
        }
    }
    Argument::Flag
}

/// The interpreter an executable file name belongs to, ignoring case and a version suffix.
fn interpreter(file: &str) -> Option<&'static Syntax> {
    let file = file.to_ascii_lowercase();
    INTERPRETERS.iter().find(|syntax| {
        file.strip_prefix(syntax.name)
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
    })
}

/// Identifies the connecting program from the socket peer. Runs on the connection thread.
pub(super) fn identify(stream: &UnixStream) -> Option<Client> {
    identify_relay(peer_pid(stream)?)
}

/// Identifies the program that started the relay with process id `relay`.
fn identify_relay(relay: i32) -> Option<Client> {
    let relay = process(relay)?;
    let mut parent = parent_pid(relay.id)?;
    let mut path = executable(parent)?;
    for _ in 0..MAX_ANCESTORS {
        let file = path.rsplit('/').next().unwrap_or(&path);
        if !LAUNCHERS.contains(&file) {
            break;
        }
        parent = parent_pid(parent)?;
        path = executable(parent)?;
    }
    // Read before the arguments, so that a program replaced meanwhile does not pass later.
    let program = process(parent).filter(|p| p.executable == path)?;
    let file = path.rsplit('/').next().unwrap_or(&path).to_owned();
    let syntax = interpreter(&file);
    let argv = match syntax {
        Some(_) => arguments(parent)?,
        None => Vec::new(),
    };
    let script = syntax.map(|syntax| {
        let script = script_of(syntax, &argv);
        let folder = working_folder(parent);
        absolute(script, folder.as_deref())
    });
    let name = display_name(&path, &file, syntax, script.as_ref());
    let (key, shown) = identity(&path, script, argv.get(1..).unwrap_or_default());
    Some(Client {
        key,
        name,
        path: crate::ui::untrusted_line(&shown, MAX_SHOWN_COMMAND_CHARS),
        relay,
        program,
    })
}

/// The name shown for the program: the app it is in, unless that app is the interpreter's own
/// (Python.app); else the script's name; else the executable's.
fn display_name(
    path: &str,
    file: &str,
    syntax: Option<&Syntax>,
    script: Option<&Script>,
) -> String {
    let app = path
        .split('/')
        .find_map(|part| part.strip_suffix(".app"))
        .filter(|app| {
            let own = interpreter(app).map(|own| own.name);
            own.is_none() || own != syntax.map(|syntax| syntax.name)
        });
    if let Some(app) = app {
        return app.to_owned();
    }
    if let Some(Script::Found { script, .. }) = script {
        let base = script.rsplit('/').next().unwrap_or(script);
        return base.split('.').next().unwrap_or(base).to_owned();
    }
    file.to_owned()
}

/// A relative script file made absolute against the process's working folder, when a file is
/// there; anything else is kept as given.
fn absolute(script: Script, folder: Option<&str>) -> Script {
    let Script::Found {
        before,
        script,
        file: true,
    } = script
    else {
        return script;
    };
    let resolved = folder
        .filter(|_| !script.starts_with('/'))
        .map(|folder| std::path::Path::new(folder).join(&script))
        .filter(|path| path.is_file())
        .and_then(|path| path.canonicalize().ok())
        .and_then(|path| path.to_str().map(str::to_owned));
    Script::Found {
        before,
        script: resolved.unwrap_or(script),
        file: true,
    }
}

/// The process's current working folder (PROC_PIDVNODEPATHINFO).
fn working_folder(pid: i32) -> Option<String> {
    let mut info = vec![0u8; PROC_VNODEPATHINFO_SIZE];
    let size = i32::try_from(PROC_VNODEPATHINFO_SIZE).ok()?;
    // SAFETY: Passes a buffer of struct proc_vnodepathinfo's size and that size.
    let written = unsafe {
        proc_pidinfo(
            pid,
            PROC_PIDVNODEPATHINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    let path = &info[CDIR_PATH_OFFSET..CDIR_PATH_OFFSET + MAX_PATH_LEN];
    let end = path.iter().position(|b| *b == 0)?;
    String::from_utf8(path[..end].to_vec())
        .ok()
        .filter(|path| path.starts_with('/'))
}

/// The identity of the program at `path` running `script` with `arguments` (argv without its
/// first element), and the command line shown when asking.
fn identity(path: &str, script: Option<Script>, arguments: &[String]) -> (String, String) {
    let command = |parts: &[String]| {
        std::iter::once(path.to_owned())
            .chain(parts.iter().map(|part| shown_argument(part)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match script {
        Some(Script::Found { before, script, .. }) if before.is_empty() => (
            format!("{}\t{}", without_versions(path), without_versions(&script)),
            command(&[script]),
        ),
        Some(Script::Found { before, script, .. }) => {
            let key = format!(
                "{}\t{}\t{}",
                without_versions(path),
                serde_json::to_string(&before).unwrap_or_default(),
                without_versions(&script)
            );
            let mut parts = before;
            parts.push(script);
            (key, command(&parts))
        }
        Some(Script::Unknown) => (
            format!(
                "{INLINE_KEY}\t{}\t{}",
                without_versions(path),
                command_hash(arguments)
            ),
            command(arguments),
        ),
        None => (without_versions(path), path.to_owned()),
    }
}

/// An argument as a shell would need it written.
fn shown_argument(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./=:@%+,".contains(c));
    if plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

/// SHA-256 of the arguments, each preceded by its length, in hex.
fn command_hash(arguments: &[String]) -> String {
    let mut data = Vec::new();
    for argument in arguments {
        let length = u64::try_from(argument.len()).unwrap_or(u64::MAX);
        data.extend_from_slice(&length.to_le_bytes());
        data.extend_from_slice(argument.as_bytes());
    }
    let mut digest = [0u8; CC_SHA256_DIGEST_LENGTH];
    let Ok(length) = u32::try_from(data.len()) else {
        return String::new();
    };
    // SAFETY: Passes `length` readable bytes and a buffer of CC_SHA256_DIGEST_LENGTH bytes.
    unsafe { CC_SHA256(data.as_ptr().cast(), length, digest.as_mut_ptr()) };
    digest
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Replaces path components that are whole version numbers (`2.1.3`, `v22.1.0`, `3.12.1_1`,
/// `1.2.0-beta.1`) with `*`, so updates that change versioned folders, or the file of a
/// versioned executable, keep the same identity. App bundles are never replaced.
fn without_versions(path: &str) -> String {
    path.split('/')
        .map(|part| if is_version(part) { "*" } else { part })
        .collect::<Vec<_>>()
        .join("/")
}

fn is_version(part: &str) -> bool {
    if part.to_ascii_lowercase().ends_with(".app") {
        return false;
    }
    let part = part.strip_prefix('v').unwrap_or(part);
    let (number, suffix) = match part.find(['-', '_', '+']) {
        Some(at) => (&part[..at], Some(&part[at + 1..])),
        None => (part, None),
    };
    let fields: Vec<&str> = number.split('.').collect();
    fields.len() >= 2
        && fields
            .iter()
            .all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
        && suffix.is_none_or(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
        })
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
        crate::defaults::store()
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
        None => {
            crate::defaults::store()
                .removeObjectForKey(&NSString::from_str(DEFAULTS_DEFAULT_SPACE));
        }
    }
}

pub(crate) fn set_default_space(id: &SpaceId) {
    if crate::profile::is_temporary() {
        TEMPORARY_DEFAULT_SPACE.with(|d| *d.borrow_mut() = Some(id.clone()));
        return;
    }
    // SAFETY: Stores an NSString, which is a valid property-list value.
    unsafe {
        crate::defaults::store().setObject_forKey(
            Some(&NSString::from_str(id.as_str())),
            &NSString::from_str(DEFAULTS_DEFAULT_SPACE),
        );
    }
}

pub(crate) fn approved() -> Vec<Approved> {
    if crate::profile::is_temporary() {
        return TEMPORARY.with(|t| t.borrow().clone());
    }
    let Some(json) = crate::defaults::store().stringForKey(&NSString::from_str(DEFAULTS_CLIENTS))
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
        crate::defaults::store().setObject_forKey(
            Some(&NSString::from_str(&json.to_string())),
            &NSString::from_str(DEFAULTS_CLIENTS),
        );
    }
}

/// Revokes a program's approval for a space and disconnects it there; the conversation is kept.
pub(crate) fn revoke(key: &str, space: &SpaceId) {
    let Some(list) = without_approval(approved(), key, space) else {
        return;
    };
    save(list);
    super::server::disconnect_client(key, space);
}

/// `list` without the approval of program `key` for `space`; None if it has none. Approvals of
/// the same program for other spaces, and of other programs, stay.
fn without_approval(mut list: Vec<Approved>, key: &str, space: &SpaceId) -> Option<Vec<Approved>> {
    let before = list.len();
    list.retain(|a| a.key != key || a.space != *space);
    (list.len() != before).then_some(list)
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
    let running = client.still_running();
    let resolved = crate::space::read_registry(|r| answer.still_stands(r, running));
    if resolved.is_none() {
        super::space_offer::show_changed(&client.name);
        return Err(Refusal::SpaceFailed);
    }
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
    NSApplication::sharedApplication(mtm).activate();
    crate::sheet::ask_now(mtm, &connect_confirmation(client, &space)).confirmed
}

/// A program asking to connect to `space`: its name, the command that runs it and the space.
/// Allowing takes a deliberate click; Esc denies.
fn connect_confirmation(client: &Client, space: &str) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Granting,
        tr!("agent-client-connect-title", name = client.name.as_str()),
        tr!("agent-client-allow"),
        tr!("agent-client-deny"),
    )
    .message(tr!(
        "agent-client-connect-message",
        path = client.path.as_str(),
        space = space
    ))
}

#[cfg(test)]
mod tests {

    fn approval(key: &str, space: &str) -> Approved {
        Approved {
            key: key.to_owned(),
            name: key.to_owned(),
            path: format!("/usr/bin/{key}"),
            space: SpaceId::new(space),
            session: format!("session-{key}-{space}"),
        }
    }

    /// The test process stands for the relay, its parent for the program.
    fn asking() -> super::Client {
        super::identify_relay(i32::try_from(std::process::id()).unwrap()).unwrap()
    }

    #[test]
    fn a_program_that_only_changed_what_it_shows_is_the_one_that_asked() {
        let mut client = asking();
        assert!(client.still_running());
        // What rewritten arguments change.
        client.key = "rewritten".into();
        client.path = "rewritten".into();
        client.name = "rewritten".into();
        assert!(client.still_running());
    }

    #[test]
    fn a_process_id_started_again_or_running_another_program_is_refused() {
        let asked = asking();
        let mut later = asked.clone();
        later.program.started.1 += 1;
        assert!(!later.still_running());
        let mut other = asked.clone();
        other.program.executable = "/bin/other".into();
        assert!(!other.still_running());
        let mut relay = asked;
        relay.relay.started.0 += 1;
        assert!(!relay.still_running());
    }

    #[test]
    fn a_program_or_relay_that_exited_is_refused() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let ran = super::process(i32::try_from(child.id()).unwrap()).unwrap();
        let mut program_gone = asking();
        program_gone.program = ran.clone();
        assert!(program_gone.still_running());
        let mut relay_gone = asking();
        relay_gone.relay = ran;
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!program_gone.still_running());
        assert!(!relay_gone.still_running());
    }

    #[test]
    fn connecting_names_the_program_its_command_and_the_space() {
        let client = super::Client {
            key: "k".into(),
            name: "Helper".into(),
            path: "/usr/local/bin/helper --serve".into(),
            relay: super::Process::default(),
            program: super::Process::default(),
        };
        let c = super::connect_confirmation(&client, "Work");
        assert_eq!(c.kind, crate::sheet::Kind::Granting);
        assert!(c.title.contains("Helper"), "{}", c.title);
        assert!(c.message.contains("/usr/local/bin/helper --serve") && c.message.contains("Work"));
    }

    #[test]
    fn revoking_removes_only_that_program_in_that_space() {
        let list = vec![
            approval("a", "work"),
            approval("a", "home"),
            approval("b", "work"),
        ];
        let left = without_approval(list, "a", &SpaceId::new("work")).expect("it was approved");
        let pairs: Vec<(&str, &str)> = left
            .iter()
            .map(|a| (a.key.as_str(), a.space.as_str()))
            .collect();
        assert_eq!(pairs, [("a", "home"), ("b", "work")]);
    }

    #[test]
    fn revoking_what_is_not_approved_changes_nothing() {
        let list = vec![approval("a", "home")];
        assert!(without_approval(list, "a", &SpaceId::new("work")).is_none());
    }
    use super::{
        Approved, Script, SpaceId, absolute, display_name, identity, interpreter, parse_hello,
        parse_procargs, script_of, without_approval, without_versions, working_folder,
    };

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

    fn read(name: &str, args: &[&str]) -> Script {
        script_of(interpreter(name).expect("interpreter"), &argv(args))
    }

    fn found(before: &[&str], script: &str) -> Script {
        Script::Found {
            before: argv(before),
            script: script.to_owned(),
            file: true,
        }
    }

    fn module(before: &[&str], script: &str) -> Script {
        Script::Found {
            before: argv(before),
            script: script.to_owned(),
            file: false,
        }
    }

    #[test]
    fn inline_code_is_never_a_script() {
        assert_eq!(
            read("node", &["node", "/a b/cli.js", "-e", "x"]),
            found(&[], "/a b/cli.js")
        );
        for args in [
            &["node", "--eval=1", "/approved/cli.js"][..],
            &["node", "-pe", "1", "/approved/cli.js"],
            &["python3", "-c", "1", "/approved/x.py"],
            &["python3", "-W", "/approved/x.py", "-c", "1"],
            &["deno", "eval", "1"],
            &["ruby"],
            &["perl", "-"],
            &["perl", "-wle", "print 1"],
            &["osascript", "-e", "beep"],
            &["php", "-r", "echo 1;"],
            &["node", "--"],
        ] {
            assert_eq!(read(args[0], args), Script::Unknown, "{args:?}");
        }
    }

    #[test]
    fn finds_the_script_after_options_values_and_subcommands() {
        assert_eq!(
            read("node", &["node", "--", "-x.js"]),
            found(&["--"], "-x.js")
        );
        assert_eq!(
            read("ruby", &["ruby", "-I/Users/me/lib", "tool.rb"]),
            found(&["-I/Users/me/lib"], "tool.rb")
        );
        assert_eq!(
            read(
                "node",
                &["node", "--require", "/approved/cli.js", "evil.js"]
            ),
            found(&["--require", "/approved/cli.js"], "evil.js")
        );
        assert_eq!(
            read(
                "node",
                &["node", "--require=/tmp/evil.js", "/approved/cli.js", "x"]
            ),
            found(&["--require=/tmp/evil.js"], "/approved/cli.js")
        );
        assert_eq!(
            read("node", &["node", "-r/tmp/evil.js", "/approved/cli.js"]),
            found(&["-r/tmp/evil.js"], "/approved/cli.js")
        );
        assert_eq!(
            read("deno", &["deno", "run", "-A", "/a/tool.ts", "run"]),
            found(&["run", "-A"], "/a/tool.ts")
        );
        assert_eq!(
            read("bun", &["bun", "run", "x.ts"]),
            found(&["run"], "x.ts")
        );
        assert_eq!(
            read("node", &["node", "inspect", "/a/x.js"]),
            found(&["inspect"], "/a/x.js")
        );
        assert_eq!(
            read(
                "deno",
                &["deno", "watch", "--require", "/tmp/h.cjs", "/a/x.ts"]
            ),
            found(&["watch", "--require", "/tmp/h.cjs"], "/a/x.ts")
        );
        assert_eq!(
            read("python3.12", &["python3", "-W", "ignore", "app.py", "-v"]),
            found(&["-W", "ignore"], "app.py")
        );
        assert_eq!(
            read("python3", &["python3", "-um", "pip", "install"]),
            module(&["-um"], "pip")
        );
        assert_eq!(
            read("java", &["java", "-Xmx1g", "-jar", "app.jar", "x"]),
            found(&["-Xmx1g", "-jar"], "app.jar")
        );
        assert_eq!(
            read("java", &["java", "-cp", "lib", "Main"]),
            found(&["-cp", "lib"], "Main")
        );
    }

    #[test]
    fn relative_scripts_are_made_absolute_when_the_file_is_there() {
        let folder = std::env::temp_dir().join(format!("noctis-clients-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join("app.py"), "").expect("file");
        let folder = folder.canonicalize().expect("canonical");
        let text = folder.to_str().expect("utf-8");
        let expected = folder.join("app.py").to_str().expect("utf-8").to_owned();
        assert_eq!(
            absolute(found(&["-u"], "app.py"), Some(text)),
            found(&["-u"], &expected)
        );
        assert_eq!(
            absolute(found(&[], "missing.py"), Some(text)),
            found(&[], "missing.py")
        );
        assert_eq!(absolute(found(&[], "app.py"), None), found(&[], "app.py"));
        assert_eq!(
            absolute(module(&["-m"], "app.py"), Some(text)),
            module(&["-m"], "app.py")
        );
        std::fs::remove_dir_all(&folder).expect("cleanup");
    }

    #[test]
    fn reads_the_working_folder_of_a_process() {
        let own = std::env::current_dir().expect("current dir");
        let read = working_folder(i32::try_from(std::process::id()).expect("pid"));
        assert_eq!(read.map(std::path::PathBuf::from), Some(own));
    }

    #[test]
    fn names_scripts_of_the_interpreters_own_app_by_the_script() {
        let python = interpreter("Python");
        let script = found(&[], "/Users/a/tool.py");
        assert_eq!(
            display_name(
                "/Library/Frameworks/Python.framework/Versions/3.12/Resources/Python.app/Contents/MacOS/Python",
                "Python",
                python,
                Some(&script)
            ),
            "tool"
        );
        assert_eq!(
            display_name(
                "/Applications/Editor.app/Contents/Resources/node",
                "node",
                interpreter("node"),
                Some(&script)
            ),
            "Editor"
        );
        assert_eq!(
            display_name("/usr/local/bin/claude", "claude", None, None),
            "claude"
        );
    }

    #[test]
    fn interpreters_match_any_case_and_versions() {
        let name = |file: &str| interpreter(file).map(|syntax| syntax.name);
        assert_eq!(name("Python"), Some("python"));
        assert_eq!(name("python3.12"), Some("python"));
        assert_eq!(name("Rscript"), Some("rscript"));
        assert_eq!(name("php"), Some("php"));
        assert_eq!(name("pythonw"), None);
        assert_eq!(name("claude"), None);
    }

    #[test]
    fn identities_hold_the_arguments_before_the_script() {
        let (plain, shown) = identity("/usr/bin/node", Some(found(&[], "/a/cli.js")), &[]);
        assert_eq!(plain, "/usr/bin/node\t/a/cli.js");
        assert_eq!(shown, "/usr/bin/node /a/cli.js");
        let (preloaded, shown) = identity(
            "/usr/bin/node",
            Some(found(&["--require=/tmp/x.js"], "/a/cli.js")),
            &[],
        );
        assert_ne!(preloaded, plain);
        assert_eq!(shown, "/usr/bin/node --require=/tmp/x.js /a/cli.js");
        let inline = |args: &[&str]| identity("/usr/bin/node", Some(Script::Unknown), &argv(args));
        assert_ne!(inline(&["-e", "a"]).0, inline(&["-e", "b"]).0);
        assert_ne!(inline(&["ab", "c"]).0, inline(&["a", "bc"]).0);
        assert_eq!(inline(&["-e", "a b"]).1, "/usr/bin/node -e 'a b'");
    }

    #[test]
    fn only_whole_version_numbers_are_replaced() {
        for (path, expected) in [
            (
                "/Users/a/.local/share/claude/versions/2.1.3",
                "/Users/a/.local/share/claude/versions/*",
            ),
            (
                "/opt/homebrew/Cellar/node/22.1.0_1/bin/node",
                "/opt/homebrew/Cellar/node/*/bin/node",
            ),
            (
                "/Users/a/.nvm/versions/node/v22.1.0/bin/node",
                "/Users/a/.nvm/versions/node/*/bin/node",
            ),
            ("/x/1.2.0-beta.1/a.js", "/x/*/a.js"),
            (
                "/Applications/1Password.app/Contents/MacOS/1Password",
                "/Applications/1Password.app/Contents/MacOS/1Password",
            ),
            (
                "/Applications/2.0.app/Contents/MacOS/x",
                "/Applications/2.0.app/Contents/MacOS/x",
            ),
            ("/x/1.foo/2.bar", "/x/1.foo/2.bar"),
            ("/x/3/a.js", "/x/3/a.js"),
        ] {
            assert_eq!(without_versions(path), expected);
        }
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
