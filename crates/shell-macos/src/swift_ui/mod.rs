// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Screens built in SwiftUI (`swift/UI`, module `NoctisUI`), shown inside the windows Rust owns.
//! Shown only with `NOCTIS_SWIFT_UI=1`.
//!
//! Rules at the boundary (docs/migration/ARCHITECTURE.md):
//!
//! - Rust sends values. Calls into Swift go through [`defer_to_swift`], which runs them on a later
//!   turn of the main run loop, when no `RefCell` borrow can still be held. The one synchronous
//!   call makes a view, and Swift does not call back into Rust from it except for pure lookups.
//! - Swift sends typed [`Action`]s. `noctis_ui_action` only queues them; they run on a later turn.
//! - A [request](ask) gets exactly one answer. If its view goes away first, it is denied.
//! - Entry points catch panics, which would otherwise abort the app when they leave an
//!   `extern "C"` function. A panicking action is dropped and logged; the app keeps running.

pub(crate) mod contract;
pub(crate) mod general;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::LazyLock;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::NSView;
use objc2_foundation::NSOperationQueue;

pub(crate) use contract::Action;

const ENABLE_ENV: &str = "NOCTIS_SWIFT_UI";

pub(crate) fn enabled() -> bool {
    static ENABLED: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os(ENABLE_ENV).is_some_and(|v| v == "1"));
    *ENABLED
}

/// Identifies one Swift view, so its actions reach its handler and its requests can be denied
/// when it goes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ViewId(u64);

enum Queued {
    Action(ViewId, Action),
    Closed(ViewId),
}

struct Pending {
    view: ViewId,
    answer: Box<dyn FnOnce(Option<u32>)>,
}

type Handler = Rc<dyn Fn(Action)>;

thread_local! {
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static QUEUE: RefCell<VecDeque<Queued>> = const { RefCell::new(VecDeque::new()) };
    static DRAIN_SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static HANDLERS: RefCell<HashMap<ViewId, Handler>> = RefCell::new(HashMap::new());
    static REQUESTS: RefCell<HashMap<u64, Pending>> = RefCell::new(HashMap::new());
    static PINGS: Cell<u64> = const { Cell::new(0) };
}

fn next_id() -> u64 {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// Registers the handler for a new view's actions.
pub(crate) fn register_view(handler: impl Fn(Action) + 'static) -> ViewId {
    let id = ViewId(next_id());
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, Rc::new(handler)));
    id
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used once a Swift screen asks for a confirmation")
)]
/// Asks the user through `view`; `answer` gets the chosen button's index, or `None` when the
/// view went away first. Returns the request's id, to send to Swift with the question.
pub(crate) fn ask(view: ViewId, answer: impl FnOnce(Option<u32>) + 'static) -> u64 {
    let id = next_id();
    REQUESTS.with_borrow_mut(|requests| {
        requests.insert(
            id,
            Pending {
                view,
                answer: Box::new(answer),
            },
        );
    });
    id
}

/// Answers a request once; later answers to the same id are ignored.
fn answer(request: u64, choice: Option<u32>) {
    let pending = REQUESTS.with_borrow_mut(|requests| requests.remove(&request));
    if let Some(pending) = pending {
        (pending.answer)(choice);
    }
}

fn enqueue(item: Queued) {
    QUEUE.with_borrow_mut(|queue| queue.push_back(item));
    // Tests have no main run loop and drain by hand.
    if cfg!(not(test)) && !DRAIN_SCHEDULED.replace(true) {
        on_main_later(|| {
            DRAIN_SCHEDULED.set(false);
            drain();
        });
    }
}

/// Runs the queued actions, each with no borrow of the queue held.
fn drain() {
    while let Some(item) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
        guarded("action", (), || handle(item));
    }
}

fn handle(item: Queued) {
    match item {
        Queued::Action(_, Action::Answer { request, choice }) => answer(request, Some(choice)),
        Queued::Action(_, Action::Ping { .. }) => PINGS.set(PINGS.get() + 1),
        Queued::Action(view, action) => {
            let handler = HANDLERS.with_borrow(|handlers| handlers.get(&view).cloned());
            if let Some(handler) = handler {
                handler(action);
            }
        }
        Queued::Closed(view) => {
            HANDLERS.with_borrow_mut(|handlers| handlers.remove(&view));
            let denied: Vec<u64> = REQUESTS.with_borrow(|requests| {
                requests
                    .iter()
                    .filter(|(_, pending)| pending.view == view)
                    .map(|(id, _)| *id)
                    .collect()
            });
            for request in denied {
                answer(request, None);
            }
        }
    }
}

/// Runs `f`, turning a panic into `fallback` and a log line.
fn guarded<R>(what: &str, fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        eprintln!("swift_ui: a panic in {what} was caught at the boundary");
        fallback
    })
}

fn on_main_later(work: impl FnOnce() + 'static) {
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let Some(work) = work.take() {
            work();
        }
    });
    // SAFETY: Called on the main thread, and the main queue runs the block there, once.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// The only way Rust calls into Swift after a view exists: on a later turn of the main run loop.
pub(crate) fn defer_to_swift(call: impl FnOnce() + 'static) {
    on_main_later(move || guarded("a call into Swift", (), call));
}

mod ffi {
    use std::ffi::c_void;

    unsafe extern "C" {
        pub(super) fn noctis_ui_general_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_update(host: *mut c_void, json: *const u8, len: usize);
        #[cfg(test)]
        pub(super) fn noctis_ui_ping(view: u64, json: *const u8, len: usize);
        #[cfg(test)]
        pub(super) fn noctis_ui_ping_raw(sequence: u64) -> u64;
    }
}

/// A Swift view placed in an AppKit hierarchy.
pub(crate) struct SwiftView {
    pub(crate) view: Retained<NSView>,
}

impl SwiftView {
    /// Sends a new snapshot; Swift applies it on a later turn.
    pub(crate) fn update(&self, snapshot: &impl serde::Serialize) {
        let Ok(json) = serde_json::to_vec(snapshot) else {
            return;
        };
        let view = self.view.clone();
        defer_to_swift(move || {
            // SAFETY: `view` is the host Swift made, kept alive by this closure; `json` outlives
            // the call.
            unsafe {
                ffi::noctis_ui_update(
                    Retained::as_ptr(&view).cast_mut().cast(),
                    json.as_ptr(),
                    json.len(),
                );
            }
        });
    }
}

/// Makes a view from a Swift constructor taking a view id and a JSON snapshot.
fn make_view(
    id: ViewId,
    snapshot: &impl serde::Serialize,
    constructor: unsafe extern "C" fn(u64, *const u8, usize) -> *mut c_void,
) -> Option<SwiftView> {
    let json = serde_json::to_vec(snapshot).ok()?;
    // SAFETY: Swift returns a +1 retained NSView, or null.
    let view = unsafe {
        let raw = constructor(id.0, json.as_ptr(), json.len());
        Retained::from_raw(raw.cast::<NSView>())
    }?;
    Some(SwiftView { view })
}

// Entry points Swift calls (swift/UI/Bridge/noctis_ui.h).

/// Queues an action from view `view`.
///
/// # Safety
///
/// `json` points to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noctis_ui_action(view: u64, json: *const u8, len: usize) {
    guarded("noctis_ui_action", (), || {
        // SAFETY: The caller passes `len` readable bytes.
        let bytes = unsafe { std::slice::from_raw_parts(json, len) };
        match serde_json::from_slice::<Action>(bytes) {
            Ok(action) => enqueue(Queued::Action(ViewId(view), action)),
            Err(error) => eprintln!("swift_ui: unreadable action: {error}"),
        }
    });
}

/// Queues the end of view `view`: its pending requests are denied.
#[unsafe(no_mangle)]
pub extern "C" fn noctis_ui_view_closed(view: u64) {
    guarded("noctis_ui_view_closed", (), || {
        enqueue(Queued::Closed(ViewId(view)));
    });
}

/// The UI string `key` in the app's language, with Fluent arguments from a JSON object. A pure
/// lookup, so Swift may call it at any time. Free the result with `noctis_ui_free_string`.
///
/// # Safety
///
/// `key` is a NUL-terminated string; `args` is null or one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noctis_ui_text(key: *const c_char, args: *const c_char) -> *mut c_char {
    guarded("noctis_ui_text", std::ptr::null_mut(), || {
        // SAFETY: The caller passes NUL-terminated strings.
        let key = unsafe { CStr::from_ptr(key) }.to_string_lossy();
        let args = (!args.is_null())
            .then(|| {
                // SAFETY: As above.
                unsafe { CStr::from_ptr(args) }
                    .to_string_lossy()
                    .into_owned()
            })
            .and_then(|json| {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json).ok()
            });
        let text = match args {
            Some(map) => {
                let mut fluent = fluent_bundle::FluentArgs::new();
                for (name, value) in map {
                    match value {
                        serde_json::Value::Number(n) => {
                            fluent.set(name, n.as_f64().unwrap_or_default());
                        }
                        serde_json::Value::String(s) => fluent.set(name, s),
                        other => fluent.set(name, other.to_string()),
                    }
                }
                crate::i18n::text(&key, Some(&fluent))
            }
            None => crate::i18n::text(&key, None),
        };
        CString::new(text).unwrap_or_default().into_raw()
    })
}

/// Frees a string from `noctis_ui_text`.
///
/// # Safety
///
/// `text` came from `noctis_ui_text` and is freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noctis_ui_free_string(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: The caller passes a string from CString::into_raw, once.
        drop(unsafe { CString::from_raw(text) });
    }
}

/// Answers `noctis_ui_ping_raw`: the cost of a bare C call each way, for comparison.
#[unsafe(no_mangle)]
pub extern "C" fn noctis_ui_pong_raw(sequence: u64) -> u64 {
    sequence + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn queue_from_swift(view: ViewId, action: &Action) {
        let json = serde_json::to_vec(action).unwrap();
        // SAFETY: `json` is readable for its length.
        unsafe { noctis_ui_action(view.0, json.as_ptr(), json.len()) };
    }

    /// Swift calling back while Rust holds a mutable borrow must not reach that borrow.
    #[test]
    fn actions_wait_for_borrows_to_end() {
        let state = Rc::new(RefCell::new(0));
        let seen = state.clone();
        let view = register_view(move |action| {
            if let Action::SetCloseWindowShortcut { on } = action {
                *seen.borrow_mut() = i32::from(on) + 1;
            }
        });
        {
            let _borrowed = state.borrow_mut();
            // What a SwiftUI onChange would do in the middle of a Rust update.
            queue_from_swift(view, &Action::SetCloseWindowShortcut { on: true });
        }
        assert_eq!(*state.borrow(), 0, "the action ran inside the borrow");
        drain();
        assert_eq!(*state.borrow(), 2);
    }

    #[test]
    fn requests_are_answered_once() {
        let view = register_view(|_| {});
        let answers = Rc::new(RefCell::new(Vec::new()));
        let log = answers.clone();
        let request = ask(view, move |choice| log.borrow_mut().push(choice));
        queue_from_swift(view, &Action::Answer { request, choice: 1 });
        queue_from_swift(view, &Action::Answer { request, choice: 0 });
        noctis_ui_view_closed(view.0);
        drain();
        assert_eq!(*answers.borrow(), vec![Some(1)]);
    }

    #[test]
    fn closing_a_view_denies_its_requests() {
        let view = register_view(|_| {});
        let other = register_view(|_| {});
        let answers = Rc::new(RefCell::new(Vec::new()));
        let log = answers.clone();
        ask(view, move |choice| log.borrow_mut().push(("view", choice)));
        let log = answers.clone();
        let kept = ask(other, move |choice| {
            log.borrow_mut().push(("other", choice));
        });
        noctis_ui_view_closed(view.0);
        drain();
        assert_eq!(*answers.borrow(), vec![("view", None)]);
        queue_from_swift(
            other,
            &Action::Answer {
                request: kept,
                choice: 0,
            },
        );
        drain();
        assert_eq!(answers.borrow().len(), 2);
    }

    #[test]
    fn a_panicking_action_is_contained() {
        let view = register_view(|action| {
            assert!(action != Action::ShowTour, "deliberate test panic");
        });
        let after = Rc::new(Cell::new(false));
        let flag = after.clone();
        let next = register_view(move |_| flag.set(true));
        queue_from_swift(view, &Action::ShowTour);
        queue_from_swift(next, &Action::Restart);
        drain();
        assert!(after.get(), "actions after the panic still run");
    }

    #[test]
    fn unreadable_actions_are_dropped() {
        let json = br#"{"type":"noSuchAction"}"#;
        // SAFETY: `json` is readable for its length.
        unsafe { noctis_ui_action(1, json.as_ptr(), json.len()) };
        assert!(QUEUE.with_borrow(VecDeque::is_empty));
    }

    /// One round trip through the JSON contract: Rust encodes a snapshot, Swift decodes it,
    /// encodes an action and hands it back. Compared with a bare C call each way.
    #[test]
    fn round_trip_cost() {
        let snapshot = general::sample_snapshot();
        let json = serde_json::to_vec(&snapshot).unwrap();
        let rounds: u32 = 2000;
        let before = PINGS.get();
        let start = Instant::now();
        for _ in 0..rounds {
            let json = serde_json::to_vec(&snapshot).unwrap();
            // SAFETY: `json` is readable for its length.
            unsafe { ffi::noctis_ui_ping(0, json.as_ptr(), json.len()) };
        }
        let contract = start.elapsed() / rounds;
        drain();
        assert_eq!(PINGS.get() - before, u64::from(rounds));
        let start = Instant::now();
        let mut sequence = 0;
        for _ in 0..rounds {
            // SAFETY: A plain C call.
            sequence = unsafe { ffi::noctis_ui_ping_raw(sequence) };
        }
        let raw = start.elapsed() / rounds;
        assert_eq!(sequence, u64::from(rounds) * 2);
        eprintln!(
            "swift_ui round trip: JSON contract {contract:?} ({} bytes), bare C {raw:?}",
            json.len()
        );
    }
}
