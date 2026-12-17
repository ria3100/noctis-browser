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
/// Evaluates to whether capturing started now (false if already running).
pub(crate) const CONSOLE_CAPTURE: &str = expression!("console-capture.js");
/// Evaluates to the page's favicon URL.
pub(crate) const FAVICON: &str = expression!("favicon.js");
/// Evaluates to a [`Selection`] as JSON, or null.
pub(crate) const SELECTION: &str = expression!("selection.js");
/// Evaluate to a [`Collected`] as JSON.
pub(crate) const TRANSLATION_COLLECT: &str = expression!("translation-collect.js");
pub(crate) const TRANSLATION_BILINGUAL: &str = expression!("translation-bilingual.js");

/// A call to the agent page helpers (`__noctisAgent.call`).
#[derive(Serialize, TS)]
#[serde(tag = "fn", content = "args", rename_all = "snake_case")]
#[ts(export)]
pub(crate) enum PageCall {
    Snapshot,
    Text {
        max: u32,
    },
    Selection,
    WaitText {
        text: String,
    },
    Settle,
    /// Why an action may be irreversible, if it may.
    Risk {
        tool: String,
        #[serde(rename = "ref")]
        reference: String,
        submit: bool,
    },
    Click {
        #[serde(rename = "ref")]
        reference: String,
    },
    Type {
        #[serde(rename = "ref")]
        reference: String,
        text: String,
        submit: bool,
    },
    PressKey {
        key: String,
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
    },
    Upload {
        #[serde(rename = "ref")]
        reference: String,
        files: Vec<UploadFile>,
    },
}

#[derive(Serialize, TS)]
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

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct Risk {
    pub(crate) reason: Option<RiskReason>,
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
        }
    }
}

#[derive(Deserialize, Serialize, TS)]
#[ts(export)]
pub(crate) struct WaitText {
    pub(crate) found: bool,
    pub(crate) loading: bool,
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
    Reset,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub(crate) struct MockSpec {
    /// Regular expression matched against request URLs.
    pub(crate) url: String,
    pub(crate) method: Option<String>,
    pub(crate) status: Option<u16>,
    pub(crate) content_type: Option<String>,
    pub(crate) headers: std::collections::BTreeMap<String, String>,
    pub(crate) body: Option<String>,
    pub(crate) block: bool,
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

/// Builds the expression that calls the agent page helpers.
pub(crate) fn page_call(call: &PageCall) -> String {
    format!(
        "globalThis.__noctisAgent.call({})",
        serde_json::to_string(call).unwrap_or_default()
    )
}

/// Builds the expression that calls the agent developer tools.
pub(crate) fn devtools_call(call: &DevtoolsCall) -> String {
    format!(
        "window.__noctisDevtools.call({})",
        serde_json::to_string(call).unwrap_or_default()
    )
}
