// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Chat history shown on screen and saved to disk, built by folding [`AgentEvent`]s into items.

use serde_json::{Value, json};

use crate::adapter::{AgentEvent, ToolStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

impl NoticeLevel {
    fn key(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "warning" => Self::Warning,
            "error" => Self::Error,
            _ => Self::Info,
        }
    }
}

/// What a notice says: free text (e.g. an error from the agent) or an event the UI words itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Text(String),
    /// A non-noctis tool was requested and refused.
    Denied {
        tool: String,
    },
    /// The agent was stopped because the user touched a tab it was operating.
    Interrupted,
}

impl Notice {
    fn to_json(&self) -> Value {
        match self {
            Self::Text(text) => json!({ "text": text }),
            Self::Denied { tool } => json!({ "event": "denied", "tool": tool }),
            Self::Interrupted => json!({ "event": "interrupted" }),
        }
    }

    fn from_json(value: &Value) -> Option<Self> {
        Some(match value["event"].as_str() {
            Some("denied") => Self::Denied {
                tool: value["tool"].as_str()?.to_owned(),
            },
            Some("interrupted") => Self::Interrupted,
            _ => Self::Text(value["text"].as_str()?.to_owned()),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Pending,
    Allowed,
    Denied,
}

impl Approval {
    fn key(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Allowed => "allowed",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// `tabs` are the titles of attached tabs.
    User {
        text: String,
        tabs: Vec<String>,
    },
    /// Markdown.
    Assistant {
        text: String,
    },
    Tool {
        id: String,
        tool: String,
        status: ToolStatus,
    },
    Notice {
        level: NoticeLevel,
        notice: Notice,
    },
    /// Confirmation of an action on `site` (an origin). With a `reason` (e.g. irreversible actions)
    /// only this one action is asked about, without granting the site permission.
    Approval {
        id: String,
        tool: String,
        site: String,
        reason: Option<String>,
        state: Approval,
    },
}

impl Item {
    /// JSON used for both display and persistence.
    pub fn to_json(&self) -> Value {
        match self {
            Self::User { text, tabs } => {
                if tabs.is_empty() {
                    json!({ "kind": "user", "text": text })
                } else {
                    json!({ "kind": "user", "text": text, "tabs": tabs })
                }
            }
            Self::Assistant { text } => json!({ "kind": "assistant", "text": text }),
            Self::Tool { id, tool, status } => json!({
                "kind": "tool",
                "id": id,
                "tool": tool,
                "status": match status {
                    ToolStatus::Running => "running",
                    ToolStatus::Done => "done",
                    ToolStatus::Failed => "failed",
                },
            }),
            Self::Notice { level, notice } => {
                let mut value = notice.to_json();
                value["kind"] = json!("notice");
                value["level"] = json!(level.key());
                value
            }
            Self::Approval {
                id,
                tool,
                site,
                reason,
                state,
            } => json!({
                "kind": "approval",
                "id": id,
                "tool": tool,
                "site": site,
                "reason": reason,
                "state": state.key(),
            }),
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let text = || value["text"].as_str().map(str::to_owned);
        Some(match value["kind"].as_str()? {
            "user" => Self::User {
                text: text()?,
                tabs: value["tabs"].as_array().map_or_default(|tabs| {
                    tabs.iter()
                        .filter_map(|t| t.as_str().map(str::to_owned))
                        .collect()
                }),
            },
            "assistant" => Self::Assistant { text: text()? },
            "tool" => Self::Tool {
                id: value["id"].as_str()?.to_owned(),
                tool: value["tool"].as_str()?.to_owned(),
                // A tool still running when saved is loaded as failed.
                status: if value["status"] == "done" {
                    ToolStatus::Done
                } else {
                    ToolStatus::Failed
                },
            },
            "approval" => Self::Approval {
                id: value["id"].as_str()?.to_owned(),
                tool: value["tool"].as_str()?.to_owned(),
                site: value["site"].as_str()?.to_owned(),
                reason: value["reason"].as_str().map(str::to_owned),
                // An unanswered confirmation is loaded as denied.
                state: if value["state"] == "allowed" {
                    Approval::Allowed
                } else {
                    Approval::Denied
                },
            },
            "notice" => Self::Notice {
                level: NoticeLevel::from_key(value["level"].as_str()?),
                notice: Notice::from_json(value)?,
            },
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Appended(usize),
    Updated(usize),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Transcript {
    items: Vec<Item>,
}

impl Transcript {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// First user message, used as the session title.
    pub fn first_user_text(&self) -> Option<&str> {
        self.items.iter().find_map(|item| match item {
            Item::User { text, .. } => Some(text.as_str()),
            _ => None,
        })
    }

    pub fn push(&mut self, item: Item) -> Change {
        self.items.push(item);
        Change::Appended(self.items.len() - 1)
    }

    /// Applies an agent event; returns the visible changes.
    pub fn apply(&mut self, event: &AgentEvent) -> Vec<Change> {
        match event {
            AgentEvent::Ready { .. } => Vec::new(),
            AgentEvent::Text(text) => {
                if let Some(Item::Assistant { text: last }) = self.items.last_mut() {
                    last.push_str(text);
                    return vec![Change::Updated(self.items.len() - 1)];
                }
                vec![self.push(Item::Assistant { text: text.clone() })]
            }
            AgentEvent::Tool { id, tool, status } => {
                if let Some(index) = self
                    .items
                    .iter()
                    .rposition(|item| matches!(item, Item::Tool { id: other, .. } if other == id))
                {
                    if let Item::Tool {
                        status: old,
                        tool: old_tool,
                        ..
                    } = &mut self.items[index]
                    {
                        *old = *status;
                        if old_tool.is_empty() {
                            old_tool.clone_from(tool);
                        }
                    }
                    return vec![Change::Updated(index)];
                }
                vec![self.push(Item::Tool {
                    id: id.clone(),
                    tool: tool.clone(),
                    status: *status,
                })]
            }
            AgentEvent::Denied { tool } => vec![self.push(Item::Notice {
                level: NoticeLevel::Warning,
                notice: Notice::Denied { tool: tool.clone() },
            })],
            AgentEvent::TurnEnd { error: None } => self.finish_running_tools(),
            AgentEvent::TurnEnd { error: Some(error) } | AgentEvent::Error(error) => {
                let mut changes = self.finish_running_tools();
                changes.push(self.push(Item::Notice {
                    level: NoticeLevel::Error,
                    notice: Notice::Text(error.clone()),
                }));
                changes
            }
        }
    }

    pub fn set_approval(&mut self, id: &str, state: Approval) -> Option<Change> {
        let index = self
            .items
            .iter()
            .rposition(|item| matches!(item, Item::Approval { id: other, .. } if other == id))?;
        if let Item::Approval { state: old, .. } = &mut self.items[index] {
            *old = state;
        }
        Some(Change::Updated(index))
    }

    /// Marks tools still running at the end of a reply (e.g. when stopped) as failed.
    fn finish_running_tools(&mut self) -> Vec<Change> {
        let mut changes = Vec::new();
        for (index, item) in self.items.iter_mut().enumerate() {
            if let Item::Tool { status, .. } = item
                && *status == ToolStatus::Running
            {
                *status = ToolStatus::Failed;
                changes.push(Change::Updated(index));
            }
        }
        changes
    }

    pub fn to_json(&self) -> Value {
        Value::Array(self.items.iter().map(Item::to_json).collect())
    }

    pub fn from_json(value: &Value) -> Self {
        Self {
            items: value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Item::from_json)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_chunks_join_into_one_reply() {
        let mut t = Transcript::default();
        t.push(Item::User {
            text: "hi".into(),
            tabs: Vec::new(),
        });
        assert_eq!(
            t.apply(&AgentEvent::Text("Hel".into())),
            vec![Change::Appended(1)],
            "first chunk"
        );
        assert_eq!(
            t.apply(&AgentEvent::Text("lo".into())),
            vec![Change::Updated(1)],
            "second chunk"
        );
        assert_eq!(
            t.items()[1],
            Item::Assistant {
                text: "Hello".into()
            },
            "joined"
        );
    }

    #[test]
    fn tool_status_updates_in_place_and_splits_replies() {
        let mut t = Transcript::default();
        t.apply(&AgentEvent::Text("Let me look.".into()));
        let running = AgentEvent::Tool {
            id: "a".into(),
            tool: "page_text".into(),
            status: ToolStatus::Running,
        };
        assert_eq!(
            t.apply(&running),
            vec![Change::Appended(1)],
            "tool appended"
        );
        let done = AgentEvent::Tool {
            id: "a".into(),
            tool: "page_text".into(),
            status: ToolStatus::Done,
        };
        assert_eq!(t.apply(&done), vec![Change::Updated(1)], "tool updated");
        assert_eq!(
            t.apply(&AgentEvent::Text("Done.".into())),
            vec![Change::Appended(2)],
            "new reply after tool"
        );
    }

    #[test]
    fn errors_finish_running_tools() {
        let mut t = Transcript::default();
        t.apply(&AgentEvent::Tool {
            id: "a".into(),
            tool: "click".into(),
            status: ToolStatus::Running,
        });
        t.apply(&AgentEvent::Error("stopped".into()));
        assert!(
            matches!(
                t.items()[0],
                Item::Tool {
                    status: ToolStatus::Failed,
                    ..
                }
            ),
            "tool failed: {:?}",
            t.items()
        );
        assert!(
            matches!(
                t.items()[1],
                Item::Notice {
                    level: NoticeLevel::Error,
                    ..
                }
            ),
            "notice"
        );
    }

    #[test]
    fn turn_end_reports_finished_tools() {
        let mut t = Transcript::default();
        t.apply(&AgentEvent::Tool {
            id: "a".into(),
            tool: "click".into(),
            status: ToolStatus::Running,
        });
        assert_eq!(
            t.apply(&AgentEvent::TurnEnd { error: None }),
            vec![Change::Updated(0)],
            "tool updated"
        );
        assert!(
            t.apply(&AgentEvent::TurnEnd { error: None }).is_empty(),
            "nothing left running"
        );
    }

    #[test]
    fn user_tabs_round_trip() {
        let mut t = Transcript::default();
        t.push(Item::User {
            text: "summarize".into(),
            tabs: vec!["Example".into()],
        });
        assert_eq!(Transcript::from_json(&t.to_json()), t, "round trip");
    }

    #[test]
    fn approval_is_updated_and_pending_loads_as_denied() {
        let mut t = Transcript::default();
        t.push(Item::Approval {
            id: "a1".into(),
            tool: "click".into(),
            site: "https://x".into(),
            reason: Some("buy".into()),
            state: Approval::Pending,
        });
        let loaded = Transcript::from_json(&t.to_json());
        assert!(
            matches!(
                loaded.items()[0],
                Item::Approval {
                    state: Approval::Denied,
                    ..
                }
            ),
            "pending loads as denied"
        );
        assert_eq!(
            t.set_approval("a1", Approval::Allowed),
            Some(Change::Updated(0)),
            "updated"
        );
        assert_eq!(Transcript::from_json(&t.to_json()), t, "allowed round trip");
        assert_eq!(t.set_approval("zz", Approval::Denied), None, "unknown id");
    }

    #[test]
    fn json_round_trip() {
        let mut t = Transcript::default();
        t.push(Item::User {
            text: "hi".into(),
            tabs: Vec::new(),
        });
        t.apply(&AgentEvent::Text("yo".into()));
        t.apply(&AgentEvent::Tool {
            id: "a".into(),
            tool: "list_tabs".into(),
            status: ToolStatus::Done,
        });
        t.apply(&AgentEvent::Denied {
            tool: "read_file".into(),
        });
        t.push(Item::Notice {
            level: NoticeLevel::Info,
            notice: Notice::Interrupted,
        });
        t.apply(&AgentEvent::Error("failed".into()));
        assert_eq!(Transcript::from_json(&t.to_json()), t, "round trip");
        assert_eq!(t.first_user_text(), Some("hi"), "title");
    }
}
