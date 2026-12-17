// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tool definitions exposed to agents.
//!
//! Descriptions are in English because the agent reads them. Tabs are always addressed by
//! the ids `list_tabs` returns (`t1`, ...); spaces are never a parameter.

use serde_json::{Value, json};

/// Determines the confirmation policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    /// Read-only; never confirmed.
    Read,
    /// Changes a page or tab; confirmed once per site.
    Action,
}

#[derive(Debug, Clone, Copy)]
pub struct Tool {
    pub name: &'static str,
    pub kind: ToolKind,
    pub description: &'static str,
    /// Parameters other than `tab`.
    pub params: &'static [Param],
    pub takes_tab: TabParam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabParam {
    None,
    /// Defaults to the tab the session used last.
    Optional,
    Required,
}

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
    "Element reference from the latest outline (e.g. \"e12\").",
    true,
);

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
        description: "Get an outline of the page's headings and interactive elements. Each element has a ref (e.g. \"e12\") to use with click, type and select_option. An element keeps the same ref while it stays on the page. Action tools (click, type, press_key, select_option, scroll, navigate, back, forward, reload, open_tab) already return this outline for the page after the action, so do not call page_snapshot after them.",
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
        name: "page_html",
        kind: ToolKind::Read,
        description: "Get HTML of the page, like the Web Inspector's Elements view. By default returns the current DOM (after scripts ran). Set source to get the original HTML the server sent (like view-source). Give ref or selector to get one element's outerHTML. Long results are cut; use offset to read further.",
        params: &[
            p(
                "source",
                "boolean",
                "Return the original HTML from the server instead of the current DOM.",
                false,
            ),
            p(
                "ref",
                "string",
                "Element reference from page_snapshot or find_elements.",
                false,
            ),
            p(
                "selector",
                "string",
                "CSS selector; returns the first match.",
                false,
            ),
            p(
                "offset",
                "integer",
                "Character offset to start from (default 0).",
                false,
            ),
            p(
                "max_chars",
                "integer",
                "Maximum characters to return (default 30000).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "find_elements",
        kind: ToolKind::Read,
        description: "Find elements by CSS selector. Returns up to 50 matches with tag, key attributes, text and a ref usable with click, type, inspect_element and page_html.",
        params: &[
            p(
                "selector",
                "string",
                "CSS selector (e.g. \"form input[type=password]\").",
                true,
            ),
            p("limit", "integer", "Maximum matches (default 50).", false),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "inspect_element",
        kind: ToolKind::Read,
        description: "Inspect one element like the Web Inspector: attributes, a CSS path, box position and size, key computed styles, and the start of its outerHTML.",
        params: &[
            p(
                "ref",
                "string",
                "Element reference from page_snapshot or find_elements.",
                false,
            ),
            p(
                "selector",
                "string",
                "CSS selector; inspects the first match.",
                false,
            ),
            p(
                "styles",
                "array",
                "Extra computed style property names to include.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "console_logs",
        kind: ToolKind::Read,
        description: "Read console messages (log, info, warn, error, debug), uncaught errors and unhandled promise rejections of the page. Capturing starts the first time you call this on a page and must be started again after the page navigates or reloads, so call it once first, then make the page do the thing you want to observe, then call it again.",
        params: &[
            p(
                "level",
                "string",
                "Only this level or more severe: \"debug\", \"log\", \"warn\" or \"error\".",
                false,
            ),
            p(
                "clear",
                "boolean",
                "Clear the captured messages after reading.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "network_requests",
        kind: ToolKind::Read,
        description: "List the network requests the page made (the document, scripts, styles, images, fetch/XHR and others), like the Web Inspector's Network view, with type, duration, transfer size and HTTP status when available. Request and response bodies and headers are not included.",
        params: &[
            p("filter", "string", "Only URLs containing this text.", false),
            p(
                "type",
                "string",
                "Only this initiator type (e.g. \"fetch\", \"xmlhttprequest\", \"script\", \"img\", \"css\", \"navigation\").",
                false,
            ),
            p(
                "limit",
                "integer",
                "Maximum entries, newest last (default 100).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "run_javascript",
        kind: ToolKind::Action,
        description: "Run JavaScript in the page, like the Web Inspector's console. The code runs as the body of an async function in the page's own context (it can see the page's variables, localStorage and so on); use return to give back a value, which is converted to JSON. Prefer the other tools when they are enough.",
        params: &[p(
            "code",
            "string",
            "Function body, e.g. \"return document.querySelectorAll('img').length\".",
            true,
        )],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "fetch",
        kind: ToolKind::Action,
        description: "Send an HTTP request from the page, with the page's cookies (like fetch() in the page; the page's CORS rules apply). Use it to call the site's own API directly. GET and HEAD run without asking; other methods ask the user every time. Text responses are returned (binary ones only by type).",
        params: &[
            p(
                "url",
                "string",
                "URL, absolute or relative to the page.",
                true,
            ),
            p("method", "string", "HTTP method (default \"GET\").", false),
            p(
                "headers",
                "object",
                "Request headers, e.g. {\"Content-Type\": \"application/json\"}.",
                false,
            ),
            p("body", "string", "Request body.", false),
            p(
                "max_chars",
                "integer",
                "Maximum characters of the response body (default 20000).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "upload_file",
        kind: ToolKind::Action,
        description: "Put files from the space's working folder into a file input (<input type=\"file\">), as if the user had chosen them. The user is asked every time.",
        params: &[
            REF,
            p(
                "paths",
                "array",
                "File paths relative to the working folder (the folder the space's terminal starts in).",
                true,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "batch",
        kind: ToolKind::Read,
        description: "Run several tool calls in order in one go, to save round trips (e.g. type into several fields and click). Each call is checked and asked about like on its own. Stops at the first error. Results are returned in order.",
        params: &[p(
            "calls",
            "object_array",
            "Up to 20 calls, each {\"tool\": name, \"arguments\": {...}}. batch cannot be nested.",
            true,
        )],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "devtools_command",
        kind: ToolKind::Action,
        description: "Send a raw WebKit Web Inspector protocol command to the tab (WebKit's own inspector protocol), e.g. {\"method\": \"Page.getResourceTree\"} or {\"method\": \"CSS.getComputedStyleForNode\", \"params\": {...}}. Returns the command's result. Commands touching cookies, storage or script execution ask the user every time. Prefer the other tools when they are enough.",
        params: &[
            p(
                "method",
                "string",
                "Domain.command, e.g. \"Page.getResourceTree\".",
                true,
            ),
            p("params", "object", "The command's parameters.", false),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "network_mock",
        kind: ToolKind::Action,
        description: "Answer the tab's requests whose URL matches a regular expression with a fixed response (or block them), without reaching the network, to test how the page handles an API's responses or errors. Rules stay until removed or cleared, or until the session ends.",
        params: &[
            p(
                "action",
                "string",
                "\"add\", \"remove\", \"list\" or \"clear\".",
                true,
            ),
            p(
                "url",
                "string",
                "add: regular expression matched against the request URL (case-insensitive).",
                false,
            ),
            p("method", "string", "add: only this HTTP method.", false),
            p(
                "status",
                "integer",
                "add: HTTP status (default 200).",
                false,
            ),
            p(
                "content_type",
                "string",
                "add: Content-Type (default application/json).",
                false,
            ),
            p("headers", "object", "add: extra response headers.", false),
            p("body", "string", "add: response body.", false),
            p(
                "block",
                "boolean",
                "add: fail the request instead of answering it.",
                false,
            ),
            p(
                "id",
                "string",
                "remove: the rule id from add or list.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "har_export",
        kind: ToolKind::Read,
        description: "Save the tab's network traffic as a HAR file in the space's working folder (har/). Traffic is recorded only after the first call: the first call starts recording; reproduce the requests (e.g. reload), then call again to save.",
        params: &[p(
            "filter",
            "string",
            "Only requests whose URL contains this text.",
            false,
        )],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "emulate",
        kind: ToolKind::Action,
        description: "Emulate a device or setting in the tab: screen size (a device name or width/height, shown to the user as responsive design mode when the tab is visible), user agent, light/dark appearance and CSS media. Everything is undone when the session ends, or with reset.",
        params: &[
            p(
                "device",
                "string",
                "Device name, e.g. \"iPhone 16\" (an unknown name returns the list).",
                false,
            ),
            p("width", "number", "Viewport width in points.", false),
            p("height", "number", "Viewport height in points.", false),
            p("scale", "number", "Device pixel ratio (1 to 3).", false),
            p(
                "mobile",
                "boolean",
                "Use the iPhone user agent with the viewport.",
                false,
            ),
            p(
                "viewport",
                "string",
                "\"off\" to go back to the normal viewport.",
                false,
            ),
            p(
                "user_agent",
                "string",
                "Custom user agent (\"\" restores the default). Reloads the page.",
                false,
            ),
            p(
                "color_scheme",
                "string",
                "\"light\", \"dark\" or \"\" (the system's).",
                false,
            ),
            p(
                "media",
                "string",
                "CSS media type, e.g. \"print\" (\"\" for screen).",
                false,
            ),
            p("reset", "boolean", "Undo all emulation in the tab.", false),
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

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

impl Tool {
    /// Definition for MCP `tools/list`.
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
            let mut schema = if param.ty == "object_array" {
                json!({ "type": "array", "items": { "type": "object" }, "description": param.description })
            } else {
                json!({ "type": param.ty, "description": param.description })
            };
            // Some agents reject arrays without `items`; only string arrays are used.
            if param.ty == "array" {
                schema["items"] = json!({ "type": "string" });
            }
            properties.insert(param.name.into(), schema);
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
