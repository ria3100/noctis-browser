// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Registers Noctis as an MCP server in external agents' configs. Only the relay (`noctis-agent`) path is
//! written, never a token; each client is approved by the user on first connect (`clients.rs`).

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Map, Value, json};

const SERVER_NAME: &str = "noctis";

const CODEX_TABLE: &str = "[mcp_servers.noctis]";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Client {
    ClaudeCode,
    ClaudeDesktop,
    Codex,
    Cursor,
    Gemini,
    OpenCode,
}

impl Client {
    pub(crate) const ALL: [Client; 6] = [
        Client::ClaudeCode,
        Client::ClaudeDesktop,
        Client::Codex,
        Client::Cursor,
        Client::Gemini,
        Client::OpenCode,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Client::ClaudeCode => "Claude Code",
            Client::ClaudeDesktop => "Claude Desktop",
            Client::Codex => "Codex",
            Client::Cursor => "Cursor",
            Client::Gemini => "Gemini CLI",
            Client::OpenCode => "OpenCode",
        }
    }

    /// Config file path relative to the home directory.
    fn file(self) -> &'static str {
        match self {
            Client::ClaudeCode => ".claude.json",
            Client::ClaudeDesktop => {
                "Library/Application Support/Claude/claude_desktop_config.json"
            }
            Client::Codex => ".codex/config.toml",
            Client::Cursor => ".cursor/mcp.json",
            Client::Gemini => ".gemini/settings.json",
            // OpenCode also reads opencode.jsonc; that one is used when it is the only file.
            Client::OpenCode
                if home_file(OPENCODE_JSONC).is_some_and(|p| p.exists())
                    && !home_file(OPENCODE_JSON).is_some_and(|p| p.exists()) =>
            {
                OPENCODE_JSONC
            }
            Client::OpenCode => OPENCODE_JSON,
        }
    }

    pub(crate) fn location(self) -> String {
        format!("~/{}", self.file())
    }

    /// The config file Noctis is registered in.
    pub(crate) fn path(self) -> Option<PathBuf> {
        home_file(self.file())
    }

    /// What registering adds, as the user would add it by hand: the command to run for Claude
    /// Code, otherwise the part of the config file.
    pub(crate) fn snippet(self, bridge: &str) -> String {
        match self {
            Client::ClaudeCode => format!(
                "claude mcp add --scope user {SERVER_NAME} -- {}",
                shell_quote(bridge)
            ),
            Client::Codex => codex_with("", Some(bridge)),
            Client::ClaudeDesktop | Client::Cursor | Client::Gemini | Client::OpenCode => {
                let mut config = Map::new();
                self.insert(&mut config, bridge);
                let mut text =
                    serde_json::to_string_pretty(&Value::Object(config)).unwrap_or_default();
                text.push('\n');
                text
            }
        }
    }

    /// Adds the Noctis server to a JSON config; `None` if the config has an unexpected shape.
    fn insert(self, config: &mut Map<String, Value>, bridge: &str) -> Option<()> {
        let (servers, entry) = if self == Client::OpenCode {
            let servers = object_entry(object_entry(config, "mcp")?, "servers")?;
            (servers, json!({ "type": "local", "command": [bridge] }))
        } else {
            (
                object_entry(config, "mcpServers")?,
                json!({ "command": bridge }),
            )
        };
        servers.insert(SERVER_NAME.to_owned(), entry);
        Some(())
    }

    fn remove(self, config: &mut Map<String, Value>) -> Option<()> {
        let servers = if self == Client::OpenCode {
            object_entry(object_entry(config, "mcp")?, "servers")?
        } else {
            object_entry(config, "mcpServers")?
        };
        servers.remove(SERVER_NAME);
        Some(())
    }
}

const OPENCODE_JSON: &str = ".config/opencode/opencode.json";
const OPENCODE_JSONC: &str = ".config/opencode/opencode.jsonc";

fn home_file(file: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join(file))
}

/// The object under `key`, created if missing; `None` if it is not an object.
fn object_entry<'a>(
    map: &'a mut Map<String, Value>,
    key: &str,
) -> Option<&'a mut Map<String, Value>> {
    map.entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
}

/// Quotes `text` for a POSIX shell when it contains anything but safe characters.
fn shell_quote(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-+".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

pub(crate) fn registered(client: Client) -> Option<String> {
    let text = std::fs::read_to_string(client.path()?).ok()?;
    if client == Client::Codex {
        let range = codex_table(&text)?;
        return text[range].lines().find_map(|line| {
            let value = line.trim().strip_prefix("command")?.trim_start();
            serde_json::from_str::<String>(value.strip_prefix('=')?.trim()).ok()
        });
    }
    let config: Value = serde_json::from_str(&text).ok()?;
    if client == Client::OpenCode {
        // Also reads the older layout without `servers`.
        let mcp = config.get("mcp")?;
        let server = mcp
            .get("servers")
            .and_then(|s| s.get(SERVER_NAME))
            .or_else(|| mcp.get(SERVER_NAME))?;
        return server.get("command")?.get(0)?.as_str().map(str::to_owned);
    }
    config
        .get("mcpServers")?
        .get(SERVER_NAME)?
        .get("command")?
        .as_str()
        .map(str::to_owned)
}

/// Registers Noctis with `client`. A test build changes nothing and fails, whichever screen
/// asked.
pub(crate) fn register(client: Client) -> Result<(), String> {
    unless_test_build(crate::profile::is_test_build(), || register_now(client))
}

/// Removes Noctis from `client`; a test build changes nothing and fails.
pub(crate) fn unregister(client: Client) -> Result<(), String> {
    unless_test_build(crate::profile::is_test_build(), || unregister_now(client))
}

/// Runs `change` unless this is a test build, which fails before touching any file or running
/// `claude`.
fn unless_test_build(
    test_build: bool,
    change: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if test_build {
        return Err(tr!("agent-clients-test-build"));
    }
    change()
}

fn register_now(client: Client) -> Result<(), String> {
    let bridge = super::process::bridge_path().ok_or_else(|| tr!("agent-client-bridge-missing"))?;
    match client {
        Client::ClaudeCode => {
            // `add` fails if an entry exists, so remove it first (may not exist).
            let _ = claude(&["mcp", "remove", "--scope", "user", SERVER_NAME]);
            claude(&["mcp", "add", "--scope", "user", SERVER_NAME, "--", &bridge])
        }
        Client::Codex => edit_text(client, |text| Some(codex_with(text, Some(&bridge)))),
        Client::ClaudeDesktop | Client::Cursor | Client::Gemini | Client::OpenCode => {
            edit_json(client, |config| client.insert(config, &bridge))
        }
    }
}

fn unregister_now(client: Client) -> Result<(), String> {
    match client {
        Client::ClaudeCode => claude(&["mcp", "remove", "--scope", "user", SERVER_NAME]),
        Client::Codex => edit_text(client, |text| Some(codex_with(text, None))),
        Client::ClaudeDesktop | Client::Cursor | Client::Gemini | Client::OpenCode => {
            edit_json(client, |config| client.remove(config))
        }
    }
}

/// Runs `claude`, looked up via the login shell's PATH.
fn claude(args: &[&str]) -> Result<(), String> {
    let mut command = Command::new("claude");
    command.args(args);
    if let Some(path) = super::process::login_path() {
        command.env("PATH", path);
    }
    let output = command
        .output()
        .map_err(|_| tr!("agent-client-claude-missing"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Reads, edits and saves the config file, starting from empty if it does not exist.
/// Writes go through a temp file in the same folder so a failure never corrupts the original.
/// A symbolic link is followed so the file it points to is edited, and the file's permissions
/// are kept.
fn edit_text(client: Client, change: impl FnOnce(&str) -> Option<String>) -> Result<(), String> {
    let path = client
        .path()
        .ok_or_else(|| tr!("agent-client-home-missing"))?;
    edit_file(path, &client.location(), change)
}

/// [`edit_text`] on the file at `path`, named `location` in messages.
fn edit_file(
    path: std::path::PathBuf,
    location: &str,
    change: impl FnOnce(&str) -> Option<String>,
) -> Result<(), String> {
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let before = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    let after = change(&before).ok_or_else(|| tr!("agent-client-unreadable", file = location))?;
    if after == before {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temporary = path.with_extension("noctis-tmp");
    let permissions = std::fs::metadata(&path).ok().map(|m| m.permissions());
    std::fs::write(&temporary, after)
        .and_then(|()| match permissions {
            Some(permissions) => std::fs::set_permissions(&temporary, permissions),
            None => Ok(()),
        })
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(|error| {
            let _ = std::fs::remove_file(&temporary);
            error.to_string()
        })
}

/// `change` edits the whole config object and returns `None` if its shape is unexpected.
fn edit_json(
    client: Client,
    change: impl FnOnce(&mut Map<String, Value>) -> Option<()>,
) -> Result<(), String> {
    edit_text(client, |text| {
        let mut config = if text.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str::<Value>(text).ok()?
        };
        change(config.as_object_mut()?)?;
        let mut text = serde_json::to_string_pretty(&config).ok()?;
        text.push('\n');
        Some(text)
    })
}

/// Byte range of the Noctis table in the Codex config, from its header to the next table header.
fn codex_table(text: &str) -> Option<std::ops::Range<usize>> {
    let mut offset = 0;
    let mut start = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if let Some(begin) = start {
            if trimmed.starts_with('[') {
                return Some(begin..offset);
            }
        } else if trimmed == CODEX_TABLE || trimmed.starts_with("[mcp_servers.noctis.") {
            start = Some(offset);
        }
        offset += line.len();
    }
    start.map(|begin| begin..text.len())
}

/// Replaces the Noctis table in the Codex config with one running `bridge`, or removes it if `None`.
fn codex_with(text: &str, bridge: Option<&str>) -> String {
    let table = bridge.map(|bridge| {
        format!(
            "{CODEX_TABLE}\ncommand = {}\n",
            serde_json::to_string(bridge).unwrap_or_default()
        )
    });
    // Also removes child tables such as [mcp_servers.noctis.env].
    let mut rest = text.to_owned();
    while let Some(range) = codex_table(&rest) {
        rest.replace_range(range, "");
    }
    let Some(table) = table else {
        let kept = rest.trim_end();
        return if kept.is_empty() {
            String::new()
        } else {
            format!("{kept}\n")
        };
    };
    if rest.trim().is_empty() {
        return table;
    }
    let separator = if rest.ends_with("\n\n") {
        ""
    } else if rest.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{rest}{separator}{table}")
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_test_build_neither_registers_nor_unregisters() {
        let mut ran = false;
        assert!(
            unless_test_build(true, || {
                ran = true;
                Ok(())
            })
            .is_err()
        );
        assert!(!ran);
        assert_eq!(unless_test_build(false, || Ok(())), Ok(()));
    }

    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "noctis-test-client-config-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn editing_follows_links_and_keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("link");
        let target = dir.join("real.json");
        std::fs::write(&target, "{}").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("config.json");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        edit_file(link.clone(), "config.json", |_| {
            Some("{\"a\":1}".to_owned())
        })
        .unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"a\":1}");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_file_is_left_alone() {
        let dir = scratch("unreadable");
        let path = dir.join("config.json");
        std::fs::write(&path, "{ // comment").unwrap();
        assert!(edit_file(path.clone(), "config.json", |_| None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ // comment");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "a temporary file was left"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_is_created() {
        let dir = scratch("missing");
        let path = dir.join("sub/config.json");
        edit_file(path.clone(), "config.json", |before| {
            assert_eq!(before, "");
            Some("x".to_owned())
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn codex_adds_and_replaces_table() {
        let before = "model = \"o3\"\n\n[mcp_servers.other]\ncommand = \"x\"\n";
        let added = codex_with(before, Some("/a/noctis-agent"));
        assert_eq!(
            added,
            "model = \"o3\"\n\n[mcp_servers.other]\ncommand = \"x\"\n\n[mcp_servers.noctis]\ncommand = \"/a/noctis-agent\"\n"
        );
        let replaced = codex_with(&added, Some("/b/noctis-agent"));
        assert!(replaced.contains("command = \"/b/noctis-agent\""));
        assert!(!replaced.contains("/a/noctis-agent"));
        assert_eq!(codex_with(&added, None), before);
    }

    #[test]
    fn codex_removes_child_tables() {
        let text = "[mcp_servers.noctis]\ncommand = \"a\"\n[mcp_servers.noctis.env]\nX = \"1\"\n[other]\ny = 1\n";
        assert_eq!(codex_with(text, None), "[other]\ny = 1\n");
    }

    #[test]
    fn snippets_match_each_format() {
        let bridge = "/Applications/Noctis.app/Contents/MacOS/noctis-agent";
        let open_code: Value = serde_json::from_str(&Client::OpenCode.snippet(bridge)).unwrap();
        assert_eq!(open_code["mcp"]["servers"]["noctis"]["command"][0], bridge);
        assert_eq!(open_code["mcp"]["servers"]["noctis"]["type"], "local");
        let desktop: Value = serde_json::from_str(&Client::ClaudeDesktop.snippet(bridge)).unwrap();
        assert_eq!(desktop["mcpServers"]["noctis"]["command"], bridge);
        assert_eq!(
            Client::ClaudeCode.snippet("/a b/noctis-agent"),
            "claude mcp add --scope user noctis -- '/a b/noctis-agent'"
        );
    }
}
