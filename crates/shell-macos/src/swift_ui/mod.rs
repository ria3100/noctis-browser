// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Screens built in SwiftUI (`swift/UI`, module `NoctisUI`), shown inside the windows Rust owns.
//!
//! Rules at the boundary (docs/ARCHITECTURE.md):
//!
//! - Rust sends values. Calls into Swift go through [`defer_to_swift`], which runs them on a later
//!   turn of the main run loop, when no `RefCell` borrow can still be held. The one synchronous
//!   call makes a view, and Swift does not call back into Rust from it except for pure lookups.
//! - Swift sends typed [`Action`]s. `noctis_ui_action` only queues them; they run on a later turn.
//! - Queued work runs in every common run loop mode, so it keeps going inside a modal alert, menu
//!   tracking or a live resize that an earlier action started (the main operation queue would wait
//!   for those to end). Work runs in the order it was queued, each item once.
//! - A [request](ask) gets exactly one answer, only from the view it was asked through. Rust closes
//!   a view ([`close_view`], or dropping its [`SwiftView`]) when what it showed goes away; its
//!   requests are then denied. Swift reporting the view gone is the last resort.
//! - Entry points catch panics, which would otherwise abort the app when they leave an
//!   `extern "C"` function. A panicking action is dropped and logged; the app keeps running.

pub(crate) mod contract;
pub(crate) mod settings;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::NSTextField;
use objc2_app_kit::NSView;
use objc2_core_foundation::{CFRunLoop, kCFRunLoopCommonModes};

pub(crate) use contract::Action;
use contract::Command;

use crate::window::WindowController;

/// Identifies one Swift view, so its actions reach its handler and its requests can be denied
/// when it goes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ViewId(u64);

enum Queued {
    Action(ViewId, Action),
    Closed(ViewId),
    Cancelled(u64),
    Call(Box<dyn FnOnce()>),
}

struct Pending {
    view: ViewId,
    answer: Box<dyn FnOnce(Option<Answered>)>,
}

/// How a request was answered: the chosen button, and a value for each item of its form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Answered {
    pub(crate) choice: u32,
    pub(crate) values: Vec<String>,
}

type Handler = Rc<dyn Fn(Action)>;

/// Where a view's `Action::Run` commands go: the window that holds the view, held weakly, so a
/// command queued before the window closed, or while another window came to the front, runs in
/// that window or not at all.
#[derive(Clone)]
pub(crate) struct CommandOwner(Rc<dyn Fn(Command)>);

impl CommandOwner {
    pub(crate) fn window(window: &WindowController) -> Self {
        let window = objc2::rc::Weak::from(window);
        Self(Rc::new(move |command| {
            if let Some(window) = window.load() {
                window.perform(command);
            }
        }))
    }

    /// For screens outside a browser window (the tour), which run no commands.
    pub(crate) fn nowhere() -> Self {
        Self(Rc::new(|_| {}))
    }

    /// For tests: commands go to `run`.
    #[cfg(test)]
    fn new(run: impl Fn(Command) + 'static) -> Self {
        Self(Rc::new(run))
    }
}

thread_local! {
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    static QUEUE: RefCell<VecDeque<Queued>> = const { RefCell::new(VecDeque::new()) };
    static DRAIN_SCHEDULED: Cell<bool> = const { Cell::new(false) };
    static HANDLERS: RefCell<HashMap<ViewId, Handler>> = RefCell::new(HashMap::new());
    static OWNERS: RefCell<HashMap<ViewId, CommandOwner>> = RefCell::new(HashMap::new());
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

/// Registers a new view held by `owner`, which runs its commands, and the handler for its other
/// actions.
pub(crate) fn register_view(owner: CommandOwner, handler: impl Fn(Action) + 'static) -> ViewId {
    let id = ViewId(next_id());
    HANDLERS.with_borrow_mut(|handlers| handlers.insert(id, Rc::new(handler)));
    OWNERS.with_borrow_mut(|owners| owners.insert(id, owner));
    id
}

/// Asks the user through `view`; `answer` gets the answer, or `None` when the view went away or
/// the request was withdrawn first. Returns the request's id, to send to Swift with the question.
pub(crate) fn ask(view: ViewId, answer: impl FnOnce(Option<Answered>) + 'static) -> u64 {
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

/// Answers a request once; later answers to the same id are ignored, and so are answers from a
/// view other than the one it was asked through (`None` is Rust's own denial).
fn answer(request: u64, from: Option<ViewId>, choice: Option<Answered>) {
    let pending = REQUESTS.with_borrow_mut(|requests| {
        let asked_through = requests.get(&request)?.view;
        if from.is_some_and(|view| view != asked_through) {
            eprintln!("swift_ui: ignored an answer to request {request} from another view");
            return None;
        }
        requests.remove(&request)
    });
    if let Some(pending) = pending {
        (pending.answer)(choice);
    }
}

/// Denies every request still waiting for an answer, at once: the app is quitting and there is
/// no later turn.
pub(crate) fn deny_all() {
    let mut pending: Vec<(u64, Pending)> =
        REQUESTS.with_borrow_mut(|requests| requests.drain().collect());
    pending.sort_by_key(|(request, _)| *request);
    for (_, pending) in pending {
        guarded("denying a request", (), || (pending.answer)(None));
    }
}

/// Withdraws a request (its page or tab went away); it is denied on a later turn.
pub(crate) fn cancel(request: u64) {
    enqueue(Queued::Cancelled(request));
}

/// Closes a view from Rust: its actions are ignored from now on and its requests are denied on a
/// later turn.
pub(crate) fn close_view(view: ViewId) {
    enqueue(Queued::Closed(view));
}

/// While the thread's locals are destroyed at exit, views and windows freed then still close their
/// views here; `item` is dropped, as no later turn would run it.
fn enqueue(item: Queued) {
    if QUEUE
        .try_with(|queue| queue.borrow_mut().push_back(item))
        .is_err()
    {
        return;
    }
    if DRAIN_SCHEDULED.try_with(|scheduled| !scheduled.replace(true)) == Ok(true) {
        schedule_drain();
    }
}

/// The run loop queued work runs on: the main one in the app, the test thread's in tests.
fn run_loop() -> Option<objc2_core_foundation::CFRetained<CFRunLoop>> {
    if cfg!(test) {
        CFRunLoop::current()
    } else {
        CFRunLoop::main()
    }
}

fn schedule_drain() {
    let Some(run_loop) = run_loop() else {
        DRAIN_SCHEDULED.set(false);
        return;
    };
    let block = RcBlock::new(|| {
        // Cleared first, so work queued by an item that runs a nested run loop schedules a drain
        // that runs inside it.
        DRAIN_SCHEDULED.set(false);
        drain();
    });
    // SAFETY: The run loop belongs to this thread and runs the block there; common modes include
    // the modal, event tracking and default modes.
    unsafe {
        let modes = kCFRunLoopCommonModes.map(|modes| &**modes);
        run_loop.perform_block(modes, Some(&block));
    }
    run_loop.wake_up();
}

/// Runs the queued work, each item with no borrow of the queue held.
fn drain() {
    while let Some((item, more)) = QUEUE.with_borrow_mut(|queue| {
        let item = queue.pop_front()?;
        Some((item, !queue.is_empty()))
    }) {
        // If this item runs a nested run loop, the rest of the queue runs inside it.
        if more && !DRAIN_SCHEDULED.replace(true) {
            schedule_drain();
        }
        guarded("queued work", (), || handle(item));
    }
}

fn handle(item: Queued) {
    match item {
        Queued::Action(
            view,
            Action::Answer {
                request,
                choice,
                values,
            },
        ) => {
            answer(request, Some(view), Some(Answered { choice, values }));
        }
        Queued::Action(_, Action::Ping { .. }) => PINGS.set(PINGS.get() + 1),
        Queued::Action(view, Action::Run { command }) => {
            let owner = OWNERS.with_borrow(|owners| owners.get(&view).cloned());
            if let Some(owner) = owner {
                (owner.0)(command);
            }
        }
        Queued::Action(view, action) => {
            let handler = HANDLERS.with_borrow(|handlers| handlers.get(&view).cloned());
            if let Some(handler) = handler {
                handler(action);
            }
        }
        Queued::Closed(view) => {
            HANDLERS.with_borrow_mut(|handlers| handlers.remove(&view));
            OWNERS.with_borrow_mut(|owners| owners.remove(&view));
            let denied: Vec<u64> = REQUESTS.with_borrow(|requests| {
                requests
                    .iter()
                    .filter(|(_, pending)| pending.view == view)
                    .map(|(id, _)| *id)
                    .collect()
            });
            for request in denied {
                answer(request, None, None);
            }
        }
        Queued::Cancelled(request) => answer(request, None, None),
        Queued::Call(call) => call(),
    }
}

/// Runs `f`, turning a panic into `fallback` and a log line.
fn guarded<R>(what: &str, fallback: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        eprintln!("swift_ui: a panic in {what} was caught at the boundary");
        fallback
    })
}

/// The only way Rust calls into Swift after a view exists: on a later turn of the main run loop,
/// in order with the queued actions.
pub(crate) fn defer_to_swift(call: impl FnOnce() + 'static) {
    enqueue(Queued::Call(Box::new(call)));
}

mod ffi {
    use std::ffi::c_void;

    unsafe extern "C" {
        pub(super) fn noctis_ui_settings_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_show_gallery(json: *const u8, len: usize);
        pub(super) fn noctis_ui_tour_view(view: u64, json: *const u8, len: usize) -> *mut c_void;
        pub(super) fn noctis_ui_library_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_new_tab_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_sidebar_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_space_strip_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_sheet_window(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_find_bar_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_link_status_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_notice_view(view: u64, json: *const u8, len: usize) -> *mut c_void;
        pub(super) fn noctis_ui_download_ring_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_downloads_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_chat_header_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_chat_composer_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_approval_bar_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_peek_controls_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_explain_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_responsive_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_terminal_strip_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_palette_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_switcher_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_toolbar_view(view: u64, json: *const u8, len: usize)
        -> *mut c_void;
        pub(super) fn noctis_ui_suggestions_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_private_new_tab_view(
            view: u64,
            json: *const u8,
            len: usize,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_address_bar_view(
            view: u64,
            json: *const u8,
            len: usize,
            field: *mut c_void,
        ) -> *mut c_void;
        pub(super) fn noctis_ui_update(host: *mut c_void, json: *const u8, len: usize);
        #[cfg(test)]
        pub(super) fn noctis_ui_ping(view: u64, json: *const u8, len: usize);
        #[cfg(test)]
        pub(super) fn noctis_ui_ping_raw(sequence: u64) -> u64;
        #[cfg(test)]
        pub(super) fn noctis_ui_strip_cell(width: f64, dots: i64, gaps: i64, gap: f64) -> f64;
    }
}

/// Opens the design system's gallery when `NOCTIS_DEBUG_DESIGN` is set (for development).
pub(crate) fn show_debug_gallery() {
    if std::env::var_os("NOCTIS_DEBUG_DESIGN").is_none() {
        return;
    }
    let Ok(json) = serde_json::to_vec(&crate::ui::tokens::glass::values()) else {
        return;
    };
    // SAFETY: `json` outlives the call, which is made on the main thread, where the queue runs.
    defer_to_swift(move || unsafe { ffi::noctis_ui_show_gallery(json.as_ptr(), json.len()) });
}

/// Sends `snapshot` to the Swift screen whose host view is `host`.
pub(crate) fn update_host(host: Retained<NSView>, snapshot: &impl serde::Serialize) {
    let Ok(json) = serde_json::to_vec(snapshot) else {
        return;
    };
    defer_to_swift(move || {
        // SAFETY: `host` is a host view Swift made, kept alive by this closure; `json` outlives
        // the call.
        unsafe {
            ffi::noctis_ui_update(
                Retained::as_ptr(&host).cast_mut().cast(),
                json.as_ptr(),
                json.len(),
            );
        }
    });
}

/// A Swift view placed in an AppKit hierarchy. Dropping it closes the view: whatever owns it
/// (a pane, a tab, a window) drops it when what it shows goes away.
pub(crate) struct SwiftView {
    id: ViewId,
    pub(crate) view: Retained<NSView>,
}

impl Drop for SwiftView {
    fn drop(&mut self) {
        close_view(self.id);
    }
}

impl SwiftView {
    /// For a part that Rust places by setting its frame.
    pub(crate) fn placed_by_frame(&self) {
        self.view.setTranslatesAutoresizingMaskIntoConstraints(true);
    }

    /// Sends a new snapshot; Swift applies it on a later turn.
    pub(crate) fn update(&self, snapshot: &impl serde::Serialize) {
        update_host(self.view.clone(), snapshot);
    }
}

/// Makes a view from a Swift constructor taking a view id and a JSON snapshot.
/// Makes the tour screen; `handler` gets its actions.
pub(crate) fn make_tour_view(
    snapshot: &contract::TourSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_tour_view)
}

/// The History or Bookmarks window's content; its actions go to `handler`.
pub(crate) fn make_library_view(
    snapshot: &contract::LibrarySnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_library_view)
}

/// A new tab page's content; its actions go to `handler`.
pub(crate) fn make_new_tab_view(
    snapshot: &contract::NewTabSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_new_tab_view)
}

/// A window's sidebar list; its actions go to `handler`.
pub(crate) fn make_sidebar_view(
    owner: CommandOwner,
    snapshot: &contract::SidebarSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(owner, handler);
    make_view(id, snapshot, ffi::noctis_ui_sidebar_view)
}

/// The command palette's content; its actions go to `handler`.
pub(crate) fn make_palette_view(
    snapshot: &contract::PaletteSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_palette_view)
}

/// The list of the tab switcher. It takes no actions: the keys stay with the switcher.
pub(crate) fn make_switcher_view(snapshot: &contract::SwitcherSnapshot) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), |_| {});
    make_view(id, snapshot, ffi::noctis_ui_switcher_view)
}

/// The find bar; its actions go to `handler`.
pub(crate) fn make_find_bar_view(
    snapshot: &contract::FindBarSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_find_bar_view).inspect(SwiftView::placed_by_frame)
}

/// The URL of the link under the pointer. It takes no actions.
pub(crate) fn make_link_status_view(snapshot: &contract::LinkStatusSnapshot) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), |_| {});
    make_view(id, snapshot, ffi::noctis_ui_link_status_view).inspect(SwiftView::placed_by_frame)
}

/// A short notice over the page. It takes no actions.
pub(crate) fn make_notice_view(snapshot: &contract::NoticeSnapshot) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), |_| {});
    make_view(id, snapshot, ffi::noctis_ui_notice_view).inspect(SwiftView::placed_by_frame)
}

/// The ring on the downloads button. It takes no actions.
pub(crate) fn make_download_ring_view(
    snapshot: &contract::DownloadRingSnapshot,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), |_| {});
    make_view(id, snapshot, ffi::noctis_ui_download_ring_view).inspect(SwiftView::placed_by_frame)
}

/// The downloads popover's content, sized to fit; its actions go to `handler`.
pub(crate) fn make_downloads_view(
    snapshot: &contract::DownloadsSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_downloads_view).inspect(SwiftView::placed_by_frame)
}

/// The bar above the agent column's conversation; its actions go to `handler`.
pub(crate) fn make_chat_header_view(
    snapshot: &contract::ChatHeaderSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_chat_header_view)
}

/// The box of the agent column's message input; its actions go to `handler`.
pub(crate) fn make_chat_composer_view(
    snapshot: &contract::ChatComposerSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_chat_composer_view)
}

/// The confirmation bar at the top of the page; its actions go to `handler`.
pub(crate) fn make_approval_bar_view(
    snapshot: &contract::ApprovalBarSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_approval_bar_view).inspect(SwiftView::placed_by_frame)
}

/// The link preview's header buttons, sized to fit; their actions go to `handler`.
pub(crate) fn make_peek_controls_view(
    snapshot: &contract::PeekControlsSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_peek_controls_view).inspect(SwiftView::placed_by_frame)
}

/// The explanation popover's content, sized to fit; its actions go to `handler`.
pub(crate) fn make_explain_view(
    snapshot: &contract::ExplainSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_explain_view).inspect(SwiftView::placed_by_frame)
}

/// The responsive design bar, placed by frame; its actions go to `handler`.
pub(crate) fn make_responsive_view(
    snapshot: &contract::ResponsiveSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    let view = make_view(id, snapshot, ffi::noctis_ui_responsive_view)?;
    view.placed_by_frame();
    Some(view)
}

/// The strip above the bottom terminal; its actions go to `handler`.
pub(crate) fn make_terminal_strip_view(
    snapshot: &contract::TerminalStripSnapshot,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(CommandOwner::nowhere(), handler);
    make_view(id, snapshot, ffi::noctis_ui_terminal_strip_view)
}

/// The editable text field under `view`, such as the field of a Swift screen once laid out.
pub(crate) fn text_field(view: &NSView) -> Option<Retained<NSTextField>> {
    view.subviews()
        .iter()
        .find_map(|child| match child.downcast::<NSTextField>() {
            Ok(field) if field.isEditable() => Some(field),
            Ok(field) => text_field(&field),
            Err(child) => text_field(&child),
        })
}

/// A window's row of space dots; its actions go to `handler`.
pub(crate) fn make_space_strip_view(
    owner: CommandOwner,
    strip: &contract::SpaceStrip,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(owner, handler);
    make_view(id, strip, ffi::noctis_ui_space_strip_view)
}

/// A row of toolbar buttons; its actions go to `handler`.
pub(crate) fn make_toolbar_view(
    owner: CommandOwner,
    buttons: &contract::ToolbarButtons,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(owner, handler);
    make_view(id, buttons, ffi::noctis_ui_toolbar_view)
}

/// A private window's New Tab row; its actions go to `handler`.
pub(crate) fn make_private_new_tab_view(
    owner: CommandOwner,
    row: &contract::PrivateNewTab,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(owner, handler);
    make_view(id, row, ffi::noctis_ui_private_new_tab_view)
}

/// The rows of the address bar's suggestions; its actions go to `handler`.
pub(crate) fn make_suggestions_view(
    owner: CommandOwner,
    suggestions: &contract::Suggestions,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(owner, handler);
    make_view(id, suggestions, ffi::noctis_ui_suggestions_view)
}

/// The address bar's content, laid out around `field`, which it shows; its actions go to
/// `handler`.
pub(crate) fn make_address_bar_view(
    owner: CommandOwner,
    bar: &contract::AddressBar,
    field: &NSView,
    handler: impl Fn(Action) + 'static,
) -> Option<SwiftView> {
    let id = register_view(owner, handler);
    let field = std::ptr::from_ref(field).cast_mut().cast::<c_void>();
    make_view_with(id, bar, |view, json, len| {
        // SAFETY: `field` is a live NSView; Swift retains it.
        unsafe { ffi::noctis_ui_address_bar_view(view, json, len, field) }
    })
}

/// Makes the window of a confirmation sheet, which answers `sheet.request` through `view`.
pub(crate) fn make_sheet_window(
    view: ViewId,
    sheet: &contract::Sheet,
) -> Option<Retained<objc2_app_kit::NSWindow>> {
    let json = serde_json::to_vec(sheet).ok()?;
    // SAFETY: Swift returns a +1 retained NSWindow, or null.
    unsafe {
        let raw = ffi::noctis_ui_sheet_window(view.0, json.as_ptr(), json.len());
        Retained::from_raw(raw.cast::<objc2_app_kit::NSWindow>())
    }
}

fn make_view(
    id: ViewId,
    snapshot: &impl serde::Serialize,
    constructor: unsafe extern "C" fn(u64, *const u8, usize) -> *mut c_void,
) -> Option<SwiftView> {
    // SAFETY: The constructor reads `len` bytes of `json`.
    make_view_with(id, snapshot, |view, json, len| unsafe {
        constructor(view, json, len)
    })
}

/// `constructor` returns a +1 retained NSView, or null.
fn make_view_with(
    id: ViewId,
    snapshot: &impl serde::Serialize,
    constructor: impl FnOnce(u64, *const u8, usize) -> *mut c_void,
) -> Option<SwiftView> {
    let view = serde_json::to_vec(snapshot).ok().and_then(|json| {
        let raw = constructor(id.0, json.as_ptr(), json.len());
        // SAFETY: The constructor returned a +1 retained NSView, or null.
        unsafe { Retained::from_raw(raw.cast::<NSView>()) }
    });
    let Some(view) = view else {
        eprintln!(
            "swift_ui: no view for {}",
            std::any::type_name_of_val(snapshot)
        );
        close_view(id);
        return None;
    };
    Some(SwiftView { id, view })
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

/// Standard base64 with padding, for small binary values in snapshots (icons).
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> shift) as usize & 63]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_the_standard_encoding() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(super::base64(&[0xff, 0xfe]), "//4=");
    }

    /// The width of each dot in the row of space dots; negative when only the current one has its
    /// full size.
    fn strip_cell(width: f64, dots: i64, gaps: i64) -> f64 {
        // SAFETY: A plain C call without state.
        unsafe { ffi::noctis_ui_strip_cell(width, dots, gaps, 8.0) }
    }

    #[test]
    fn space_dots_keep_their_size_while_they_fit_then_shrink_then_scroll() {
        let same = |a: f64, b: f64| (a - b).abs() < f64::EPSILON;
        assert!(same(strip_cell(190.0, 4, 0), 47.0));
        assert!(same(strip_cell(190.0, 7, 0), -27.0));
        assert!(
            same(strip_cell(190.0, 5, 1), 36.0),
            "profile gaps take room first"
        );
        assert!(same(strip_cell(190.0, 15, 0), -17.0), "the row scrolls");
        assert!(strip_cell(0.0, 3, 0) < 0.0);
    }

    use super::*;
    use std::time::Instant;

    fn test_owner() -> CommandOwner {
        CommandOwner::new(|_| {})
    }

    /// A command runs in the window that holds the view, never another one, and not at all once
    /// that window is gone.
    #[test]
    fn commands_run_in_the_views_window_or_not_at_all() {
        let window = Rc::new(());
        let weak = Rc::downgrade(&window);
        let ran = Rc::new(RefCell::new(Vec::new()));
        let log = ran.clone();
        let owner = CommandOwner::new(move |command| {
            if weak.upgrade().is_some() {
                log.borrow_mut().push(command);
            }
        });
        let handled = Rc::new(Cell::new(0));
        let count = handled.clone();
        let view = register_view(owner, move |_| count.set(count.get() + 1));
        let command = Command::ResetSiteZoom {
            host: "example.com".into(),
        };
        queue_from_swift(
            view,
            &Action::Run {
                command: command.clone(),
            },
        );
        drain();
        assert_eq!(*ran.borrow(), vec![command.clone()]);
        assert_eq!(
            handled.get(),
            0,
            "a command reached the view's action handler"
        );
        queue_from_swift(view, &Action::Run { command });
        drop(window);
        drain();
        assert_eq!(
            ran.borrow().len(),
            1,
            "a command ran after its window closed"
        );
    }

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
        let view = register_view(test_owner(), move |action| {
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
        let view = register_view(test_owner(), |_| {});
        let answers = Rc::new(RefCell::new(Vec::new()));
        let log = answers.clone();
        let request = ask(view, move |answer| {
            log.borrow_mut().push(answer.map(|a| a.choice));
        });
        queue_from_swift(
            view,
            &Action::Answer {
                request,
                choice: 1,
                values: Vec::new(),
            },
        );
        queue_from_swift(
            view,
            &Action::Answer {
                request,
                choice: 0,
                values: Vec::new(),
            },
        );
        noctis_ui_view_closed(view.0);
        drain();
        assert_eq!(*answers.borrow(), vec![Some(1)]);
    }

    #[test]
    fn closing_a_view_after_the_queue_is_destroyed_does_nothing() {
        struct ClosesOnDrop;
        impl Drop for ClosesOnDrop {
            fn drop(&mut self) {
                close_view(ViewId(1));
                noctis_ui_view_closed(2);
            }
        }
        thread_local! {
            static CLOSES: ClosesOnDrop = const { ClosesOnDrop };
        }
        // Thread locals are destroyed in the reverse order of first use, so the queue goes first.
        let thread = std::thread::spawn(|| {
            CLOSES.with(|_| {});
            close_view(ViewId(3));
        });
        assert!(thread.join().is_ok());
    }

    #[test]
    fn denying_all_answers_every_request_at_once() {
        let view = register_view(test_owner(), |_| {});
        let answers = Rc::new(RefCell::new(Vec::new()));
        for n in 0..2 {
            let log = answers.clone();
            ask(view, move |answer| {
                log.borrow_mut().push((n, answer.is_none()));
            });
        }
        deny_all();
        assert_eq!(*answers.borrow(), vec![(0, true), (1, true)]);
        drain();
        assert_eq!(answers.borrow().len(), 2);
    }

    #[test]
    fn closing_a_view_denies_its_requests() {
        let view = register_view(test_owner(), |_| {});
        let other = register_view(test_owner(), |_| {});
        let answers = Rc::new(RefCell::new(Vec::new()));
        let log = answers.clone();
        ask(view, move |answer| {
            log.borrow_mut().push(("view", answer.map(|a| a.choice)));
        });
        let log = answers.clone();
        let kept = ask(other, move |answer| {
            log.borrow_mut().push(("other", answer.map(|a| a.choice)));
        });
        noctis_ui_view_closed(view.0);
        drain();
        assert_eq!(*answers.borrow(), vec![("view", None)]);
        queue_from_swift(
            other,
            &Action::Answer {
                request: kept,
                choice: 0,
                values: Vec::new(),
            },
        );
        drain();
        assert_eq!(answers.borrow().len(), 2);
    }

    #[test]
    fn answers_come_only_from_the_asking_view() {
        let view = register_view(test_owner(), |_| {});
        let other = register_view(test_owner(), |_| {});
        let answers = Rc::new(RefCell::new(Vec::new()));
        let log = answers.clone();
        let request = ask(view, move |answer| {
            log.borrow_mut().push(answer.map(|a| a.choice));
        });
        queue_from_swift(
            other,
            &Action::Answer {
                request,
                choice: 0,
                values: Vec::new(),
            },
        );
        drain();
        assert!(answers.borrow().is_empty(), "another view answered");
        queue_from_swift(
            view,
            &Action::Answer {
                request,
                choice: 1,
                values: Vec::new(),
            },
        );
        drain();
        assert_eq!(*answers.borrow(), vec![Some(1)]);
    }

    /// Rust ends a view or a request itself (tab closed, page changed) without waiting for
    /// Swift to release the view.
    #[test]
    fn rust_closes_views_and_withdraws_requests() {
        let ran = Rc::new(Cell::new(0));
        let count = ran.clone();
        let view = register_view(test_owner(), move |_| count.set(count.get() + 1));
        let answers = Rc::new(RefCell::new(Vec::new()));
        let log = answers.clone();
        let withdrawn = ask(view, move |answer| {
            log.borrow_mut()
                .push(("withdrawn", answer.map(|a| a.choice)));
        });
        let log = answers.clone();
        let open = ask(view, move |answer| {
            log.borrow_mut().push(("open", answer.map(|a| a.choice)));
        });
        cancel(withdrawn);
        drain();
        assert_eq!(*answers.borrow(), vec![("withdrawn", None)]);
        queue_from_swift(
            view,
            &Action::Answer {
                request: withdrawn,
                choice: 0,
                values: Vec::new(),
            },
        );
        close_view(view);
        queue_from_swift(view, &Action::ShowTour);
        queue_from_swift(
            view,
            &Action::Answer {
                request: open,
                choice: 0,
                values: Vec::new(),
            },
        );
        drain();
        assert_eq!(*answers.borrow(), vec![("withdrawn", None), ("open", None)]);
        assert_eq!(ran.get(), 0, "an action of a closed view ran");
        assert!(REQUESTS.with_borrow(HashMap::is_empty));
    }

    /// Work queued while an earlier action runs a modal alert, tracks a menu or resizes a window
    /// (each a nested run loop in its own mode) runs inside it, in order and once.
    #[test]
    fn work_goes_on_inside_nested_run_loops() {
        const IDLE_TICK: f64 = 0.02;
        use objc2_core_foundation::CFString;
        use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop, NSString, NSTimer};
        fn run(mode: &NSString, seconds: f64) {
            NSRunLoop::currentRunLoop()
                .runMode_beforeDate(mode, &NSDate::dateWithTimeIntervalSinceNow(seconds));
        }
        let run_loop = CFRunLoop::current().unwrap();
        let modes = ["NSModalPanelRunLoopMode", "NSEventTrackingRunLoopMode"];
        // A timer that does nothing keeps each mode from being empty, as AppKit's sources do (a
        // nested run in an empty mode would return at once), and wakes the loop often enough
        // that each run notices its deadline.
        let idle = RcBlock::new(|_: std::ptr::NonNull<NSTimer>| {});
        // SAFETY: A block taking the timer.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(IDLE_TICK, true, &idle) };
        for mode in modes {
            // AppKit adds its modes to the main run loop's common modes.
            run_loop.add_common_mode(Some(&CFString::from_static_str(mode)));
            // SAFETY: The run loop retains the timer.
            unsafe {
                NSRunLoop::currentRunLoop().addTimer_forMode(&timer, &NSString::from_str(mode));
            }
        }
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let seen = log.clone();
        let view = Rc::new(Cell::new(None));
        let me = view.clone();
        let id = register_view(test_owner(), move |action| {
            let Action::SetLanguage { code: Some(code) } = action else {
                return;
            };
            seen.borrow_mut().push(code.clone());
            let Some(mode) = code.strip_prefix("open ") else {
                return;
            };
            let me = me.get().unwrap();
            queue_from_swift(
                me,
                &Action::SetLanguage {
                    code: Some(format!("inside {mode}")),
                },
            );
            let call_log = seen.clone();
            let mode_name = mode.to_owned();
            defer_to_swift(move || {
                call_log
                    .borrow_mut()
                    .push(format!("call inside {mode_name}"));
            });
            run(&NSString::from_str(mode), 0.2);
            seen.borrow_mut().push(format!("closed {mode}"));
        });
        view.set(Some(id));
        for mode in modes {
            queue_from_swift(
                id,
                &Action::SetLanguage {
                    code: Some(format!("open {mode}")),
                },
            );
        }
        // SAFETY: Reads a Foundation constant.
        run(unsafe { NSDefaultRunLoopMode }, 0.5);
        // Queue order throughout: the second action, queued before the first one's work, runs
        // first, inside the first nested loop; each nested loop finishes its work before the
        // action that opened it returns.
        let [modal, tracking] = modes;
        let expected = [
            format!("open {modal}"),
            format!("open {tracking}"),
            format!("inside {modal}"),
            format!("call inside {modal}"),
            format!("inside {tracking}"),
            format!("call inside {tracking}"),
            format!("closed {tracking}"),
            format!("closed {modal}"),
        ];
        assert_eq!(*log.borrow(), expected);
    }

    /// Work queued before an action that opens a nested run loop runs inside it, even when
    /// nothing new is queued meanwhile.
    #[test]
    fn queued_work_runs_inside_a_nested_loop_it_waits_behind() {
        use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop};
        fn run(seconds: f64) {
            // SAFETY: Reads a Foundation constant.
            let mode = unsafe { NSDefaultRunLoopMode };
            NSRunLoop::currentRunLoop()
                .runMode_beforeDate(mode, &NSDate::dateWithTimeIntervalSinceNow(seconds));
        }
        let log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let id = register_view(test_owner(), move |action| match action {
            Action::ShowTour => {
                seen.borrow_mut().push("open");
                run(0.2);
                seen.borrow_mut().push("closed");
            }
            Action::Restart => seen.borrow_mut().push("next"),
            _ => {}
        });
        queue_from_swift(id, &Action::ShowTour);
        queue_from_swift(id, &Action::Restart);
        run(0.5);
        assert_eq!(*log.borrow(), vec!["open", "next", "closed"]);
    }

    #[test]
    fn a_panicking_action_is_contained() {
        let view = register_view(test_owner(), |action| {
            assert!(action != Action::ShowTour, "deliberate test panic");
        });
        let after = Rc::new(Cell::new(false));
        let flag = after.clone();
        let next = register_view(test_owner(), move |_| flag.set(true));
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
        let snapshot = settings::sample_snapshot();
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
