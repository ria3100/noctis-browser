// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Registers noctis as an MCP server in external agents' configs. Only the relay (`noctis-agent`) path is
//! written, never a token; each client is approved by the user on first connect (`clients.rs`).

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Map, Value, json};

const SERVER_NAME: &str = "noctis";

const CODEX_TABLE: &str = "[mcp_servers.noctis]";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Client {
    ClaudeCode,
    Codex,
    Cursor,
    Gemini,
}

impl Client {
    pub(crate) const ALL: [Client; 4] = [
        Client::ClaudeCode,
        Client::Codex,
        Client::Cursor,
        Client::Gemini,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Client::ClaudeCode => "Claude Code",
            Client::Codex => "Codex",
            Client::Cursor => "Cursor",
            Client::Gemini => "Gemini CLI",
        }
    }

    /// Config file path relative to the home directory.
    fn file(self) -> &'static str {
        match self {
            Client::ClaudeCode => ".claude.json",
            Client::Codex => ".codex/config.toml",
            Client::Cursor => ".cursor/mcp.json",
            Client::Gemini => ".gemini/settings.json",
        }
    }

    pub(crate) fn location(self) -> String {
        format!("~/{}", self.file())
    }

    fn path(self) -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("HOME")?).join(self.file()))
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
    config
        .get("mcpServers")?
        .get(SERVER_NAME)?
        .get("command")?
        .as_str()
        .map(str::to_owned)
}

pub(crate) fn register(client: Client) -> Result<(), String> {
    let bridge = super::process::bridge_path().ok_or_else(|| tr!("agent-client-bridge-missing"))?;
    match client {
        Client::ClaudeCode => {
            // `add` fails if an entry exists, so remove it first (may not exist).
            let _ = claude(&["mcp", "remove", "--scope", "user", SERVER_NAME]);
            claude(&["mcp", "add", "--scope", "user", SERVER_NAME, "--", &bridge])
        }
        Client::Codex => edit_text(client, |text| Some(codex_with(text, Some(&bridge)))),
        Client::Cursor | Client::Gemini => edit_json(client, |servers| {
            servers.insert(SERVER_NAME.to_owned(), json!({ "command": bridge }));
        }),
    }
}

pub(crate) fn unregister(client: Client) -> Result<(), String> {
    match client {
        Client::ClaudeCode => claude(&["mcp", "remove", "--scope", "user", SERVER_NAME]),
        Client::Codex => edit_text(client, |text| Some(codex_with(text, None))),
        Client::Cursor | Client::Gemini => edit_json(client, |servers| {
            servers.remove(SERVER_NAME);
        }),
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
fn edit_text(client: Client, change: impl FnOnce(&str) -> Option<String>) -> Result<(), String> {
    let path = client
        .path()
        .ok_or_else(|| tr!("agent-client-home-missing"))?;
    let before = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    let after =
        change(&before).ok_or_else(|| tr!("agent-client-unreadable", file = client.location()))?;
    if after == before {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let temporary = path.with_extension("noctis-tmp");
    std::fs::write(&temporary, after)
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(|error| {
            let _ = std::fs::remove_file(&temporary);
            error.to_string()
        })
}

fn edit_json(client: Client, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    edit_text(client, |text| {
        let mut config = if text.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str::<Value>(text).ok()?
        };
        let servers = config
            .as_object_mut()?
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()?;
        change(servers);
        let mut text = serde_json::to_string_pretty(&config).ok()?;
        text.push('\n');
        Some(text)
    })
}

/// Byte range of the noctis table in the Codex config, from its header to the next table header.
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

/// Replaces the noctis table in the Codex config with one running `bridge`, or removes it if `None`.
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
    use super::*;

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
}
