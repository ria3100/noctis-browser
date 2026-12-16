// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! エージェントに渡すツールの定義。
//!
//! 説明文はエージェント（英語で学習したモデル）が読むので英語で書く。
//! タブの指定はすべて `list_tabs` が返す識別子（`t1` など）で行い、ワークスペースは引数に取らない。

use serde_json::{Value, json};

/// ツールの種類（確認の方針に使う）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    /// 読み取るだけ（確認しない）
    Read,
    /// ページやタブを変える（サイトごとに最初の 1 回だけ確認する）
    Action,
}

/// ツールの定義
#[derive(Debug, Clone, Copy)]
pub struct Tool {
    pub name: &'static str,
    pub kind: ToolKind,
    pub description: &'static str,
    /// 引数（tab 以外）。(名前, JSON Schema の型, 説明, 必須か)
    pub params: &'static [Param],
    /// tab の引数を取るか
    pub takes_tab: TabParam,
}

/// tab の引数の扱い
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabParam {
    /// 取らない
    None,
    /// 取る（省略するとセッションが最後に使ったタブ）
    Optional,
    /// 必ず取る
    Required,
}

/// tab 以外の引数
#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub ty: &'static str,
    pub description: &'static str,
    pub required: bool,
}

const fn p(
    name: &'static str,
    ty: &'static str,
    description: &'static str,
    required: bool,
) -> Param {
    Param {
        name,
        ty,
        description,
        required,
    }
}

const REF: Param = p(
    "ref",
    "string",
    "Element reference from the latest page_snapshot (e.g. \"e12\").",
    true,
);

/// すべてのツール
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "list_tabs",
        kind: ToolKind::Read,
        description: "List the open tabs you can access, with their id, title and URL.",
        params: &[],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "page_snapshot",
        kind: ToolKind::Read,
        description: "Get an outline of the page's interactive and text elements. Each element has a ref (e.g. \"e12\") to use with click, type and select_option. Refs are valid until the next snapshot.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "page_text",
        kind: ToolKind::Read,
        description: "Get the readable text of the page.",
        params: &[p(
            "max_chars",
            "integer",
            "Maximum characters to return (default 20000).",
            false,
        )],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "page_selection",
        kind: ToolKind::Read,
        description: "Get the text the user has selected in the tab.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "page_screenshot",
        kind: ToolKind::Read,
        description: "Take a screenshot of the visible part of the page.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "search_history",
        kind: ToolKind::Read,
        description: "Search the browsing history by title or URL.",
        params: &[
            p(
                "query",
                "string",
                "Words to search for. Empty returns the most recent pages.",
                false,
            ),
            p("limit", "integer", "Maximum results (default 20).", false),
        ],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "list_bookmarks",
        kind: ToolKind::Read,
        description: "List bookmarks, optionally filtered by title or URL.",
        params: &[p("query", "string", "Words to filter by.", false)],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "click",
        kind: ToolKind::Action,
        description: "Click an element.",
        params: &[REF],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "type",
        kind: ToolKind::Action,
        description: "Replace the text of an input or textarea. Set submit to press Enter afterwards.",
        params: &[
            REF,
            p("text", "string", "Text to enter.", true),
            p("submit", "boolean", "Press Enter after typing.", false),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "press_key",
        kind: ToolKind::Action,
        description: "Press a key on the focused element (e.g. \"Enter\", \"Escape\", \"ArrowDown\", \"Tab\").",
        params: &[p(
            "key",
            "string",
            "Key name as in KeyboardEvent.key.",
            true,
        )],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "select_option",
        kind: ToolKind::Action,
        description: "Choose an option of a select element by its value or visible label.",
        params: &[REF, p("value", "string", "Option value or label.", true)],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "scroll",
        kind: ToolKind::Action,
        description: "Scroll the page, or scroll an element into view.",
        params: &[
            p(
                "direction",
                "string",
                "\"up\" or \"down\" (by one screen).",
                false,
            ),
            p(
                "ref",
                "string",
                "Element to scroll into view instead.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "wait_for",
        kind: ToolKind::Read,
        description: "Wait until text appears on the page or the page finishes loading.",
        params: &[
            p(
                "text",
                "string",
                "Text to wait for. Omit to wait for loading to finish.",
                false,
            ),
            p(
                "timeout_ms",
                "integer",
                "Maximum wait (default 10000, max 30000).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "navigate",
        kind: ToolKind::Action,
        description: "Load a URL in the tab.",
        params: &[p("url", "string", "http or https URL.", true)],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "back",
        kind: ToolKind::Action,
        description: "Go back in the tab's history.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "forward",
        kind: ToolKind::Action,
        description: "Go forward in the tab's history.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "reload",
        kind: ToolKind::Action,
        description: "Reload the tab.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "open_tab",
        kind: ToolKind::Action,
        description: "Open a new background tab. The user's current tab stays in front.",
        params: &[p("url", "string", "http or https URL.", true)],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "close_tab",
        kind: ToolKind::Action,
        description: "Close a tab.",
        params: &[],
        takes_tab: TabParam::Required,
    },
];

/// 名前でツールを引く
pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

impl Tool {
    /// MCP の tools/list に載せる定義
    pub fn to_mcp(&self) -> Value {
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();
        if self.takes_tab != TabParam::None {
            let description = if self.takes_tab == TabParam::Required {
                "Tab id from list_tabs."
            } else {
                "Tab id from list_tabs. Defaults to the tab you used last, or the user's current tab."
            };
            properties.insert(
                "tab".into(),
                json!({ "type": "string", "description": description }),
            );
            if self.takes_tab == TabParam::Required {
                required.push("tab");
            }
        }
        for param in self.params {
            properties.insert(
                param.name.into(),
                json!({ "type": param.ty, "description": param.description }),
            );
            if param.required {
                required.push(param.name);
            }
        }
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": { "type": "object", "properties": properties, "required": required },
            "annotations": { "readOnlyHint": self.kind == ToolKind::Read },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        for (i, tool) in TOOLS.iter().enumerate() {
            assert!(
                TOOLS[i + 1..].iter().all(|other| other.name != tool.name),
                "duplicate tool {}",
                tool.name
            );
        }
    }

    #[test]
    fn no_tool_brings_a_tab_to_front() {
        assert!(
            find("activate_tab").is_none(),
            "activate_tab must not exist"
        );
    }

    #[test]
    fn schema_lists_required_params() {
        let schema = find("type").expect("type tool").to_mcp();
        let required = &schema["inputSchema"]["required"];
        assert_eq!(required, &json!(["ref", "text"]), "schema: {schema}");
        let close = find("close_tab").expect("close_tab").to_mcp();
        assert_eq!(
            close["inputSchema"]["required"],
            json!(["tab"]),
            "schema: {close}"
        );
    }
}
