// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page actions sent as native AppKit events to the web view's responder methods, so the page
//! gets trusted events with user activation and CSS `:hover` applies, as with the user's own input.
//! The cursor does not move and the window does not become key.
//!
//! The page script's synthetic events are used instead where native events would show UI on
//! screen (select menus, date and file pickers, context menus, HTML drag and drop), for elements
//! covered by another element, for hovering while the window is not key (WebKit ignores mouse
//! moves then), and for character keys and Command shortcuts, which would go to the input method
//! or the app's menus. Unhandled key events WebKit passes back to the app are
//! dropped ([`is_agent_key_event`]).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ptr;

use objc2::rc::Retained;
use objc2_app_kit::{
    NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSStandardKeyBindingResponding,
};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};
use objc2_web_kit::WKWebView;

use super::exec::{
    Call, after, decode, finish_action_error, number, optional_text, run_page_function, settle,
    text_argument,
};
use super::frames;
use crate::scripts::{ActionDone, DragPoints, PageCall, PagePoint};

/// Pointer moves between the start and end of a drag.
const DRAG_STEPS: u32 = 8;

/// Seconds to let key events reach the page before reading it.
const KEY_DELAY: f64 = 0.05;

/// Seconds to let mouse events reach the page where WebKit cannot report it.
const MOUSE_DELAY: f64 = 0.15;

/// Key-down events remembered to recognize them when WebKit passes them back unhandled.
const SENT_KEY_LIMIT: usize = 32;

thread_local! {
    static SENT_KEYS: RefCell<VecDeque<Retained<NSEvent>>> = const { RefCell::new(VecDeque::new()) };
}

/// Whether `event` is a key event the agent sent; the app drops these when WebKit passes them
/// back because the page did not handle them.
pub(crate) fn is_agent_key_event(event: &NSEvent) -> bool {
    SENT_KEYS.with(|sent| {
        sent.borrow()
            .iter()
            .any(|e| ptr::eq(ptr::from_ref::<NSEvent>(e), event))
    })
}

/// Runs a click, hover, drag, type or press_key action; `fallback` is the synthetic-event call.
pub(super) fn run(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    match call.tool.as_str() {
        "click" => click(call, web_view, fallback),
        "hover" => hover(call, web_view, fallback),
        "drag" => drag(call, web_view, fallback),
        "type" => type_text(call, web_view, fallback),
        "press_key" => press_key(call, web_view, &fallback),
        _ => synthetic(call, web_view, &fallback),
    }
}

/// Runs the action with the page script's synthetic events.
pub(super) fn synthetic(call: Call, web_view: Retained<WKWebView>, action: &PageCall) {
    let target = web_view.clone();
    run_page_function(&target, action, move |result| {
        match result.and_then(decode::<ActionDone>) {
            Ok(done) => {
                let done = with_frame_refs(&call, done.done);
                settle(call, web_view, done);
            }
            Err(message) => finish_action_error(call, message),
        }
    });
}

/// Puts back the frame prefix of the call's refs in a result the frame's script wrote.
fn with_frame_refs(call: &Call, mut text: String) -> String {
    for key in ["ref", "to_ref"] {
        let Some(full) = call.arguments[key].as_str() else {
            continue;
        };
        if let Some((_, local)) = frames::split_ref(full) {
            let words: Vec<&str> = text.split(' ').collect();
            text = words
                .iter()
                .map(|w| if *w == local { full } else { w })
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    text
}

/// Whether `point` reaches the element the risk check found for the approved action, if any.
/// How many times, and how often in seconds, to look for the pointer move to reach the page
/// before checking what is under the pointer.
const MOVE_TRIES: u32 = 5;
const MOVE_RETRY: f64 = 0.02;

/// Largest distance, in points, at which a point resolved again counts as the same location.
const SAME_LOCATION: f64 = 0.5;

const POINTER_TARGET_CHANGED: &str = "another element came under the pointer as it moved onto the target, so the click was not done; read the page again (page_snapshot) and decide again";

fn reaches_target(call: &Call, argument: &str, point: &PagePoint) -> bool {
    call.arguments[argument]
        .as_str()
        .is_none_or(|expected| point.target.as_deref() == Some(expected))
}

fn point_call(call: &Call) -> PageCall {
    PageCall::Point {
        reference: optional_text(&call.arguments, "ref"),
        x: call.arguments["x"].as_f64(),
        y: call.arguments["y"].as_f64(),
    }
}

fn click(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    let button = text_argument(&call.arguments, "button");
    let flags = modifier_flags(&text_argument(&call.arguments, "modifiers"))
        .filter(|_| matches!(button.as_str(), "" | "left"));
    let count = number(&call.arguments["count"], 1).clamp(1, 3);
    // The point is resolved even for synthetic clicks, to check the element the user approved.
    with_point(
        call,
        web_view,
        fallback,
        move |call, web_view, fallback, point| {
            let (Some(flags), Some(location)) = (flags, native_location(&web_view, &point)) else {
                return synthetic(call, web_view, &fallback);
            };
            Mouse::new(&web_view, flags).send(NSEventType::MouseMoved, location, 0);
            // The page may move another element (or a frame) under the pointer as it arrives.
            let target = web_view.clone();
            after_mouse_events(&target, move || {
                let expected = (point.target.clone(), point.moves);
                still_under_pointer(
                    call,
                    web_view,
                    expected,
                    location,
                    0,
                    move |call, web_view, same| {
                        if !same {
                            return call.finish(Err(POINTER_TARGET_CHANGED.into()));
                        }
                        let mouse = Mouse::new(&web_view, flags);
                        for clicks in 1..=count {
                            mouse.send(NSEventType::LeftMouseDown, location, clicks);
                            mouse.send(NSEventType::LeftMouseUp, location, clicks);
                        }
                        let kind = match count {
                            2 => "double-clicked",
                            3 => "triple-clicked",
                            _ => "clicked",
                        };
                        let done = format!("{kind} {}", point.label);
                        after_mouse_events(&web_view.clone(), move || settle(call, web_view, done));
                    },
                );
            });
        },
    );
}

/// Resolves the call's point again and passes whether `expected` is still the element topmost at
/// `location`.
fn still_under_pointer(
    call: Call,
    web_view: Retained<WKWebView>,
    expected: (Option<String>, u32),
    location: NSPoint,
    tries: u32,
    done: impl FnOnce(Call, Retained<WKWebView>, bool) + 'static,
) {
    let target = web_view.clone();
    run_page_function(&target, &point_call(&call), move |result| {
        let (expected, moves) = expected;
        let result = result.and_then(decode::<PagePoint>);
        // The page sees the move a little after WebKit reports the events handled.
        if result.as_ref().is_ok_and(|again| again.moves == moves) && tries < MOVE_TRIES {
            return after(MOVE_RETRY, move || {
                still_under_pointer(call, web_view, (expected, moves), location, tries + 1, done);
            });
        }
        let again = match result {
            // A ref resolves to the topmost element within it, which hover styles may change.
            Ok(again)
                if again.native
                    && (call.arguments["ref"].is_string() || again.target == expected)
                    && reaches_target(&call, "__target", &again) =>
            {
                again
            }
            _ => return done(call, web_view, false),
        };
        let reference = optional_text(&call.arguments, "ref");
        let target = web_view.clone();
        frames::place(&target, reference.as_deref(), again, move |again| {
            let same = again
                .and_then(|again| native_location(&web_view, &again))
                .is_some_and(|at| {
                    (at.x - location.x).abs() < SAME_LOCATION
                        && (at.y - location.y).abs() < SAME_LOCATION
                });
            done(call, web_view, same);
        });
    });
}

/// Resolves the call's target point (in the top-level viewport) and passes it to `f`.
fn with_point(
    call: Call,
    web_view: Retained<WKWebView>,
    fallback: PageCall,
    f: impl FnOnce(Call, Retained<WKWebView>, PageCall, PagePoint) + 'static,
) {
    let target = web_view.clone();
    run_page_function(&target, &point_call(&call), move |result| {
        let mut point = match result.and_then(decode::<PagePoint>) {
            Ok(point) => point,
            Err(message) => return finish_action_error(call, message),
        };
        if !reaches_target(&call, "__target", &point) {
            return call.finish(Err(super::exec::TARGET_CHANGED.into()));
        }
        let reference = optional_text(&call.arguments, "ref");
        if let Some(reference) = &reference {
            point.label.clone_from(reference);
        }
        let target = web_view.clone();
        frames::place(
            &target,
            reference.as_deref(),
            point,
            move |point| match point {
                Some(point) => f(call, web_view, fallback, point),
                None => synthetic(call, web_view, &fallback),
            },
        );
    });
}

fn hover(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    // WebKit ignores mouse moves unless the window is key.
    let key = web_view.window().is_some_and(|w| w.isKeyWindow());
    if !key || !crate::webkit::can_simulate_mouse_move(&web_view) {
        return synthetic(call, web_view, &fallback);
    }
    with_point(
        call,
        web_view,
        fallback,
        |call, web_view, fallback, point| {
            let Some(location) = native_location(&web_view, &point) else {
                return synthetic(call, web_view, &fallback);
            };
            Mouse::new(&web_view, NSEventModifierFlags::empty()).send(
                NSEventType::MouseMoved,
                location,
                0,
            );
            let done = format!("moved the pointer over {}", point.label);
            after_mouse_events(&web_view.clone(), move || settle(call, web_view, done));
        },
    );
}

fn drag(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    let flags = modifier_flags(&text_argument(&call.arguments, "modifiers"));
    let points = PageCall::DragPoints {
        reference: optional_text(&call.arguments, "ref"),
        x: call.arguments["x"].as_f64(),
        y: call.arguments["y"].as_f64(),
        to_ref: optional_text(&call.arguments, "to_ref"),
        to_x: call.arguments["to_x"].as_f64(),
        to_y: call.arguments["to_y"].as_f64(),
    };
    let target = web_view.clone();
    run_page_function(&target, &points, move |result| {
        let points = match result.and_then(decode::<DragPoints>) {
            Ok(points) => points,
            Err(message) => return finish_action_error(call, message),
        };
        let reference = optional_text(&call.arguments, "ref")
            .or_else(|| optional_text(&call.arguments, "to_ref"));
        let target = web_view.clone();
        if !reaches_target(&call, "__target", &points.from)
            || !reaches_target(&call, "__to_target", &points.to)
        {
            return call.finish(Err(super::exec::TARGET_CHANGED.into()));
        }
        let Some(flags) = flags else {
            return synthetic(call, web_view, &fallback);
        };
        let DragPoints { mut from, mut to } = points;
        if let Some(reference) = optional_text(&call.arguments, "ref") {
            from.label = reference;
        }
        if let Some(reference) = optional_text(&call.arguments, "to_ref") {
            to.label = reference;
        }
        let first = reference.clone();
        frames::place(&target.clone(), first.as_deref(), from, move |from| {
            let Some(from) = from else {
                return synthetic(call, web_view, &fallback);
            };
            frames::place(&target, reference.as_deref(), to, move |to| match to {
                Some(to) => {
                    drag_between(call, web_view, &fallback, flags, &DragPoints { from, to });
                }
                None => synthetic(call, web_view, &fallback),
            });
        });
    });
}

fn drag_between(
    call: Call,
    web_view: Retained<WKWebView>,
    fallback: &PageCall,
    flags: NSEventModifierFlags,
    points: &DragPoints,
) {
    {
        let (Some(from), Some(to)) = (
            native_location(&web_view, &points.from),
            // The end may be covered by the dragged element itself, so only its position counts.
            view_location(&web_view, &points.to),
        ) else {
            return synthetic(call, web_view, fallback);
        };
        let mouse = Mouse::new(&web_view, flags);
        mouse.send(NSEventType::MouseMoved, from, 0);
        mouse.send(NSEventType::LeftMouseDown, from, 1);
        for step in 1..=DRAG_STEPS {
            let t = f64::from(step) / f64::from(DRAG_STEPS);
            let at = NSPoint::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            mouse.send(NSEventType::LeftMouseDragged, at, 1);
        }
        mouse.send(NSEventType::LeftMouseUp, to, 1);
        let done = format!("dragged {} to {}", points.from.label, points.to.label);
        after_mouse_events(&web_view.clone(), move || settle(call, web_view, done));
    }
}

/// Native typing goes to whichever document has focus when the text arrives, so in a frame, or
/// on a page with frames of other sites, the text is set by the script of the field's document.
fn type_text(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    let reference = text_argument(&call.arguments, "ref");
    if frames::split_ref(&reference).is_some() {
        return synthetic(call, web_view, &fallback);
    }
    if !crate::webkit::can_list_frames(&web_view) {
        return synthetic(call, web_view, &fallback);
    }
    let target = web_view.clone();
    frames::list(&target, move |frames| {
        let page = super::exec::web_view_site(&web_view);
        if frames
            .iter()
            .any(|frame| super::exec::frame_site(frame) != page)
        {
            return synthetic(call, web_view, &fallback);
        }
        type_natively(call, web_view, fallback);
    });
}

fn type_natively(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    let reference = text_argument(&call.arguments, "ref");
    let focus = PageCall::FocusText {
        reference: reference.clone(),
    };
    let target = web_view.clone();
    run_page_function(&target, &focus, move |result| {
        let focused = match result {
            Ok(value) => value == true,
            Err(message) => return finish_action_error(call, message),
        };
        if !focused || web_view.window().is_none() {
            return synthetic(call, web_view, &fallback);
        }
        let check = PageCall::Focused {
            reference: reference.clone(),
        };
        let target = web_view.clone();
        run_page_function(&target, &check, move |result| {
            // The page may have moved focus since; the text goes only into the field.
            if result.ok() != Some(serde_json::Value::Bool(true)) || web_view.window().is_none() {
                return synthetic(call, web_view, &fallback);
            }
            insert_and_check(call, web_view, fallback);
        });
    });
}

fn insert_and_check(call: Call, web_view: Retained<WKWebView>, fallback: PageCall) {
    let reference = text_argument(&call.arguments, "ref");
    let text = text_argument(&call.arguments, "text");
    replace_text(&web_view, &text);
    let check = PageCall::Typed {
        reference: reference.clone(),
        text,
    };
    let target = web_view.clone();
    run_page_function(&target, &check, move |result| {
        if result.ok() != Some(serde_json::Value::Bool(true)) {
            // The field did not take the text (e.g. an editor that handles input itself).
            return synthetic(call, web_view, &fallback);
        }
        if call.arguments["submit"] != true {
            return settle(call, web_view, format!("typed into {reference}"));
        }
        let done = format!("typed into {reference} and pressed Enter");
        if send_key(&web_view, &ENTER, NSEventModifierFlags::empty()) {
            after_key_events(move || settle(call, web_view, done));
        } else {
            settle(call, web_view, format!("typed into {reference}"));
        }
    });
}

fn press_key(call: Call, web_view: Retained<WKWebView>, fallback: &PageCall) {
    // After a confirmation, the key goes only to the element focused when the user answered.
    let Some(expected) = call.arguments["__target"].as_str().map(str::to_owned) else {
        return press_key_now(call, web_view, fallback);
    };
    let check = PageCall::Risk {
        tool: "press_key".into(),
        reference: None,
        x: None,
        y: None,
        submit: false,
        key: optional_text(&call.arguments, "key"),
    };
    let fallback = fallback.clone();
    let target = web_view.clone();
    run_page_function(&target, &check, move |result| {
        let focused = result
            .and_then(decode::<crate::scripts::Risk>)
            .ok()
            .and_then(|risk| risk.target);
        if focused.as_deref() != Some(expected.as_str()) {
            return call.finish(Err(super::exec::TARGET_CHANGED.into()));
        }
        press_key_now(call, web_view, &fallback);
    });
}

fn press_key_now(call: Call, web_view: Retained<WKWebView>, fallback: &PageCall) {
    let key = text_argument(&call.arguments, "key");
    let modifiers = text_argument(&call.arguments, "modifiers");
    let named = NAMED_KEYS.iter().find(|k| k.name == key);
    let flags = modifier_flags(&modifiers);
    let (Some(named), Some(flags)) = (named, flags) else {
        return synthetic(call, web_view, fallback);
    };
    if flags.contains(NSEventModifierFlags::Command) || !send_key(&web_view, named, flags) {
        return synthetic(call, web_view, fallback);
    }
    let held = if modifiers.trim().is_empty() {
        String::new()
    } else {
        format!("{}+", modifiers.trim())
    };
    let done = format!("pressed {held}{key}");
    after_key_events(move || settle(call, web_view, done));
}

/// Modifier flags from text such as "cmd+shift"; `None` for unknown names (the synthetic path
/// reports them).
fn modifier_flags(text: &str) -> Option<NSEventModifierFlags> {
    let mut flags = NSEventModifierFlags::empty();
    for name in text.split('+').map(str::trim).filter(|n| !n.is_empty()) {
        flags |= match name.to_ascii_lowercase().as_str() {
            "cmd" | "meta" | "command" => NSEventModifierFlags::Command,
            "ctrl" | "control" => NSEventModifierFlags::Control,
            "alt" | "option" => NSEventModifierFlags::Option,
            "shift" => NSEventModifierFlags::Shift,
            _ => return None,
        };
    }
    Some(flags)
}

/// The point in window coordinates, if native events may be used for it.
fn native_location(web_view: &WKWebView, point: &PagePoint) -> Option<NSPoint> {
    if point.native {
        view_location(web_view, point)
    } else {
        None
    }
}

/// Converts a viewport point in CSS pixels to window coordinates; `None` without a window.
fn view_location(web_view: &WKWebView, point: &PagePoint) -> Option<NSPoint> {
    web_view.window()?;
    if point.viewport <= 0.0 {
        return None;
    }
    let bounds = web_view.bounds();
    // SAFETY: Reads the insets of a web view on the main thread.
    let insets = unsafe { web_view.obscuredContentInsets() };
    // Covers page zoom and the responsive design mode's view scale alike.
    let scale = (bounds.size.width - insets.left - insets.right) / point.viewport;
    let from_top = insets.top + point.y * scale;
    let y = if web_view.isFlipped() {
        bounds.origin.y + from_top
    } else {
        bounds.origin.y + bounds.size.height - from_top
    };
    let x = bounds.origin.x + insets.left + point.x * scale;
    Some(web_view.convertPoint_toView(NSPoint::new(x, y), None))
}

/// Sends mouse events with the same modifiers to a web view.
struct Mouse<'a> {
    web_view: &'a WKWebView,
    flags: NSEventModifierFlags,
    window: isize,
}

impl<'a> Mouse<'a> {
    fn new(web_view: &'a WKWebView, flags: NSEventModifierFlags) -> Self {
        let window = web_view.window().map_or(0, |w| w.windowNumber());
        Self {
            web_view,
            flags,
            window,
        }
    }

    fn send(&self, kind: NSEventType, location: NSPoint, clicks: u32) {
        let pressure =
            if kind == NSEventType::LeftMouseDown || kind == NSEventType::LeftMouseDragged {
                1.0
            } else {
                0.0
            };
        let Some(event) =
            NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind,
                location,
                self.flags,
                NSProcessInfo::processInfo().systemUptime(),
                self.window,
                None,
                0,
                isize::try_from(clicks).unwrap_or(1),
                pressure,
            )
        else {
            return;
        };
        match kind {
            NSEventType::LeftMouseDown => self.web_view.mouseDown(&event),
            NSEventType::LeftMouseUp => self.web_view.mouseUp(&event),
            NSEventType::LeftMouseDragged => self.web_view.mouseDragged(&event),
            _ => crate::webkit::simulate_mouse_move(self.web_view, &event),
        }
    }
}

/// Calls `f` once WebKit has passed the mouse events to the page, or once the page opens a
/// dialog, which keeps WebKit from reporting that until it is answered.
fn after_mouse_events(web_view: &WKWebView, f: impl FnOnce() + 'static) {
    if crate::webkit::can_wait_for_mouse_events(web_view) {
        let Some(pending) = super::exec::in_flight(web_view, move |_| f()) else {
            return;
        };
        crate::webkit::after_pending_mouse_events(web_view, move || {
            super::exec::complete(&pending, Ok(serde_json::Value::Null));
        });
    } else {
        after(MOUSE_DELAY, f);
    }
}

/// Replaces the focused field's text as typing or pasting would.
fn replace_text(web_view: &WKWebView, text: &str) {
    // SAFETY: selectAll: and deleteBackward: accept a nil sender; insertText: takes an NSString.
    unsafe {
        web_view.selectAll(None);
        if text.is_empty() {
            web_view.deleteBackward(None);
        } else {
            web_view.insertText(&NSString::from_str(text));
        }
    }
}

fn after_key_events(f: impl FnOnce() + 'static) {
    after(KEY_DELAY, move || {
        // WebKit hides the cursor until it moves when the page handles a key, as for typing.
        NSCursor::setHiddenUntilMouseMoves(false);
        f();
    });
}

/// A key sent as a native event, as in `KeyboardEvent.key`.
struct NamedKey {
    name: &'static str,
    code: u16,
    characters: &'static str,
}

const ENTER: NamedKey = NamedKey {
    name: "Enter",
    code: 36,
    characters: "\r",
};

/// Keys without text, so the input method passes them through.
const NAMED_KEYS: &[NamedKey] = &[
    ENTER,
    NamedKey {
        name: "Tab",
        code: 48,
        characters: "\t",
    },
    NamedKey {
        name: "Escape",
        code: 53,
        characters: "\u{1b}",
    },
    NamedKey {
        name: "Backspace",
        code: 51,
        characters: "\u{7f}",
    },
    NamedKey {
        name: "Delete",
        code: 117,
        characters: "\u{f728}",
    },
    NamedKey {
        name: "ArrowLeft",
        code: 123,
        characters: "\u{f702}",
    },
    NamedKey {
        name: "ArrowRight",
        code: 124,
        characters: "\u{f703}",
    },
    NamedKey {
        name: "ArrowDown",
        code: 125,
        characters: "\u{f701}",
    },
    NamedKey {
        name: "ArrowUp",
        code: 126,
        characters: "\u{f700}",
    },
    NamedKey {
        name: "Home",
        code: 115,
        characters: "\u{f729}",
    },
    NamedKey {
        name: "End",
        code: 119,
        characters: "\u{f72b}",
    },
    NamedKey {
        name: "PageUp",
        code: 116,
        characters: "\u{f72c}",
    },
    NamedKey {
        name: "PageDown",
        code: 121,
        characters: "\u{f72d}",
    },
];

/// Shift-Tab's character in AppKit.
const BACKTAB: &str = "\u{19}";

/// Sends key down and up to the web view; false without a window.
fn send_key(web_view: &WKWebView, key: &NamedKey, flags: NSEventModifierFlags) -> bool {
    let Some(window) = web_view.window() else {
        return false;
    };
    let characters = if key.name == "Tab" && flags.contains(NSEventModifierFlags::Shift) {
        BACKTAB
    } else {
        key.characters
    };
    let mut flags = flags;
    if characters
        .chars()
        .next()
        .is_some_and(|c| ('\u{f700}'..='\u{f8ff}').contains(&c))
    {
        flags |= NSEventModifierFlags::Function;
    }
    let characters = NSString::from_str(characters);
    let event = |kind| {
        NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            kind,
            NSPoint::ZERO,
            flags,
            NSProcessInfo::processInfo().systemUptime(),
            window.windowNumber(),
            None,
            &characters,
            &characters,
            false,
            key.code,
        )
    };
    let (Some(down), Some(up)) = (event(NSEventType::KeyDown), event(NSEventType::KeyUp)) else {
        return false;
    };
    SENT_KEYS.with(|sent| {
        let mut sent = sent.borrow_mut();
        if sent.len() == SENT_KEY_LIMIT {
            sent.pop_front();
        }
        sent.push_back(down.clone());
    });
    web_view.keyDown(&down);
    web_view.keyUp(&up);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_names_map_to_flags() {
        assert_eq!(modifier_flags(""), Some(NSEventModifierFlags::empty()));
        assert_eq!(
            modifier_flags("Cmd + shift"),
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift)
        );
        assert_eq!(
            modifier_flags("option+control"),
            Some(NSEventModifierFlags::Option | NSEventModifierFlags::Control)
        );
        assert_eq!(modifier_flags("hyper"), None);
    }
}
