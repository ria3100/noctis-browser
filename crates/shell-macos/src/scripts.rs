// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Scripts injected into web views, built from TypeScript in `js/` (`pnpm build` writes `js/dist/`),
//! and the types passed between Rust and those scripts. `cargo test` exports the types to
//! `js/src/generated/` with ts-rs, so both sides are type-checked against the same definitions.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Wraps a bundle whose default export is the script's result into an expression.
/// Bundles are IIFEs assigned to a `noctisMain` variable, kept local by the arrow function.
macro_rules! expression {
    ($file:literal) => {
        concat!(
            "(() => {\n",
            include_str!(concat!("../js/dist/", $file)),
            "\nreturn noctisMain;\n})()"
        )
    };
}

/// Agent page helpers; installs `globalThis.__noctisAgent` in the agent content world.
pub(crate) const PAGE_AGENT: &str = include_str!("../js/dist/page-agent.js");
/// Agent developer tools; installs `window.__noctisDevtools` in the inspector frontend.
pub(crate) const DEVTOOLS: &str = include_str!("../js/dist/devtools.js");
pub(crate) const COOKIE_CONSENT: &str = include_str!("../js/dist/cookie-consent.js");
pub(crate) const FAVICON_WATCH: &str = include_str!("../js/dist/favicon-watch.js");
pub(crate) const PASSWORD_WATCH: &str = include_str!("../js/dist/password-watch.js");
/// Evaluates to the page's favicon URL.
pub(crate) const FAVICON: &str = expression!("favicon.js");
/// Evaluates to whether there was a video to toggle Picture in Picture for.
pub(crate) const PICTURE_IN_PICTURE: &str = expression!("picture-in-picture.js");
/// Evaluates to a [`Selection`] as JSON, or null.
pub(crate) const SELECTION: &str = expression!("selection.js");
/// Evaluate to a [`Collected`] as JSON.
pub(crate) const TRANSLATION_COLLECT: &str = expression!("translation-collect.js");
pub(crate) const TRANSLATION_BILINGUAL: &str = expression!("translation-bilingual.js");
/// Evaluates to a short sample of the page's text, for telling its language.
pub(crate) const PAGE_TEXT_SAMPLE: &str = expression!("page-text-sample.js");
/// Evaluates to whether the page shows nothing yet.
pub(crate) const PAGE_IS_BLANK: &str = expression!("page-is-blank.js");
/// The body of an async function that returns true once the page shows something, or false when it
/// is time to look at the page itself.
pub(crate) const WAIT_UNTIL_PAGE_FILLED: &str =
    concat!("return ", expression!("page-filled.js"), ";");
/// The downloads page (`noctis://downloads`); installs `window.__noctisDownloads`.
pub(crate) const DOWNLOADS_PAGE: &str = include_str!("../js/dist/downloads-page.js");

/// A call to the agent page helpers (`__noctisAgent.call`).
#[derive(Clone, Serialize, TS)]
#[serde(tag = "fn", content = "args", rename_all = "snake_case")]
#[ts(export)]
pub(crate) enum PageCall {
    Snapshot,
    Text {
        max: u32,
    },
    Selection,
    /// Whether every given condition holds.
    WaitFor(WaitCondition),
    Settle,
    /// Why an action may be irreversible, if it may.
    Risk {
        tool: String,
        #[serde(rename = "ref")]
        reference: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
        submit: bool,
        /// The key of a press_key call.
        key: Option<String>,
    },
    Click {
        #[serde(rename = "ref")]
        reference: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
        button: String,
        count: u32,
        modifiers: String,
    },
    Hover {
        #[serde(rename = "ref")]
        reference: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
    },
    Drag {
        #[serde(rename = "ref")]
        reference: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
        to_ref: Option<String>,
        to_x: Option<f64>,
        to_y: Option<f64>,
        modifiers: String,
    },
    /// Scrolls the element (or point) into view and returns a [`PagePoint`] for native input.
    Point {
        #[serde(rename = "ref")]
        reference: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
    },
    /// The start and end of a drag, as [`DragPoints`].
    DragPoints {
        #[serde(rename = "ref")]
        reference: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
        to_ref: Option<String>,
        to_x: Option<f64>,
        to_y: Option<f64>,
    },
    /// Focuses a text field for native typing; whether it took focus.
    FocusText {
        #[serde(rename = "ref")]
        reference: String,
    },
    /// Whether focus is still in the text field, with nothing focused in a frame.
    Focused {
        #[serde(rename = "ref")]
        reference: String,
    },
    /// Whether a text field now holds exactly `text`.
    Typed {
        #[serde(rename = "ref")]
        reference: String,
        text: String,
    },
    /// This frame's viewport size and URL ([`FrameSize`]).
    FrameSize,
    /// Where the frame elements in this document show their frames ([`FrameBoxes`]).
    FrameBoxes,
    /// Scrolls the element into view and returns its [`Rect`].
    Rect {
        #[serde(rename = "ref")]
        reference: Option<String>,
        selector: Option<String>,
    },
    /// Load and paint timings of the page.
    Metrics,
    /// Whether the element under the pointer is `container` (or the ref's element) or inside it:
    /// the deepest hovered element once a real move with more than `moves` moves arrived, else
    /// the topmost element at `x`, `y` ([`UnderPointer`]).
    UnderPointer {
        #[serde(rename = "ref")]
        reference: Option<String>,
        container: Option<String>,
        x: f64,
        y: f64,
        moves: u32,
    },
    /// Hides the text of secret fields other than passwords for an agent's screenshot; returns
    /// how many.
    MaskSecrets,
    /// Shows the text hidden by [`PageCall::MaskSecrets`] again.
    UnmaskSecrets,
    /// A [`Locator`] for an element, to find it again later.
    Locate {
        #[serde(rename = "ref")]
        reference: String,
    },
    /// The ref of the element a [`Locator`] describes.
    Resolve {
        locator: Locator,
    },
    /// Drops a file onto an element.
    Drop {
        #[serde(rename = "ref")]
        reference: String,
        file: UploadFile,
    },
    Type {
        #[serde(rename = "ref")]
        reference: String,
        text: String,
        submit: bool,
    },
    PressKey {
        key: String,
        modifiers: String,
    },
    Select {
        #[serde(rename = "ref")]
        reference: String,
        value: String,
    },
    Scroll {
        direction: String,
        #[serde(rename = "ref")]
        reference: Option<String>,
    },
    Html {
        #[serde(rename = "ref")]
        reference: Option<String>,
        selector: Option<String>,
        offset: u32,
        max: u32,
    },
    Find {
        selector: String,
        limit: u32,
    },
    /// HTML text with the values of secret fields replaced.
    SafeSource {
        text: String,
    },
    Inspect {
        #[serde(rename = "ref")]
        reference: Option<String>,
        selector: Option<String>,
        styles: Vec<String>,
    },
    Network {
        filter: Option<String>,
        #[serde(rename = "type")]
        kind: Option<String>,
        limit: u32,
    },
    Request {
        url: String,
        method: String,
        headers: std::collections::BTreeMap<String, String>,
        body: Option<String>,
        max: u32,
        /// Follow redirects; otherwise a redirect is reported as `redirect_blocked`.
        follow: bool,
    },
    Upload {
        #[serde(rename = "ref")]
        reference: String,
        files: Vec<UploadFile>,
    },
}

#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub(crate) struct UploadFile {
    pub(crate) name: String,
    #[serde(rename = "type")]
    pub(crate) mime: String,
    /// Base64.
    pub(crate) data: String,
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Snapshot {
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) outline: String,
}

/// Result of an action; actions may add more fields.
#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct ActionDone {
    pub(crate) done: String,
}

/// A point in the viewport, in CSS pixels, for native input.
#[derive(Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct PagePoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
    /// How to name the target in the result (the ref or the point).
    pub(crate) label: String,
    /// Viewport width in CSS pixels, to convert to view coordinates.
    pub(crate) viewport: f64,
    /// False where native events would open on-screen UI (pickers) or hit another element.
    pub(crate) native: bool,
    /// Ref of the element the point reaches.
    pub(crate) target: Option<String>,
    /// How many real pointer moves the document has seen, to tell when a native move arrived.
    #[serde(default)]
    pub(crate) moves: u32,
    /// The point in its own document's viewport, before it is placed in the top-level one.
    #[serde(skip)]
    #[ts(skip)]
    pub(crate) local: (f64, f64),
}

/// Whether the pointer is still over the approved element ([`PageCall::UnderPointer`]).
#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct UnderPointer {
    /// Whether a real pointer move has reached the document since the point was resolved.
    pub(crate) moved: bool,
    pub(crate) same: bool,
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct DragPoints {
    pub(crate) from: PagePoint,
    pub(crate) to: PagePoint,
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct FrameSize {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) url: String,
}

/// The content box of a frame element, in the document's viewport CSS pixels.
#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct FrameBox {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) src: String,
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct FrameBoxes {
    /// The document's viewport width in CSS pixels.
    pub(crate) viewport: f64,
    pub(crate) frames: Vec<FrameBox>,
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Risk {
    pub(crate) reason: Option<RiskReason>,
    /// Ref of the element the action would reach, compared again before acting.
    pub(crate) target: Option<String>,
}

/// Why an action may be irreversible.
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub(crate) enum RiskReason {
    PasswordInput,
    CardInput,
    PasswordForm,
    CardForm,
    /// Submitting a form whose submit button reads like a purchase, deletion, etc.
    RiskyForm {
        label: String,
    },
    /// Pressing a button that reads like a purchase, deletion, etc.
    RiskyButton {
        label: String,
    },
    /// Clicking or pressing Enter inside a frame by position, where the element is not checked
    /// (refs into frames are checked inside the frame).
    Frame,
}

impl RiskReason {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::PasswordInput => tr!("agent-risk-password-input"),
            Self::CardInput => tr!("agent-risk-card-input"),
            Self::PasswordForm => tr!("agent-risk-password-form"),
            Self::CardForm => tr!("agent-risk-card-form"),
            Self::RiskyForm { label } => tr!("agent-risk-form", label = label.as_str()),
            Self::RiskyButton { label } => tr!("agent-risk-button", label = label.as_str()),
            Self::Frame => tr!("agent-risk-frame"),
        }
    }
}

/// Conditions for `wait_for`; absent ones are not checked.
#[derive(Clone, Serialize, TS)]
#[ts(export)]
pub(crate) struct WaitCondition {
    pub(crate) text: Option<String>,
    pub(crate) selector: Option<String>,
    pub(crate) role: Option<String>,
    pub(crate) name: Option<String>,
    /// Part of the URL, or a regular expression between slashes.
    pub(crate) url: Option<String>,
    /// "visible", "hidden" or "enabled".
    pub(crate) state: String,
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct WaitState {
    pub(crate) matched: bool,
}

/// How a recorded flow finds an element again.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Locator {
    pub(crate) role: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) selector: Option<String>,
    pub(crate) text: Option<String>,
}

/// An element's rect in viewport CSS pixels.
#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// A call to the agent developer tools (`__noctisDevtools.call`).
#[derive(Serialize, TS)]
#[serde(tag = "fn", content = "args", rename_all = "snake_case")]
#[ts(export)]
pub(crate) enum DevtoolsCall {
    Ready,
    Command {
        method: String,
        #[ts(type = "Record<string, unknown>")]
        params: Value,
    },
    AddMock(MockSpec),
    RemoveMock {
        id: String,
    },
    ListMocks,
    ClearMocks,
    Har {
        filter: Option<String>,
    },
    Appearance(Appearance),
    Overrides(Overrides),
    /// Inspector events of domains the agent sent commands to.
    Events {
        prefix: Option<String>,
        limit: u32,
        clear: bool,
    },
    TimelineStart,
    /// Stops the timeline; returns a summary and the records as JSON text.
    TimelineStop,
    /// Returns a summary by class and the snapshot as JSON text.
    HeapSnapshot {
        class_name: Option<String>,
    },
    Gc,
    Responses(ResponseQuery),
    /// Starts keeping the page's console messages, including those logged before.
    Attach,
    /// Console messages kept since attaching, across navigations.
    Console {
        clear: bool,
    },
    /// The CSS rules matching an element of the main frame, and the inherited ones.
    MatchedStyles(StyleQuery),
    Reset,
}

/// The element whose matched styles are read, found by the page script.
#[derive(Serialize, TS)]
#[ts(export)]
pub(crate) struct StyleQuery {
    /// A selector that matches only the element, from the document root.
    pub(crate) path: String,
    /// Descriptions of the element's ancestors, parent first.
    pub(crate) ancestors: Vec<String>,
    /// Leave out rules whose selectors test the value attribute (see `checkSelector`).
    pub(crate) hide_value_rules: bool,
}

/// Which recorded requests network_response returns.
#[derive(Serialize, TS)]
#[ts(export)]
pub(crate) struct ResponseQuery {
    pub(crate) url: Option<String>,
    pub(crate) request_id: Option<String>,
    pub(crate) method: Option<String>,
    pub(crate) all: bool,
    pub(crate) body: bool,
    pub(crate) max_chars: u32,
}

/// Page settings emulate changes; each field: absent leaves it, null restores the default.
#[derive(Default, Serialize, TS)]
#[ts(export)]
#[expect(
    clippy::option_option,
    reason = "absent and null mean different things to the script"
)]
pub(crate) struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) reduced_motion: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) contrast: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) javascript: Option<Option<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) images: Option<Option<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) cache: Option<Option<bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) extra_headers: Option<Option<std::collections::BTreeMap<String, String>>>,
    /// Runs before the page's scripts on every load.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) init_script: Option<Option<String>>,
    /// Pairs of text (or /regex/flags) and replacement, applied now and on every load.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) text_replace: Option<Option<Vec<(String, String)>>>,
}

impl Overrides {
    /// Restores every setting to the default.
    pub(crate) fn cleared() -> Self {
        Self {
            reduced_motion: Some(None),
            contrast: Some(None),
            javascript: Some(None),
            images: Some(None),
            cache: Some(None),
            extra_headers: Some(None),
            init_script: Some(None),
            text_replace: Some(None),
        }
    }
}

#[derive(Serialize, TS)]
#[ts(export)]
pub(crate) struct MockSpec {
    /// Regular expression matched against request URLs.
    pub(crate) url: String,
    pub(crate) method: Option<String>,
    /// Regular expression matched against the request body.
    pub(crate) body_pattern: Option<String>,
    /// "request" (default) or "response".
    pub(crate) stage: Option<String>,
    pub(crate) status: Option<u16>,
    pub(crate) content_type: Option<String>,
    pub(crate) headers: std::collections::BTreeMap<String, String>,
    pub(crate) body: Option<String>,
    pub(crate) body_base64: Option<String>,
    /// Fails the request with this error type (General, AccessControl, Cancellation, Timeout).
    pub(crate) error: Option<String>,
    /// Sends the request on with these changes instead of answering it.
    pub(crate) modify: Option<MockModify>,
    pub(crate) delay_ms: u32,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub(crate) struct MockModify {
    pub(crate) url: Option<String>,
    pub(crate) method: Option<String>,
    pub(crate) headers: Option<std::collections::BTreeMap<String, String>>,
    pub(crate) post_data: Option<String>,
}

/// Each field: absent leaves the setting unchanged, null restores the default.
#[derive(Serialize, TS)]
#[ts(export)]
#[expect(
    clippy::option_option,
    reason = "absent and null mean different things to the script"
)]
pub(crate) struct Appearance {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) color_scheme: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional = nullable)]
    pub(crate) media: Option<Option<String>>,
}

/// Text collected for translation: texts and the paragraph index of each.
#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Collected {
    pub(crate) texts: Vec<String>,
    pub(crate) paragraphs: Vec<u32>,
}

/// Selected text and its rect in viewport CSS pixels.
#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Selection {
    pub(crate) text: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

/// Builds the expression that calls the agent page helpers with a serialized [`PageCall`].
pub(crate) fn page_call_value(call: &serde_json::Value) -> String {
    format!("globalThis.__noctisAgent.call({call})")
}

/// Builds the expression that calls the agent developer tools.
pub(crate) fn devtools_call(call: &DevtoolsCall) -> String {
    format!(
        "window.__noctisDevtools.call({})",
        serde_json::to_string(call).unwrap_or_default()
    )
}

/// Everything the downloads page shows, sent whole on every change.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct DownloadsPage {
    pub(crate) strings: DownloadsStrings,
    /// Newest first.
    pub(crate) items: Vec<DownloadsItem>,
}

/// UI strings of the downloads page.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub(crate) struct DownloadsStrings {
    pub(crate) title: String,
    pub(crate) search: String,
    pub(crate) clear_all: String,
    pub(crate) empty: String,
    pub(crate) no_match: String,
    pub(crate) show_in_finder: String,
    pub(crate) cancel: String,
    pub(crate) pause: String,
    pub(crate) resume: String,
    pub(crate) retry: String,
    pub(crate) remove: String,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags the page reads to pick a row's buttons"
)]
pub(crate) struct DownloadsItem {
    #[ts(type = "number")]
    pub(crate) id: u64,
    pub(crate) name: String,
    /// Where the file came from; may be empty.
    pub(crate) url: String,
    /// Size, progress or what went wrong.
    pub(crate) status: String,
    /// Day heading such as "Today".
    pub(crate) day: String,
    /// URL of the file icon.
    pub(crate) icon: String,
    /// 0–1 while running with a known size.
    #[ts(optional = nullable)]
    pub(crate) progress: Option<f64>,
    pub(crate) running: bool,
    /// Stopped with what it received kept, so it can be resumed.
    pub(crate) paused: bool,
    /// Failed and can be started again.
    pub(crate) retryable: bool,
    /// The file exists and can be opened or shown in Finder.
    pub(crate) available: bool,
}

/// A message from the downloads page (posted as JSON to the `noctisDownloads` handler).
#[derive(Deserialize, TS)]
#[serde(tag = "action", rename_all = "camelCase")]
#[ts(export)]
pub(crate) enum DownloadsMessage {
    /// The page has loaded and wants the current state.
    Ready,
    Open {
        #[ts(type = "number")]
        id: u64,
    },
    Reveal {
        #[ts(type = "number")]
        id: u64,
    },
    Cancel {
        #[ts(type = "number")]
        id: u64,
    },
    Pause {
        #[ts(type = "number")]
        id: u64,
    },
    Resume {
        #[ts(type = "number")]
        id: u64,
    },
    Retry {
        #[ts(type = "number")]
        id: u64,
    },
    Remove {
        #[ts(type = "number")]
        id: u64,
    },
    /// Opens the page the file came from in a new tab.
    OpenSource {
        #[ts(type = "number")]
        id: u64,
    },
    Clear,
}

/// Builds the expression that shows `page` on the downloads page.
pub(crate) fn downloads_render(page: &DownloadsPage) -> String {
    format!(
        "window.__noctisDownloads?.render({})",
        serde_json::to_string(page).unwrap_or_default()
    )
}
