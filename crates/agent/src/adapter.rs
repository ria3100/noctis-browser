// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Adapters that hide per-agent differences behind ACP-style concepts. The app owns the process and
//! I/O; adapters only build outgoing lines and turn incoming lines into [`AgentEvent`]s, so they are testable.

pub mod acp;
pub mod claude;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    ClaudeCode,
    Agy,
    /// An agent running outside Noctis that registered `noctis-agent` as an MCP server.
    /// Noctis does not spawn it; it only waits for a connection.
    External,
}

impl AgentKind {
    pub const ALL: [AgentKind; 2] = [AgentKind::ClaudeCode, AgentKind::Agy];

    /// Product name; empty for `External`, which the UI names itself.
    pub fn title(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Agy => "Antigravity",
            Self::External => "",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Agy => "agy",
            Self::External => "external",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .chain([Self::External])
            .find(|kind| kind.key() == key)
    }

    pub fn program(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Agy => "agy",
            Self::External => "",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub id: &'static str,
    pub title: &'static str,
}

const fn choice(id: &'static str, title: &'static str) -> Choice {
    Choice { id, title }
}

/// `--model` aliases, which always resolve to the latest version.
const CLAUDE_MODELS: &[Choice] = &[
    choice("opus", "Opus"),
    choice("sonnet", "Sonnet"),
    choice("haiku", "Haiku"),
];

/// Values of the ACP config option `model`.
const AGY_MODELS: &[Choice] = &[
    choice("gemini-4-neon", "Gemini 4 Neon"),
    choice("gemini-4-carbon", "Gemini 4 Carbon"),
    choice("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
    choice("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    choice("claude-opus-5-5", "Claude Opus 5.5"),
];

/// Claude Code `--effort` / agy `thought_level` values; the UI names them.
const EFFORTS: &[&str] = &["low", "medium", "high"];

impl AgentKind {
    pub fn models(self) -> &'static [Choice] {
        match self {
            Self::ClaudeCode => CLAUDE_MODELS,
            Self::Agy => AGY_MODELS,
            Self::External => &[],
        }
    }

    pub fn efforts(self) -> &'static [&'static str] {
        match self {
            Self::External => &[],
            Self::ClaudeCode | Self::Agy => EFFORTS,
        }
    }

    /// Whether browser actions can be delegated to a Haiku subagent (Claude Code only).
    pub fn can_delegate(self) -> bool {
        self == Self::ClaudeCode
    }
}

/// Per-session model and effort; `None` means the agent's default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelSettings {
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Delegate browser actions to a Haiku subagent; the conversation keeps the chosen model.
    pub delegate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEvent {
    /// Conversation ID, used to resume on the next launch.
    Ready {
        conversation: String,
    },
    Text(String),
    /// A tool call started or changed state. `tool` is the bare name (e.g. `click`) for Noctis tools.
    Tool {
        id: String,
        tool: String,
        status: ToolStatus,
    },
    /// A non-noctis tool was requested and refused.
    Denied {
        tool: String,
    },
    /// End of one reply; `error` is set on failure.
    TurnEnd {
        error: Option<String>,
    },
    Error(String),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub events: Vec<AgentEvent>,
    /// Lines to send back to the agent (e.g. answers to permission requests).
    pub replies: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Bridge {
    pub program: String,
    pub env: Vec<(String, String)>,
}

pub fn uuid_v4(mut bytes: [u8; 16]) -> String {
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().fold(String::with_capacity(32), |mut hex, b| {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
        hex
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_has_version_and_variant() {
        let id = uuid_v4([0xff; 16]);
        assert_eq!(id, "ffffffff-ffff-4fff-bfff-ffffffffffff", "uuid");
    }

    #[test]
    fn kind_keys_round_trip() {
        for kind in AgentKind::ALL {
            assert_eq!(AgentKind::from_key(kind.key()), Some(kind), "{kind:?}");
        }
    }
}
