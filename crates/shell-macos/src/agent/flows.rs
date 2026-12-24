// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Flows: an agent records its page actions (flow_start, flow_save) and replays them later
//! without the model (flow_run). Flows are JSON files in flows/ in the space's working folder.
//!
//! Element refs do not survive a reload, so each recorded step keeps a [`Locator`] for its
//! elements, and replay finds them again. Replayed steps go through the usual confirmations.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use noctis_agent::mcp::Content;
use objc2::rc::Retained;
use objc2_web_kit::WKWebView;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::SessionId;
use super::exec::{Call, decode, run_page_function};
use crate::scripts::{Locator, PageCall};
use crate::window::{AgentTab, WindowController};

const FLOW_FOLDER: &str = "flows";

/// Steps kept per recording.
const MAX_STEPS: usize = 200;

/// Tools whose successful calls are recorded.
const RECORDED: [&str; 15] = [
    "click",
    "hover",
    "drag",
    "type",
    "press_key",
    "select_option",
    "scroll",
    "navigate",
    "back",
    "forward",
    "reload",
    "wait_for",
    "upload_file",
    "upload_image",
    "run_javascript",
];

/// Arguments that hold element refs, and where their locators are kept while the call runs.
const REF_ARGUMENTS: [(&str, &str); 2] = [("ref", "__locator"), ("to_ref", "__to_locator")];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Step {
    tool: String,
    arguments: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    locator: Option<Locator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to_locator: Option<Locator>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Parameter {
    /// 1-based.
    step: usize,
    field: String,
    default: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Flow {
    name: String,
    #[serde(default)]
    params: HashMap<String, Parameter>,
    steps: Vec<Step>,
}

thread_local! {
    static RECORDING: RefCell<HashMap<SessionId, Vec<Step>>> = RefCell::new(HashMap::new());
}

pub(super) fn release(session: SessionId) {
    RECORDING.with(|all| all.borrow_mut().remove(&session));
}

fn recording(session: SessionId) -> bool {
    RECORDING.with(|all| all.borrow().contains_key(&session))
}

/// The argument a parameter replaces, per tool.
fn parameter_field(tool: &str) -> Option<&'static str> {
    match tool {
        "type" | "wait_for" => Some("text"),
        "navigate" => Some("url"),
        "select_option" => Some("value"),
        "press_key" => Some("key"),
        "run_javascript" => Some("code"),
        _ => None,
    }
}

/// Before an action runs while recording: adds locators for its element refs, then calls `next`.
pub(super) fn with_locators(
    mut call: Call,
    key: u64,
    web_view: Retained<WKWebView>,
    next: fn(Call, u64),
) {
    if !recording(call.session) || !RECORDED.contains(&call.tool.as_str()) {
        return next(call, key);
    }
    let Some((argument, slot)) = REF_ARGUMENTS.iter().find(|(argument, slot)| {
        call.arguments[*argument].is_string() && call.arguments[*slot].is_null()
    }) else {
        return next(call, key);
    };
    let reference = call.arguments[*argument]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let slot = *slot;
    let target = web_view.clone();
    run_page_function(&target, &PageCall::Locate { reference }, move |result| {
        // Without a locator the step still replays with its ref, which may fail later.
        let locator = result.and_then(decode::<Locator>).ok();
        call.arguments[slot] = serde_json::to_value(locator).unwrap_or(Value::Bool(false));
        with_locators(call, key, web_view, next);
    });
}

/// After any call: records it if the session is recording and it succeeded.
pub(super) fn record(session: SessionId, tool: &str, arguments: &Value, ok: bool) {
    if !ok || !RECORDED.contains(&tool) || arguments["__replay"] == true {
        return;
    }
    RECORDING.with(|all| {
        let mut all = all.borrow_mut();
        let Some(steps) = all.get_mut(&session) else {
            return;
        };
        if steps.len() >= MAX_STEPS {
            return;
        }
        let mut arguments = arguments.as_object().cloned().unwrap_or_default();
        let locator = take_locator(&mut arguments, "__locator");
        let to_locator = take_locator(&mut arguments, "__to_locator");
        arguments.remove("tab");
        arguments.retain(|name, _| !name.starts_with("__"));
        steps.push(Step {
            tool: tool.to_owned(),
            arguments,
            locator,
            to_locator,
        });
    });
}

fn take_locator(arguments: &mut Map<String, Value>, slot: &str) -> Option<Locator> {
    arguments
        .remove(slot)
        .and_then(|value| serde_json::from_value(value).ok())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn flow_path(call: &Call, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err("name may contain only letters, digits, - and _ (at most 64)".into());
    }
    Ok(super::requests::work_folder(call)?
        .join(FLOW_FOLDER)
        .join(format!("{name}.json")))
}

/// flow_start, flow_save and flow_list.
pub(super) fn handle(call: Call) {
    let session = call.session;
    let tool = call.tool.clone();
    match tool.as_str() {
        "flow_start" => {
            let restarted =
                RECORDING.with(|all| all.borrow_mut().insert(session, Vec::new()).is_some());
            call.text(&json!({
                "recording": true,
                "message": if restarted {
                    "Started a new recording; the previous unsaved steps were discarded."
                } else {
                    "Recording your page actions. Do the task, then call flow_save."
                },
            }));
        }
        "flow_save" => save(call),
        "flow_list" => list(call),
        other => call.finish(Err(format!("unknown tool {other}"))),
    }
}

fn save(call: Call) {
    let name = call.arguments["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let path = match flow_path(&call, &name) {
        Ok(path) => path,
        Err(message) => return call.finish(Err(message)),
    };
    let Some(steps) = RECORDING.with(|all| all.borrow().get(&call.session).cloned()) else {
        return call.finish(Err("not recording; call flow_start first".into()));
    };
    if steps.is_empty() {
        return call.finish(Err("no actions were recorded yet".into()));
    }
    let mut params = HashMap::new();
    if let Some(map) = call.arguments["params"].as_object().cloned() {
        for (param, number) in &map {
            let step = number
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0);
            let Some(recorded) = step.checked_sub(1).and_then(|i| steps.get(i)) else {
                return call.finish(Err(format!(
                    "params.{param}: step {number} does not exist (1 to {})",
                    steps.len()
                )));
            };
            let Some(field) = parameter_field(&recorded.tool) else {
                return call.finish(Err(format!(
                    "params.{param}: step {step} ({}) has no value to replace",
                    recorded.tool
                )));
            };
            params.insert(
                param.to_owned(),
                Parameter {
                    step,
                    field: field.to_owned(),
                    default: recorded
                        .arguments
                        .get(field)
                        .cloned()
                        .unwrap_or(Value::Null),
                },
            );
        }
    }
    let flow = Flow {
        name: name.clone(),
        params,
        steps,
    };
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            std::fs::write(
                &path,
                serde_json::to_string_pretty(&flow).unwrap_or_default(),
            )
        });
    if let Err(error) = written {
        return call.finish(Err(format!("cannot write {}: {error}", path.display())));
    }
    RECORDING.with(|all| all.borrow_mut().remove(&call.session));
    call.text(&json!({
        "saved": path.display().to_string(),
        "steps": flow.steps.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s.tool)).collect::<Vec<_>>(),
        "params": flow.params.keys().collect::<Vec<_>>(),
    }));
}

fn list(call: Call) {
    let folder = match super::requests::work_folder(&call) {
        Ok(folder) => folder.join(FLOW_FOLDER),
        Err(message) => return call.finish(Err(message)),
    };
    let mut flows = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            if let Ok(flow) = serde_json::from_str::<Flow>(&text) {
                let params: Map<String, Value> = flow
                    .params
                    .iter()
                    .map(|(name, p)| (name.clone(), p.default.clone()))
                    .collect();
                flows.push(json!({
                    "name": flow.name,
                    "steps": flow.steps.len(),
                    "params": params,
                }));
            }
        }
    }
    flows.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let active = recording(call.session);
    call.text(&json!({ "flows": flows, "recording": active }));
}

/// flow_run: replays a flow in the tab, stopping at the first failure.
#[expect(
    clippy::needless_pass_by_value,
    reason = "matches the function signature with_tab expects"
)]
pub(super) fn run(call: Call, _controller: &WindowController, tab: AgentTab) {
    let name = call.arguments["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let flow = match flow_path(&call, &name).and_then(|path| {
        let text = std::fs::read_to_string(&path)
            .map_err(|_| format!("no flow named {name}; see flow_list"))?;
        serde_json::from_str::<Flow>(&text).map_err(|e| format!("the flow file is broken: {e}"))
    }) {
        Ok(flow) => flow,
        Err(message) => return call.finish(Err(message)),
    };
    let mut steps = flow.steps.clone();
    let given = call.arguments["params"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (param, value) in &given {
        let Some(parameter) = flow.params.get(param) else {
            return call.finish(Err(format!(
                "the flow has no parameter {param} (it has: {})",
                flow.params.keys().cloned().collect::<Vec<_>>().join(", ")
            )));
        };
        if let Some(step) = parameter
            .step
            .checked_sub(1)
            .and_then(|index| steps.get_mut(index))
        {
            step.arguments
                .insert(parameter.field.clone(), value.clone());
        }
    }
    let from = super::exec::number(&call.arguments["from"], 1).max(1) as usize;
    if from > steps.len() {
        return call.finish(Err(format!("from must be 1 to {}", steps.len())));
    }
    let handle = call.arguments["tab"].as_str().map(str::to_owned);
    let queue: VecDeque<(usize, Step)> = steps
        .into_iter()
        .enumerate()
        .skip(from - 1)
        .map(|(i, s)| (i + 1, s))
        .collect();
    let web_view = tab.web_view.clone();
    next_step(call, handle, web_view, queue, Vec::new());
}

fn next_step(
    call: Call,
    handle: Option<String>,
    web_view: Retained<WKWebView>,
    mut queue: VecDeque<(usize, Step)>,
    mut done: Vec<Value>,
) {
    let Some((number, step)) = queue.pop_front() else {
        return call.text(&json!({ "completed": true, "steps": done }));
    };
    resolve_locators(web_view.clone(), step.clone(), move |arguments| {
        let mut arguments = match arguments {
            Ok(arguments) => arguments,
            Err(message) => return stop(call, number, &step.tool, &message, &done),
        };
        if let Some(handle) = &handle {
            arguments.insert("tab".into(), json!(handle));
        }
        arguments.insert("__replay".into(), json!(true));
        let session = call.session;
        let tool = step.tool.clone();
        let inner = Call::nested(
            (session, call.connection),
            tool.clone(),
            Value::Object(arguments),
            Box::new(move |text| {
                let (contents, failed) = super::requests::parse_tool_result(&text);
                if failed {
                    let message = contents
                        .iter()
                        .find_map(|c| match c {
                            Content::Text(t) => Some(t.clone()),
                            Content::Jpeg(_) => None,
                        })
                        .unwrap_or_default();
                    return stop(call, number, &tool, &message, &done);
                }
                done.push(json!(format!("{number}. {tool}: done")));
                next_step(call, handle, web_view, queue, done);
            }),
        );
        super::exec::run(inner);
    });
}

fn stop(call: Call, number: usize, tool: &str, message: &str, done: &[Value]) {
    call.finish(Err(format!(
        "the flow stopped at step {number} ({tool}): {message}\nCompleted before it: {}\nFix the page state and call flow_run again with from {number}, or do the step yourself.",
        serde_json::to_string(&done).unwrap_or_default()
    )));
}

/// The step's arguments with fresh refs for its locators.
fn resolve_locators(
    web_view: Retained<WKWebView>,
    step: Step,
    done: impl FnOnce(Result<Map<String, Value>, String>) + 'static,
) {
    let mut pending: Vec<(&'static str, Locator)> = Vec::new();
    if let Some(locator) = step.locator {
        pending.push(("ref", locator));
    }
    if let Some(locator) = step.to_locator {
        pending.push(("to_ref", locator));
    }
    resolve_next(web_view, step.arguments, pending, Box::new(done));
}

type ArgumentsDone = Box<dyn FnOnce(Result<Map<String, Value>, String>)>;

fn resolve_next(
    web_view: Retained<WKWebView>,
    mut arguments: Map<String, Value>,
    mut pending: Vec<(&'static str, Locator)>,
    done: ArgumentsDone,
) {
    let Some((argument, locator)) = pending.pop() else {
        return done(Ok(arguments));
    };
    // Wait for loading first: the previous step may have started a navigation.
    super::exec::when_loaded(web_view, super::exec::LOAD_TIMEOUT, move |web_view| {
        let target = web_view.clone();
        run_page_function(
            &target,
            &PageCall::Resolve { locator },
            move |result| match result.and_then(decode::<String>) {
                Ok(reference) => {
                    arguments.insert(argument.into(), json!(reference));
                    resolve_next(web_view, arguments, pending, done);
                }
                Err(message) => done(Err(message)),
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_file_safe() {
        assert!(valid_name("search-orders_2"));
        assert!(!valid_name("../x"));
        assert!(!valid_name(""));
        assert!(!valid_name("a b"));
    }

    #[test]
    fn flows_round_trip() {
        let flow = Flow {
            name: "f".into(),
            params: HashMap::from([(
                "q".into(),
                Parameter {
                    step: 1,
                    field: "text".into(),
                    default: json!("shoes"),
                },
            )]),
            steps: vec![Step {
                tool: "type".into(),
                arguments: json!({ "text": "shoes", "ref": "e3" })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                locator: Some(Locator {
                    role: Some("searchbox".into()),
                    name: Some("Search".into()),
                    selector: Some("#q".into()),
                    text: None,
                }),
                to_locator: None,
            }],
        };
        let text = serde_json::to_string(&flow).expect("serialize");
        let back: Flow = serde_json::from_str(&text).expect("parse");
        assert_eq!(back.steps[0].locator, flow.steps[0].locator);
        assert_eq!(back.params["q"].default, json!("shoes"));
    }
}
