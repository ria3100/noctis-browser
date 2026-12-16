// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ACP（Agent Client Protocol）を話すエージェントのアダプタ。いまは agy（`agy acp`）に使う。
//!
//! 流れ: initialize → session/new（続きなら session/load）→ session/prompt を繰り返す。
//! 返答は session/update の通知で少しずつ届き、session/prompt の返事で 1 回の返答が終わる。
//! エージェントからの許可の依頼（session/request_permission）は、noctis のツールなら許可し
//! （確認の方針は noctis 側で守る）、それ以外はすべて拒否する。ファイルや端末の要求には応じない。

use std::collections::VecDeque;

use serde_json::{Value, json};

use super::{AgentEvent, Bridge, Output, ToolStatus};
use crate::mcp::SERVER_NAME;

/// noctis のツールの名前の前に付く文字列（agy は `mcp_<サーバー>_<ツール>` にする）
const TOOL_PREFIX: &str = "mcp_noctis_";

/// 要求の ID（返事をどの要求のものか見分ける）
const INITIALIZE: u64 = 1;
const OPEN_SESSION: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// initialize の返事を待っている
    Initializing,
    /// session/new か session/load の返事を待っている
    Opening,
    /// プロンプトを受け付ける
    Ready,
}

/// ACP の 1 つの会話
#[derive(Debug)]
pub struct AcpAdapter {
    state: State,
    cwd: String,
    bridge: Bridge,
    /// 続きから始める会話の ID
    resume: Option<String>,
    session: Option<String>,
    /// 準備ができる前に受けたプロンプト
    queued: VecDeque<String>,
    /// 返事を待っている session/prompt の ID
    prompt_ids: Vec<u64>,
    next_id: u64,
}

impl AcpAdapter {
    pub fn new(cwd: &str, bridge: Bridge, resume: Option<String>) -> Self {
        Self {
            state: State::Initializing,
            cwd: cwd.to_owned(),
            bridge,
            resume,
            session: None,
            queued: VecDeque::new(),
            prompt_ids: Vec::new(),
            next_id: OPEN_SESSION + 1,
        }
    }

    /// agy の起動の引数。`data_dir` は noctis 専用の agy のデータの置き場所
    pub fn agy_arguments(data_dir: &str) -> Vec<String> {
        ["acp", "--gemini-dir", data_dir, "--disable-telemetry"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// agy の設定（noctis 専用の置き場所の `antigravity-cli/settings.json`）。作業フォルダの外を読ませない
    pub const AGY_SETTINGS: &str = r#"{"allowNonWorkspaceAccess": false}"#;

    /// 起動したらすぐ送る行
    pub fn start(&mut self) -> Vec<String> {
        vec![request(
            INITIALIZE,
            "initialize",
            &json!({
                "protocolVersion": 1,
                "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
            }),
        )]
    }

    /// ユーザーの発言を送る行（準備ができていなければ、できてから送る）
    pub fn prompt(&mut self, text: &str) -> Vec<String> {
        if self.state != State::Ready {
            self.queued.push_back(text.to_owned());
            return Vec::new();
        }
        self.send_prompt(text)
    }

    /// 返答を止める行
    pub fn cancel(&mut self) -> Vec<String> {
        self.queued.clear();
        match &self.session {
            Some(session) => vec![
                json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } })
                    .to_string(),
            ],
            None => Vec::new(),
        }
    }

    fn send_prompt(&mut self, text: &str) -> Vec<String> {
        let Some(session) = self.session.clone() else {
            return Vec::new();
        };
        let id = self.next_id;
        self.next_id += 1;
        self.prompt_ids.push(id);
        vec![request(
            id,
            "session/prompt",
            &json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }),
        )]
    }

    fn mcp_servers(&self) -> Value {
        let env: Vec<Value> = self
            .bridge
            .env
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect();
        json!([{ "name": SERVER_NAME, "command": self.bridge.program, "args": [], "env": env }])
    }

    /// 届いた 1 行を処理する
    pub fn handle(&mut self, line: &str) -> Output {
        let mut output = Output::default();
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return output;
        };
        let method = message["method"].as_str();
        match (method, message.get("id")) {
            // エージェントからの要求
            (Some(method), Some(id)) => {
                let reply = Self::answer(method, id, &message["params"], &mut output);
                output.replies.push(reply);
            }
            // 通知
            (Some("session/update"), None) => {
                // 続きから始めるときに流れてくる過去のやりとりは出さない（noctis が自分で保存している）
                if self.state == State::Ready {
                    Self::update(&message["params"]["update"], &mut output);
                }
            }
            // こちらの要求への返事
            (None, Some(id)) => {
                self.response(id.as_u64().unwrap_or_default(), &message, &mut output);
            }
            (Some(_) | None, None) => {}
        }
        output
    }

    fn response(&mut self, id: u64, message: &Value, output: &mut Output) {
        let error = message
            .get("error")
            .map(|e| e["message"].as_str().unwrap_or("error").to_owned());
        match id {
            INITIALIZE => {
                if let Some(error) = error {
                    output.events.push(AgentEvent::Error(error));
                    return;
                }
                let can_load = message["result"]["agentCapabilities"]["loadSession"] == true;
                self.state = State::Opening;
                let (method, params) = match (&self.resume, can_load) {
                    (Some(session), true) => (
                        "session/load",
                        json!({ "sessionId": session, "cwd": self.cwd, "mcpServers": self.mcp_servers() }),
                    ),
                    _ => (
                        "session/new",
                        json!({ "cwd": self.cwd, "mcpServers": self.mcp_servers() }),
                    ),
                };
                output.replies.push(request(OPEN_SESSION, method, &params));
            }
            OPEN_SESSION => {
                if let Some(error) = error {
                    output.events.push(AgentEvent::Error(error));
                    return;
                }
                let session = message["result"]["sessionId"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| self.resume.clone());
                let Some(session) = session else {
                    output.events.push(AgentEvent::Error(
                        "the agent did not start a session".into(),
                    ));
                    return;
                };
                self.session = Some(session.clone());
                self.state = State::Ready;
                output.events.push(AgentEvent::Ready {
                    conversation: session,
                });
                while let Some(text) = self.queued.pop_front() {
                    let lines = self.send_prompt(&text);
                    output.replies.extend(lines);
                }
            }
            _ if self.prompt_ids.contains(&id) => {
                self.prompt_ids.retain(|p| *p != id);
                let error = error.or_else(|| match message["result"]["stopReason"].as_str() {
                    Some("refusal") => Some("the agent refused to respond".into()),
                    Some("max_tokens") => Some("the response was too long".into()),
                    _ => None,
                });
                output.events.push(AgentEvent::TurnEnd { error });
            }
            _ => {}
        }
    }

    fn update(update: &Value, output: &mut Output) {
        match update["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" => {
                if update["content"]["type"] == "text"
                    && let Some(text) = update["content"]["text"].as_str()
                {
                    output.events.push(AgentEvent::Text(text.to_owned()));
                }
            }
            "tool_call" | "tool_call_update" => {
                let Some(id) = update["toolCallId"].as_str() else {
                    return;
                };
                let status = match update["status"].as_str() {
                    Some("completed") => ToolStatus::Done,
                    Some("failed") => ToolStatus::Failed,
                    _ => ToolStatus::Running,
                };
                output.events.push(AgentEvent::Tool {
                    id: id.to_owned(),
                    tool: tool_name(update),
                    status,
                });
            }
            _ => {}
        }
    }

    /// エージェントからの要求に答える
    fn answer(method: &str, id: &Value, params: &Value, output: &mut Output) -> String {
        if method != "session/request_permission" {
            return json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "not supported by noctis" } })
                .to_string();
        }
        let tool = tool_name(&params["toolCall"]);
        let allow = params["toolCall"]["name"]
            .as_str()
            .is_some_and(|name| name.starts_with(TOOL_PREFIX));
        let wanted = if allow { "allow_once" } else { "reject_once" };
        let option = params["options"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|o| o["kind"] == wanted)
            .and_then(|o| o["optionId"].as_str());
        if !allow {
            output.events.push(AgentEvent::Denied { tool });
        }
        let outcome = match option {
            Some(option) => json!({ "outcome": "selected", "optionId": option }),
            None => json!({ "outcome": "cancelled" }),
        };
        json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }).to_string()
    }
}

/// ツールの名前（noctis のツールなら `click` など、それ以外は題名）
fn tool_name(tool_call: &Value) -> String {
    match tool_call["name"].as_str() {
        Some(name) => name.strip_prefix(TOOL_PREFIX).unwrap_or(name).to_owned(),
        None => tool_call["title"].as_str().unwrap_or_default().to_owned(),
    }
}

fn request(id: u64, method: &str, params: &Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(resume: Option<&str>) -> AcpAdapter {
        let bridge = Bridge {
            program: "/x/noctis-agent".into(),
            env: vec![("NOCTIS_AGENT_TOKEN".into(), "t".into())],
        };
        AcpAdapter::new("/cwd", bridge, resume.map(str::to_owned))
    }

    fn parse(line: &str) -> Value {
        serde_json::from_str(line).expect("json")
    }

    #[test]
    fn opens_session_and_sends_queued_prompt() {
        let mut a = adapter(None);
        assert_eq!(parse(&a.start()[0])["method"], "initialize", "initialize");
        assert!(a.prompt("hello").is_empty(), "queued until ready");
        let out = a.handle(
            r#"{"jsonrpc":"2.0","id":1,"result":{"agentCapabilities":{"loadSession":true}}}"#,
        );
        let new = parse(&out.replies[0]);
        assert_eq!(new["method"], "session/new", "{new}");
        assert_eq!(
            new["params"]["mcpServers"][0]["env"][0]["value"], "t",
            "{new}"
        );
        let out = a.handle(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s1"}}"#);
        assert_eq!(
            out.events,
            vec![AgentEvent::Ready {
                conversation: "s1".into()
            }],
            "ready"
        );
        let prompt = parse(&out.replies[0]);
        assert_eq!(prompt["method"], "session/prompt", "{prompt}");
        assert_eq!(prompt["params"]["prompt"][0]["text"], "hello", "{prompt}");
        let id = prompt["id"].as_u64().expect("id");
        let out = a.handle(&format!(
            r#"{{"jsonrpc":"2.0","id":{id},"result":{{"stopReason":"end_turn"}}}}"#
        ));
        assert_eq!(
            out.events,
            vec![AgentEvent::TurnEnd { error: None }],
            "turn end"
        );
    }

    #[test]
    fn resume_uses_session_load_and_hides_replay() {
        let mut a = adapter(Some("old"));
        a.start();
        let out = a.handle(
            r#"{"jsonrpc":"2.0","id":1,"result":{"agentCapabilities":{"loadSession":true}}}"#,
        );
        assert_eq!(parse(&out.replies[0])["method"], "session/load", "load");
        let replay = a.handle(
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"old"}}}}"#,
        );
        assert!(replay.events.is_empty(), "replay hidden");
        let out = a.handle(r#"{"jsonrpc":"2.0","id":2,"result":{}}"#);
        assert_eq!(
            out.events,
            vec![AgentEvent::Ready {
                conversation: "old".into()
            }],
            "ready"
        );
    }

    #[test]
    fn permission_allows_only_noctis_tools() {
        let mut a = adapter(None);
        let ask = |name: &str| {
            format!(
                r#"{{"jsonrpc":"2.0","id":"9","method":"session/request_permission","params":{{"toolCall":{{"name":"{name}","title":"Run"}},"options":[{{"optionId":"allow","kind":"allow_once"}},{{"optionId":"deny","kind":"reject_once"}}]}}}}"#
            )
        };
        let out = a.handle(&ask("mcp_noctis_click"));
        assert_eq!(
            parse(&out.replies[0])["result"]["outcome"]["optionId"],
            "allow",
            "noctis tool"
        );
        let out = a.handle(&ask("run_command"));
        assert_eq!(
            parse(&out.replies[0])["result"]["outcome"]["optionId"],
            "deny",
            "other tool"
        );
        assert_eq!(
            out.events,
            vec![AgentEvent::Denied {
                tool: "run_command".into()
            }],
            "denied event"
        );
    }

    #[test]
    fn file_requests_are_refused() {
        let mut a = adapter(None);
        let out = a.handle(r#"{"jsonrpc":"2.0","id":5,"method":"fs/read_text_file","params":{"path":"/etc/passwd"}}"#);
        assert_eq!(parse(&out.replies[0])["error"]["code"], -32601, "refused");
    }

    #[test]
    fn tool_updates_map_status() {
        let mut a = adapter(None);
        a.start();
        a.handle(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#);
        a.handle(r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s"}}"#);
        let out = a.handle(
            r#"{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"tool_call_update","toolCallId":"c1","name":"mcp_noctis_list_tabs","status":"completed"}}}"#,
        );
        assert_eq!(
            out.events,
            vec![AgentEvent::Tool {
                id: "c1".into(),
                tool: "list_tabs".into(),
                status: ToolStatus::Done
            }],
            "tool",
        );
    }
}
