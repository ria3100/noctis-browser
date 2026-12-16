// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Claude Code のアダプタ（`claude -p` の stream-json）。
//!
//! - 組み込みのツールはすべて外し（`--tools ""`）、MCP は noctis だけにする（`--strict-mcp-config`）
//! - noctis のツールは許可済みにする（確認の方針は noctis 側で守る）。それ以外の許可の依頼は自動で拒否する
//! - 設定ファイル（フックやプラグイン）は読まない（`--setting-sources ""`）
//! - 1 つのプロセスを会話の間ずっと使い、標準入力に 1 行ずつユーザーの発言を書く

use std::collections::HashMap;

use serde_json::{Value, json};

use super::{AgentEvent, Bridge, ModelSettings, Output, ToolStatus};
use crate::mcp::SERVER_NAME;

/// noctis のツールの名前の前に付く文字列
const TOOL_PREFIX: &str = "mcp__noctis__";

/// Claude Code の 1 つの会話
#[derive(Debug, Default)]
pub struct ClaudeAdapter {
    /// ツールの呼び出しの ID と名前
    tools: HashMap<String, String>,
    ready: bool,
    next_request: u64,
}

impl ClaudeAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    /// 起動の引数。`conversation` は会話の ID、`resume` なら続きから始める
    pub fn arguments(
        mcp_config: &str,
        conversation: &str,
        resume: bool,
        settings: &ModelSettings,
    ) -> Vec<String> {
        let mut args: Vec<String> = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--mcp-config",
            mcp_config,
            "--strict-mcp-config",
            "--tools",
            "",
            "--allowed-tools",
            "mcp__noctis",
            "--permission-prompts",
            "none",
            "--setting-sources",
            "",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        args.push(if resume { "--resume" } else { "--session-id" }.to_owned());
        args.push(conversation.to_owned());
        if let Some(model) = &settings.model {
            args.extend(["--model".to_owned(), model.clone()]);
        }
        if let Some(effort) = &settings.effort {
            args.extend(["--effort".to_owned(), effort.clone()]);
        }
        args
    }

    /// `--mcp-config` に渡す JSON
    pub fn mcp_config(bridge: &Bridge) -> String {
        let env: serde_json::Map<String, Value> = bridge
            .env
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect();
        json!({
            "mcpServers": {
                SERVER_NAME: { "type": "stdio", "command": bridge.program, "args": [], "env": env }
            }
        })
        .to_string()
    }

    /// ユーザーの発言を送る行
    pub fn prompt(&mut self, text: &str) -> Vec<String> {
        vec![json!({ "type": "user", "message": { "role": "user", "content": text } }).to_string()]
    }

    /// 返答を止める行
    pub fn cancel(&mut self) -> Vec<String> {
        self.next_request += 1;
        vec![
            json!({
                "type": "control_request",
                "request_id": format!("noctis-{}", self.next_request),
                "request": { "subtype": "interrupt" },
            })
            .to_string(),
        ]
    }

    /// 届いた 1 行を処理する
    pub fn handle(&mut self, line: &str) -> Output {
        let mut output = Output::default();
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return output;
        };
        match message["type"].as_str().unwrap_or_default() {
            "system" if message["subtype"] == "init" && !self.ready => {
                self.ready = true;
                if let Some(id) = message["session_id"].as_str() {
                    output.events.push(AgentEvent::Ready {
                        conversation: id.to_owned(),
                    });
                }
            }
            "stream_event" => {
                let event = &message["event"];
                // サブエージェントの中の返答は出さない
                if message["parent_tool_use_id"].is_null()
                    && event["type"] == "content_block_delta"
                    && event["delta"]["type"] == "text_delta"
                    && let Some(text) = event["delta"]["text"].as_str()
                {
                    output.events.push(AgentEvent::Text(text.to_owned()));
                }
            }
            "assistant" => {
                for block in message["message"]["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if block["type"] == "tool_use"
                        && let (Some(id), Some(name)) =
                            (block["id"].as_str(), block["name"].as_str())
                    {
                        let tool = short_name(name);
                        self.tools.insert(id.to_owned(), tool.clone());
                        output.events.push(AgentEvent::Tool {
                            id: id.to_owned(),
                            tool,
                            status: ToolStatus::Running,
                        });
                    }
                }
            }
            "user" => {
                for block in message["message"]["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if block["type"] == "tool_result"
                        && let Some(id) = block["tool_use_id"].as_str()
                    {
                        let tool = self.tools.get(id).cloned().unwrap_or_default();
                        let failed = block["is_error"] == true;
                        output.events.push(AgentEvent::Tool {
                            id: id.to_owned(),
                            tool,
                            status: if failed {
                                ToolStatus::Failed
                            } else {
                                ToolStatus::Done
                            },
                        });
                    }
                }
            }
            "result" => {
                let error =
                    (message["is_error"] == true || message["subtype"] != "success").then(|| {
                        message["result"]
                            .as_str()
                            .or_else(|| message["subtype"].as_str())
                            .unwrap_or("error")
                            .to_owned()
                    });
                for denial in message["permission_denials"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if let Some(tool) = denial["tool_name"].as_str() {
                        output.events.push(AgentEvent::Denied {
                            tool: tool.to_owned(),
                        });
                    }
                }
                output.events.push(AgentEvent::TurnEnd { error });
            }
            _ => {}
        }
        output
    }
}

/// `mcp__noctis__click` を `click` にする（noctis のツールでなければそのまま）
fn short_name(name: &str) -> String {
    name.strip_prefix(TOOL_PREFIX).unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_disable_builtin_tools_and_choose_resume() {
        let args = ClaudeAdapter::arguments("{}", "abc", false, &ModelSettings::default());
        let tools = args.iter().position(|a| a == "--tools").expect("--tools");
        assert_eq!(args[tools + 1], "", "no builtin tools");
        assert!(
            args.contains(&"--strict-mcp-config".to_owned()),
            "strict mcp"
        );
        assert_eq!(
            &args[args.len() - 2..],
            ["--session-id", "abc"],
            "new conversation"
        );
        let args = ClaudeAdapter::arguments("{}", "abc", true, &ModelSettings::default());
        assert_eq!(&args[args.len() - 2..], ["--resume", "abc"], "resume");
    }

    #[test]
    fn arguments_choose_model_and_effort() {
        let settings = ModelSettings {
            model: Some("haiku".into()),
            effort: Some("low".into()),
        };
        let args = ClaudeAdapter::arguments("{}", "abc", true, &settings);
        assert_eq!(
            &args[args.len() - 4..],
            ["--model", "haiku", "--effort", "low"],
            "model and effort"
        );
    }

    #[test]
    fn mcp_config_points_at_bridge() {
        let bridge = Bridge {
            program: "/x/noctis-agent".into(),
            env: vec![("NOCTIS_AGENT_TOKEN".into(), "t".into())],
        };
        let config: Value =
            serde_json::from_str(&ClaudeAdapter::mcp_config(&bridge)).expect("json");
        assert_eq!(
            config["mcpServers"]["noctis"]["command"], "/x/noctis-agent",
            "{config}"
        );
        assert_eq!(
            config["mcpServers"]["noctis"]["env"]["NOCTIS_AGENT_TOKEN"], "t",
            "{config}"
        );
    }

    #[test]
    fn stream_becomes_events() {
        let mut adapter = ClaudeAdapter::new();
        let lines = [
            r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"u1","name":"mcp__noctis__list_tabs","input":{}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"u1","content":[]}]}}"#,
            r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hi"}]}}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"result":"Hi"}"#,
        ];
        let events: Vec<AgentEvent> = lines
            .iter()
            .flat_map(|l| adapter.handle(l).events)
            .collect();
        assert_eq!(
            events,
            vec![
                AgentEvent::Ready {
                    conversation: "s1".into()
                },
                AgentEvent::Tool {
                    id: "u1".into(),
                    tool: "list_tabs".into(),
                    status: ToolStatus::Running
                },
                AgentEvent::Tool {
                    id: "u1".into(),
                    tool: "list_tabs".into(),
                    status: ToolStatus::Done
                },
                AgentEvent::Text("Hi".into()),
                AgentEvent::TurnEnd { error: None },
            ],
            "events",
        );
    }

    #[test]
    fn failed_result_reports_error() {
        let mut adapter = ClaudeAdapter::new();
        let output = adapter
            .handle(r#"{"type":"result","subtype":"error_during_execution","is_error":true}"#);
        assert_eq!(
            output.events,
            vec![AgentEvent::TurnEnd {
                error: Some("error_during_execution".into())
            }],
            "error",
        );
    }
}
