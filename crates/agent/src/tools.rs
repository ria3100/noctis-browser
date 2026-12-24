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

const REF_OPTIONAL: Param = p(
    "ref",
    "string",
    "Element reference from the latest outline (e.g. \"e12\"). Or give x and y.",
    false,
);

const X: Param = p(
    "x",
    "number",
    "Point x in CSS pixels from the viewport's left edge, instead of ref.",
    false,
);

const Y: Param = p(
    "y",
    "number",
    "Point y in CSS pixels from the viewport's top edge, instead of ref.",
    false,
);

const MODIFIERS: Param = p(
    "modifiers",
    "string",
    "Modifier keys held down, joined by \"+\": cmd, ctrl, alt, shift (e.g. \"cmd+shift\").",
    false,
);

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "list_tabs",
        kind: ToolKind::Read,
        description: "List the open tabs you can access, with their id, title and URL. Hidden tabs are marked.",
        params: &[],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "page_snapshot",
        kind: ToolKind::Read,
        description: "Get an outline of the page's headings, dialogs and interactive elements with their states (checked, expanded, pressed, selected, required, invalid, disabled, focused), including elements in open shadow roots and in frames (iframes, also from other sites; listed under \"Inside frame f2\"). Each element has a ref (e.g. \"e12\", or \"f2e5\" in a frame) to use with click, type, select_option and the other tools that take a ref. An element keeps the same ref while it stays on the page. Action tools (click, hover, drag, type, press_key, select_option, scroll, navigate, back, forward, reload, open_tab) already return this outline for the page after the action, so do not call page_snapshot after them.",
        params: &[],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "page_text",
        kind: ToolKind::Read,
        description: "Get the readable text of the page, followed by the text of its frames.",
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
        description: "Take a screenshot of the visible part of the page, or of one element (ref or selector), a region of the viewport, or the whole page. Large images are scaled down unless full_resolution is set. Set save to also write a PNG to screenshots/ in the space's working folder. The last screenshot can be put into the page with upload_image.",
        params: &[
            p("ref", "string", "Element to capture.", false),
            p(
                "selector",
                "string",
                "CSS selector of the element to capture.",
                false,
            ),
            p(
                "region",
                "object",
                "Part of the viewport to capture, in CSS pixels: {\"x\", \"y\", \"width\", \"height\"}.",
                false,
            ),
            p(
                "full_page",
                "boolean",
                "Capture the whole page, not only the visible part.",
                false,
            ),
            p(
                "full_resolution",
                "boolean",
                "Return the image at full resolution (use with a small region to zoom in).",
                false,
            ),
            p(
                "save",
                "boolean",
                "Also save a PNG to screenshots/ in the working folder and return its path.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "search_history",
        kind: ToolKind::Read,
        description: "Search the browsing history by title or URL. The history belongs to the space's profile, so it includes pages visited in other spaces that share the profile.",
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
        description: "List bookmarks, optionally filtered by title or URL. Bookmarks belong to the space's profile and are shared with other spaces that use it.",
        params: &[p("query", "string", "Words to filter by.", false)],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "click",
        kind: ToolKind::Action,
        description: "Click an element (ref), or the element at a point in the viewport (x and y in CSS pixels, e.g. from a screenshot). Supports right, middle, double and triple clicks and modifier keys. Left clicks are real mouse clicks, which the page treats as the user's; a covered element gets the click at its point, so close what covers it first. Right and middle clicks, and select menus and date, color and file inputs, get script events.",
        params: &[
            REF_OPTIONAL,
            X,
            Y,
            p(
                "button",
                "string",
                "\"left\" (default), \"right\" (opens the context menu) or \"middle\".",
                false,
            ),
            p(
                "count",
                "integer",
                "1 (default), 2 for a double click, 3 for a triple click.",
                false,
            ),
            MODIFIERS,
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "hover",
        kind: ToolKind::Action,
        description: "Move the pointer over an element (ref) or a point (x and y), e.g. to open a menu that appears on hover. While the Noctis window is active this is a real pointer move (CSS :hover applies); otherwise pointer and mouse events are sent by script, and styles that depend only on CSS :hover are not applied.",
        params: &[REF_OPTIONAL, X, Y],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "drag",
        kind: ToolKind::Action,
        description: "Drag from an element or point to another element or point (e.g. to reorder items, move a slider or select a range). Draggable elements get HTML drag and drop events by script; other drags are real mouse drags.",
        params: &[
            p("ref", "string", "Element to drag from.", false),
            p(
                "x",
                "number",
                "Start point x in CSS pixels, instead of ref.",
                false,
            ),
            p(
                "y",
                "number",
                "Start point y in CSS pixels, instead of ref.",
                false,
            ),
            p("to_ref", "string", "Element to drop on.", false),
            p(
                "to_x",
                "number",
                "End point x in CSS pixels, instead of to_ref.",
                false,
            ),
            p(
                "to_y",
                "number",
                "End point y in CSS pixels, instead of to_ref.",
                false,
            ),
            MODIFIERS,
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "type",
        kind: ToolKind::Action,
        description: "Replace the text of an input, textarea or editable element, as real text input. Set submit to press Enter afterwards.",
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
        description: "Press a key on the focused element (e.g. \"Enter\", \"Escape\", \"ArrowDown\", \"Tab\"). Enter, Tab, Escape, Backspace, Delete, arrows, Home, End, PageUp and PageDown are real key presses (with Shift, Option or Control); character keys and Command shortcuts are sent by script.",
        params: &[
            p("key", "string", "Key name as in KeyboardEvent.key.", true),
            MODIFIERS,
        ],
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
        description: "Wait until the page reaches a state: text, an element (selector, or role and name) or the URL appears, disappears or becomes enabled. All given conditions must hold. Without conditions, waits for loading to finish.",
        params: &[
            p("text", "string", "Text on the page.", false),
            p("selector", "string", "CSS selector of an element.", false),
            p(
                "role",
                "string",
                "Role of an element, as in the outline (e.g. \"button\").",
                false,
            ),
            p(
                "name",
                "string",
                "Part of the element's name, with role.",
                false,
            ),
            p(
                "url",
                "string",
                "Part of the page URL, or a regular expression between slashes (e.g. \"/\\/done$/\").",
                false,
            ),
            p(
                "state",
                "string",
                "\"visible\" (default: present and visible), \"hidden\" (gone or not visible) or \"enabled\" (visible and not disabled). Applies to text and elements.",
                false,
            ),
            p(
                "timeout_ms",
                "integer",
                "Maximum wait (default 10000, max 50000).",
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
        description: "Inspect one element like the Web Inspector: attributes, a CSS path, box position and size, key computed styles, the start of its outerHTML, and matched_styles: the CSS rules that match it (selector, origin such as author or user-agent, stylesheet location, @media and other conditions, declarations), winning rule first, with the inline style, pseudo-elements and the inherited properties from each ancestor. Matched styles are not available for elements in frames or shadow roots; rules that test the value attribute are left out on pages with password, card or one-time-code fields.",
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
        description: "Read the tab's console messages (log, info, warn, error, debug), uncaught errors, failed resource loads and other messages the Web Inspector shows, newest last. Messages are kept from the first time you use the tab (with those the current page logged before that) across navigations and reloads, which are marked by entries with navigated_to; for a tab you opened with open_tab, from its first load. Up to the last 1000 are kept.",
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
        description: "Run JavaScript in the page, like the Web Inspector's console. The first script on each site in a conversation is shown to the user to allow (whatever the site permission and confirmation settings); once allowed, later scripts on that site in the same conversation run without asking. Scripts that may reach cookies, stored data or the network, press buttons or submit forms, or hide what they do (computed property names, eval) ask the user every time. The code runs as the body of an async function in the page's own context (it can see the page's variables, localStorage and so on); use return to give back a value, which is converted to JSON. Prefer the other tools when they are enough.",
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
        description: "Send an HTTP request from the page, with the page's cookies (like fetch() in the page; the page's CORS rules apply). Use it to call the site's own API directly. GET and HEAD to the page's own origin run without asking and do not follow redirects (following one asks the user); requests to other origins and other methods ask the user every time, showing the URL, headers and body. Text responses are returned (binary ones only by type).",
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
        name: "upload_image",
        kind: ToolKind::Action,
        description: "Put an image into the page: into a file input, or dropped onto an element (e.g. an image upload area or an editor). The image is the last page_screenshot of this conversation, or a file from the working folder (path). The user is asked every time.",
        params: &[
            REF,
            p(
                "path",
                "string",
                "Image file relative to the working folder. Omit to use the last screenshot.",
                false,
            ),
            p(
                "filename",
                "string",
                "File name the page sees (default: the file's name, or screenshot.png).",
                false,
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
        name: "run",
        kind: ToolKind::Read,
        description: "Run a JavaScript program that calls the other tools, for loops and conditions that would take many round trips (e.g. go through every page of a list). The code is the body of an async function: call tools with `await tool(\"name\", {arguments})`, which returns the tool's text result (parse JSON results with JSON.parse) and throws on errors; images are not passed. console.log output is returned, along with the value you return. The program cannot reach the network itself; each tool call is checked and confirmed like on its own. At most 200 tool calls.",
        params: &[
            p("code", "string", "Body of an async function.", true),
            p(
                "timeout",
                "number",
                "Seconds before the program is stopped (default 55, max 600).",
                false,
            ),
        ],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "flow_start",
        kind: ToolKind::Read,
        description: "Start recording your page actions (click, type, navigate, wait_for and so on) as a flow, to replay later with flow_run without redoing the work. Do the task, then call flow_save.",
        params: &[],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "flow_save",
        kind: ToolKind::Read,
        description: "Stop recording and save the flow in flows/ in the space's working folder. params turns the value of a recorded step into a parameter that flow_run can change: the text of type or wait_for, the url of navigate, the value of select_option, the key of press_key. Text typed into password or card fields is not saved: each such step becomes a required parameter without a default (secret_<step> unless you name it), which flow_run must be given.",
        params: &[
            p(
                "name",
                "string",
                "Flow name: letters, digits, - and _.",
                true,
            ),
            p(
                "params",
                "object",
                "Parameter name → step number (1-based), e.g. {\"query\": 2}.",
                false,
            ),
        ],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "flow_list",
        kind: ToolKind::Read,
        description: "List the saved flows with their step counts and parameters (with the recorded values as defaults; required lists those that flow_run must be given).",
        params: &[],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "flow_run",
        kind: ToolKind::Read,
        description: "Replay a saved flow in a tab. Elements are found again by their role, name and position. Steps are checked and confirmed like your own calls. Stops at the first step that fails and says which; fix the state and continue with from.",
        params: &[
            p("name", "string", "Flow name.", true),
            p(
                "params",
                "object",
                "Parameter values, e.g. {\"query\": \"shoes\"}.",
                false,
            ),
            p(
                "from",
                "integer",
                "Step to start from (1-based, default 1).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "gif_creator",
        kind: ToolKind::Read,
        description: "Record the tab as an animated GIF, e.g. to show the user what you did. start_recording captures the tab a few times a second (unchanged frames are merged); stop_recording stops (recording also stops at the end of your turn and when the user clicks or types in the tab); export writes the GIF to gif/ in the space's working folder; clear discards the frames.",
        params: &[
            p(
                "action",
                "string",
                "\"start_recording\", \"stop_recording\", \"export\" or \"clear\".",
                true,
            ),
            p(
                "filename",
                "string",
                "export: file name (without .gif).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "browser_config",
        kind: ToolKind::Read,
        description: "Read Noctis's version and settings that affect pages and you: content blocking, cookie banner rejection, the space, whether you operate without asking, what is confirmed, and the working folder. Nothing can be changed.",
        params: &[],
        takes_tab: TabParam::None,
    },
    Tool {
        name: "devtools_command",
        kind: ToolKind::Action,
        description: "Send a raw WebKit Web Inspector protocol command to the tab (WebKit's own inspector protocol), e.g. {\"method\": \"Page.getResourceTree\"} or {\"method\": \"CSS.getComputedStyleForNode\", \"params\": {...}}. Returns the command's result. Every command asks the user every time, except a few that only read styles, layers, console messages or the resource tree (CSS.enable, CSS.getAllStyleSheets, CSS.getComputedStyleForNode, CSS.getFontDataForNode, CSS.getInlineStylesForNode, CSS.getMatchedStylesForNode, CSS.getSupportedCSSProperties, Console.enable, LayerTree.enable, LayerTree.layersForNode, LayerTree.reasonsForCompositingLayer, Page.getResourceTree). Page.overrideSetting needs params.setting and is refused for WebSecurityEnabled. Prefer the other tools when they are enough.",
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
        description: "Intercept the tab's requests whose URL matches a regular expression, to test how the page handles an API's responses or errors. At the request stage (default) a rule answers with a fixed response without reaching the network, fails the request (error), or sends it on with changes (modify). At the response stage it replaces the real response after the server has answered, keeping its headers unless given (body or path is required). Any rule can add a delay. Rules stay until removed or cleared, or until the session ends. Adding a rule asks the user every time.",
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
                "body_pattern",
                "string",
                "add: only requests whose body matches this regular expression.",
                false,
            ),
            p(
                "stage",
                "string",
                "add: \"request\" (default) or \"response\".",
                false,
            ),
            p(
                "status",
                "integer",
                "add: HTTP status (default 200, or the real one at the response stage).",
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
                "path",
                "string",
                "add: file in the working folder to use as the response body.",
                false,
            ),
            p(
                "error",
                "string",
                "add: fail the request: \"General\", \"AccessControl\", \"Cancellation\" or \"Timeout\".",
                false,
            ),
            p("block", "boolean", "add: same as error \"General\".", false),
            p(
                "modify",
                "object",
                "add: send the request on with changes: {\"url\", \"method\", \"headers\", \"post_data\"}.",
                false,
            ),
            p(
                "delay_ms",
                "integer",
                "add: wait this long before answering (at most 60000).",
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
        description: "Save the tab's network traffic as a HAR file in the space's working folder (har/). Traffic is recorded from the first time you use the tab with any tool (for a tab you opened with open_tab, from its first load); if this is the first tool you use on the tab, it starts recording, so reproduce the requests (e.g. reload) and call again.",
        params: &[p(
            "filter",
            "string",
            "Only requests whose URL contains this text.",
            false,
        )],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "network_response",
        kind: ToolKind::Read,
        description: "Get recorded requests of the tab in full: request and response headers, request body, status, timing and, with body, the response body. Traffic is recorded from the first time you use the tab with any tool (for a tab you opened with open_tab, from its first load); if this is the first tool you use on the tab, it starts recording, so reproduce the requests (e.g. reload) and call again. Without all or request_id, returns the latest matching request.",
        params: &[
            p(
                "url",
                "string",
                "Only requests whose URL contains this text.",
                false,
            ),
            p(
                "request_id",
                "string",
                "One request, by its request_id.",
                false,
            ),
            p("method", "string", "Only this HTTP method.", false),
            p(
                "all",
                "boolean",
                "Return all matching requests (the last 200).",
                false,
            ),
            p("body", "boolean", "Include response bodies.", false),
            p(
                "max_chars",
                "integer",
                "Maximum characters per body (default 5000, or 2000 with all).",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "devtools_events",
        kind: ToolKind::Read,
        description: "Read Web Inspector protocol events of the domains you sent devtools_command commands to (e.g. after \"Network.enable\" or \"Console.enable\"), newest last. Up to the last 1000 events are kept. Values that may hold page or session data are returned as \"(withheld)\": Network header values other than common harmless ones (content-type, content-length, cache-control, ...), request and response bodies, WebSocket messages and cookies, and stored values, attribute values and text in DOM and DOMStorage events. Read a response with network_response.",
        params: &[
            p(
                "prefix",
                "string",
                "Only events whose name starts with this, e.g. \"Network.\".",
                false,
            ),
            p("limit", "integer", "Maximum events (default 50).", false),
            p(
                "clear",
                "boolean",
                "Forget the events after reading.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "performance",
        kind: ToolKind::Action,
        description: "Measure the tab's performance. metrics: load and paint timings. start / stop: record a timeline (layout, style, paint, scripts, timers) and get a summary by type with the longest records; the records are saved to perf/ in the working folder. heap_snapshot: save a JavaScript heap snapshot to perf/ and summarize it by class (the user is asked every time). gc: run garbage collection.",
        params: &[
            p(
                "action",
                "string",
                "\"metrics\", \"start\", \"stop\", \"heap_snapshot\" or \"gc\".",
                true,
            ),
            p(
                "class_name",
                "string",
                "heap_snapshot: only classes whose name contains this.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "cookies",
        kind: ToolKind::Action,
        description: "Read or change the cookies of the tab's site, including HttpOnly cookies. Only cookies the tab's host is sent can be reached (host-only cookies of the host itself, and cookies of the host or a parent domain set with a leading dot such as .example.com); they belong to the space's profile, so other spaces that share it see the same cookies. The user is asked every time.",
        params: &[
            p(
                "action",
                "string",
                "\"get\", \"set\", \"delete\" or \"clear\" (delete all of the site's cookies).",
                true,
            ),
            p(
                "name",
                "string",
                "get / delete: only the cookie with this name.",
                false,
            ),
            p(
                "cookie",
                "object",
                "set: {\"name\", \"value\", \"domain\", \"path\", \"expires\" (Unix seconds), \"http_only\", \"secure\", \"same_site\" (\"Lax\", \"Strict\" or \"None\")}. domain defaults to the tab's host (a host-only cookie); write .example.com for a cookie of a parent domain; path defaults to /.",
                false,
            ),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "emulate",
        kind: ToolKind::Action,
        description: "Emulate a device or setting in the tab: screen size (a device name or width/height, shown to the user as responsive design mode when the tab is visible), user agent, light/dark appearance, reduced motion, contrast, CSS media, turning JavaScript, images or the cache off, extra request headers, a script run before the page's own scripts, and replacing text on the page. Everything is undone when the session ends, or with reset.",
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
            p(
                "reduced_motion",
                "string",
                "\"reduce\", \"no-preference\" or \"\" (the system's).",
                false,
            ),
            p(
                "contrast",
                "string",
                "\"more\", \"no-preference\" or \"\" (the system's).",
                false,
            ),
            p(
                "javascript",
                "boolean",
                "false turns JavaScript off (applies after a reload).",
                false,
            ),
            p("images", "boolean", "false stops loading images.", false),
            p("cache", "boolean", "false turns the cache off.", false),
            p(
                "extra_headers",
                "object",
                "Headers added to every request ({} removes them).",
                false,
            ),
            p(
                "init_script",
                "string",
                "JavaScript run before the page's scripts on every load from now on, on any site (\"\" removes it). Setting one asks the user every time.",
                false,
            ),
            p(
                "text_replace",
                "object",
                "Replace text on the page now and on every load, on any site, as {\"text or /regex/flags\": \"replacement\"} ({} stops). Setting replacements asks the user every time.",
                false,
            ),
            p("reset", "boolean", "Undo all emulation in the tab.", false),
        ],
        takes_tab: TabParam::Optional,
    },
    Tool {
        name: "handle_dialog",
        kind: ToolKind::Action,
        description: "Answer the alert, confirm or prompt dialog the page in the tab shows. While a dialog is open the page is paused, so other tools on the tab return the dialog's text instead of running, and list_tabs shows it; the user can also answer it on screen. Answering OK to a confirm, or entering text in a prompt, asks the user every time.",
        params: &[
            p(
                "accept",
                "boolean",
                "true presses OK, false presses Cancel (an alert has only OK; either closes it).",
                true,
            ),
            p(
                "text",
                "string",
                "prompt: the text to enter (default: the prompt's default text).",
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
        description: "Open a new background tab. The user's current tab stays in front. Set hidden to keep the tab out of the user's tab list, e.g. to look things up in several pages in parallel without cluttering the sidebar; it works like any other tab, and the user can show it from the agent panel. Close hidden tabs when you no longer need them.",
        params: &[
            p("url", "string", "http or https URL.", true),
            p(
                "hidden",
                "boolean",
                "Open the tab without listing it in the sidebar (default false).",
                false,
            ),
        ],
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
