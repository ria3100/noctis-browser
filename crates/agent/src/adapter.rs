// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェントごとの違いを吸収するアダプタ。
//!
//! 中の取り決めは ACP（Agent Client Protocol）に合わせる: セッション、プロンプト、逐次届く返答、
//! ツールの呼び出しとその状態。プロセスの起動と入出力はアプリ側が行い、ここでは
//! 「送る行を作る」「届いた行を [`AgentEvent`] に直す」だけを行う（テストできるように）。
//!
//! - [`claude::ClaudeAdapter`]: Claude Code の `-p --input-format stream-json --output-format stream-json`
//! - [`acp::AcpAdapter`]: ACP を話すエージェント（agy の `agy acp`。Gemini CLI もいずれここで扱う）

pub mod acp;
pub mod claude;

/// エージェントの種類
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentKind {
    ClaudeCode,
    Agy,
    /// noctis の外で動くエージェント（ユーザーが MCP のサーバーとして `noctis-agent` を登録したもの）。
    /// noctis はプロセスを起動せず、接続を待つだけ
    External,
}

impl AgentKind {
    /// noctis が起動するエージェント（新しいチャットで選べるもの）
    pub const ALL: [AgentKind; 2] = [AgentKind::ClaudeCode, AgentKind::Agy];

    /// 画面に出す名前
    pub fn title(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Agy => "Antigravity",
            Self::External => "外部のエージェント",
        }
    }

    /// 保存に使う名前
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

    /// 実行ファイルの名前
    pub fn program(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::Agy => "agy",
            Self::External => "",
        }
    }
}

/// 選べるモデルや思考の深さの 1 つ（`id` はエージェントに渡す値、`title` は画面に出す名前）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub id: &'static str,
    pub title: &'static str,
}

const fn choice(id: &'static str, title: &'static str) -> Choice {
    Choice { id, title }
}

/// Claude Code のモデル（`--model` の別名。いつも最新の版になる）
const CLAUDE_MODELS: &[Choice] = &[
    choice("opus", "Opus"),
    choice("sonnet", "Sonnet"),
    choice("haiku", "Haiku"),
];

/// agy のモデル（ACP の設定 `model` の値）
const AGY_MODELS: &[Choice] = &[
    choice("gemini-4-neon", "Gemini 4 Neon"),
    choice("gemini-4-carbon", "Gemini 4 Carbon"),
    choice("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
    choice("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    choice("claude-opus-5-5", "Claude Opus 5.5"),
];

/// 思考の深さ（Claude Code の `--effort`、agy の設定 `thought_level`）
const EFFORTS: &[Choice] = &[
    choice("low", "低"),
    choice("medium", "中"),
    choice("high", "高"),
];

impl AgentKind {
    /// 選べるモデル
    pub fn models(self) -> &'static [Choice] {
        match self {
            Self::ClaudeCode => CLAUDE_MODELS,
            Self::Agy => AGY_MODELS,
            Self::External => &[],
        }
    }

    /// 選べる思考の深さ
    pub fn efforts(self) -> &'static [Choice] {
        match self {
            Self::External => &[],
            Self::ClaudeCode | Self::Agy => EFFORTS,
        }
    }

    /// ブラウザの操作を Haiku のサブエージェントに任せられるか（Claude Code だけ）
    pub fn can_delegate(self) -> bool {
        self == Self::ClaudeCode
    }
}

/// セッションごとに選んだモデルと思考の深さ（None はエージェントの既定）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelSettings {
    pub model: Option<String>,
    pub effort: Option<String>,
    /// ブラウザの操作を Haiku のサブエージェントに任せる（Claude Code だけ。会話は選んだモデルのまま）
    pub delegate: bool,
}

/// ツールの呼び出しの状態
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Running,
    Done,
    Failed,
}

/// エージェントから届いたことを、エージェントの種類によらない形にしたもの
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEvent {
    /// 会話の ID が決まった（次に起動するときの再開に使う）
    Ready { conversation: String },
    /// 返答の文字（少しずつ届く）
    Text(String),
    /// ツールの呼び出しが始まった、または状態が変わった。`tool` は noctis のツールなら `click` などの名前
    Tool {
        id: String,
        tool: String,
        status: ToolStatus,
    },
    /// noctis のツール以外を使おうとしたので拒否した
    Denied { tool: String },
    /// 1 回の返答が終わった（`error` は失敗したときの理由）
    TurnEnd { error: Option<String> },
    /// 返答とは別のエラー
    Error(String),
}

/// 届いた 1 行を処理した結果
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub events: Vec<AgentEvent>,
    /// エージェントに送り返す行（許可の依頼への返事など）
    pub replies: Vec<String>,
}

/// 中継（`noctis-agent`）の起動のしかた
#[derive(Debug, Clone)]
pub struct Bridge {
    /// 中継の実行ファイルのパス
    pub program: String,
    /// 中継に渡す環境変数
    pub env: Vec<(String, String)>,
}

/// UUID（版 4）の文字列にする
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
