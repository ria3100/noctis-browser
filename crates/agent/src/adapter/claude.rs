// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Claude Code adapter (`claude -p` with stream-json).
//!
//! - Built-in tools are disabled (`--tools ""`) and Noctis is the only MCP server (`--strict-mcp-config`).
//! - Noctis tools are pre-approved (Noctis enforces confirmation itself); other permission requests are denied.
//! - No settings files, hooks or plugins are loaded (`--setting-sources ""`).
//! - One process lives for the whole conversation; each user message is one line on stdin.
//! - In delegate mode, only the Task tool is added and a Haiku subagent `browser` operates the browser.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::{AgentEvent, Bridge, ModelSettings, Output, ToolStatus};
use crate::instructions::Instructions;
use crate::mcp::SERVER_NAME;

const TOOL_PREFIX: &str = "mcp__noctis__";

const BROWSER_AGENT: &str = "browser";

const BROWSER_AGENT_MODEL: &str = "haiku";

/// The parent agent reads this to decide whether to delegate.
const BROWSER_AGENT_DESCRIPTION: &str = "Operates the Noctis web browser with the Noctis tools: \
navigates, clicks, types, fills forms, and reads pages. Give it a concrete, self-contained task \
(which tab, what to do, what to report back).";

const BROWSER_AGENT_PROMPT: &str = "You operate the Noctis web browser with the Noctis tools to \
carry out the task you are given. Work quickly: do not narrate between steps. When done, report \
concisely what you did, the outcome, and any page content the task asked for. If something blocks \
you (a login, a denied action, an unexpected page), stop and report it instead of guessing.";

/// Appended to the parent agent's system prompt.
const DELEGATE_INSTRUCTIONS: &str = "Delegate operating the browser (navigating, clicking, typing, \
filling forms, multi-step page tasks) to the `browser` subagent with the Agent tool, giving it a \
concrete self-contained task. You may still call the Noctis tools yourself to read a page when you \
need its content to answer or decide.";

/// One Claude Code conversation.
#[derive(Debug, Default)]
pub struct ClaudeAdapter {
    /// Tool call id to tool name.
    tools: HashMap<String, String>,
    ready: bool,
    next_request: u64,
}

impl ClaudeAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Launch arguments. `conversation` is the session id; `resume` continues it.
    pub fn arguments(
        mcp_config: &str,
        conversation: &str,
        resume: bool,
        settings: &ModelSettings,
        instructions: Option<&Instructions>,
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
            "--permission-prompts",
            "none",
            "--setting-sources",
            "",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let mut append: Vec<&str> = instructions
            .map(|i| i.system.as_str())
            .into_iter()
            .collect();
        if settings.delegate {
            args.extend(
                ["--tools", "Task", "--allowed-tools", "mcp__noctis,Task"].map(str::to_owned),
            );
            // The space's rules hold for the subagent's actions too.
            let mut prompt = BROWSER_AGENT_PROMPT.to_owned();
            if let Some(about) = instructions.and_then(|i| i.about.as_deref()) {
                prompt.push_str("\n\n");
                prompt.push_str(about);
            }
            args.extend([
                "--agents".to_owned(),
                json!({
                    BROWSER_AGENT: {
                        "description": BROWSER_AGENT_DESCRIPTION,
                        "prompt": prompt,
                        "model": BROWSER_AGENT_MODEL,
                    }
                })
                .to_string(),
            ]);
            append.push(DELEGATE_INSTRUCTIONS);
        } else {
            args.extend(["--tools", "", "--allowed-tools", "mcp__noctis"].map(str::to_owned));
        }
        if !append.is_empty() {
            args.extend(["--append-system-prompt".to_owned(), append.join("\n\n")]);
        }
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

    /// Line that sends a user message.
    pub fn prompt(&mut self, text: &str) -> Vec<String> {
        vec![json!({ "type": "user", "message": { "role": "user", "content": text } }).to_string()]
    }

    /// Line that interrupts the reply.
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
                // Hide text streamed from inside the subagent.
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
                        let tool = self.tools.remove(id).unwrap_or_default();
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

/// `mcp__noctis__click` -> `click`; other names are returned unchanged.
fn short_name(name: &str) -> String {
    name.strip_prefix(TOOL_PREFIX).unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_disable_builtin_tools_and_choose_resume() {
        let args = ClaudeAdapter::arguments("{}", "abc", false, &ModelSettings::default(), None);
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
        let args = ClaudeAdapter::arguments("{}", "abc", true, &ModelSettings::default(), None);
        assert_eq!(&args[args.len() - 2..], ["--resume", "abc"], "resume");
    }

    #[test]
    fn arguments_choose_model_and_effort() {
        let settings = ModelSettings {
            model: Some("haiku".into()),
            effort: Some("low".into()),
            ..ModelSettings::default()
        };
        let args = ClaudeAdapter::arguments("{}", "abc", true, &settings, None);
        assert_eq!(
            &args[args.len() - 4..],
            ["--model", "haiku", "--effort", "low"],
            "model and effort"
        );
    }

    #[test]
    fn delegate_defines_the_browser_subagent() {
        let settings = ModelSettings {
            delegate: true,
            ..ModelSettings::default()
        };
        let args = ClaudeAdapter::arguments("{}", "abc", false, &settings, None);
        let tools = args.iter().position(|a| a == "--tools").expect("--tools");
        assert_eq!(args[tools + 1], "Task", "only the subagent tool");
        let agents = args.iter().position(|a| a == "--agents").expect("--agents");
        let agents: Value = serde_json::from_str(&args[agents + 1]).expect("json");
        assert_eq!(agents["browser"]["model"], "haiku", "haiku subagent");
        assert!(
            args.contains(&"--append-system-prompt".to_owned()),
            "tells the main agent to delegate"
        );
    }

    #[test]
    fn instructions_are_appended_once_and_reach_the_subagent() {
        let given = Instructions {
            system: "SYSTEM".into(),
            about: Some("ABOUT".into()),
        };
        let appended = |args: &[String]| -> Vec<String> {
            args.iter()
                .enumerate()
                .filter(|(_, a)| *a == "--append-system-prompt")
                .map(|(i, _)| args[i + 1].clone())
                .collect()
        };
        let plain =
            ClaudeAdapter::arguments("{}", "abc", false, &ModelSettings::default(), Some(&given));
        assert_eq!(appended(&plain), ["SYSTEM"]);
        let none = ClaudeAdapter::arguments("{}", "abc", false, &ModelSettings::default(), None);
        assert_eq!(appended(&none), Vec::<String>::new());
        let delegate = ModelSettings {
            delegate: true,
            ..ModelSettings::default()
        };
        let args = ClaudeAdapter::arguments("{}", "abc", false, &delegate, Some(&given));
        assert_eq!(
            appended(&args),
            [format!("SYSTEM\n\n{DELEGATE_INSTRUCTIONS}")]
        );
        let agents = args.iter().position(|a| a == "--agents").expect("--agents");
        let agents: Value = serde_json::from_str(&args[agents + 1]).expect("json");
        assert_eq!(
            agents["browser"]["prompt"],
            format!("{BROWSER_AGENT_PROMPT}\n\nABOUT")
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
