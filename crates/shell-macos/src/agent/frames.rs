// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Subframes (iframes, including cross-origin ones) for the page tools.
//!
//! The page outline and text include each subframe's, with refs prefixed by the frame's number
//! (`f2e5`); calls given such a ref run in that frame. Frames are listed with WebKit's private
//! `_frames:` and keep their number while they stay on the page. Points in a frame are placed in
//! the top-level viewport by matching the frame's viewport size (and URL) to a frame element in
//! its parent.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{Message, msg_send, sel};
use objc2_foundation::NSArray;
use objc2_web_kit::{WKFrameInfo, WKWebView};
use serde_json::Value;

use super::exec::{decode, run_page_function_in};
use crate::scripts::{FrameBoxes, FrameSize, PageCall, PagePoint, Snapshot};

/// Subframes included in outlines and text.
const MAX_FRAMES: usize = 10;

/// Nesting depth of subframes to list.
const MAX_DEPTH: usize = 4;

/// Subframes listed for checks that must see every frame (hiding secrets, other sites' frames,
/// files in frames); a page with more counts as not fully listed.
const MAX_ALL_FRAMES: usize = 2000;

/// Elements listed per subframe outline.
const MAX_FRAME_LINES: usize = 150;

/// Pixels of difference allowed when matching a frame's viewport to its frame element.
const SIZE_TOLERANCE: f64 = 1.5;

#[derive(Clone)]
pub(super) struct Frame {
    pub(super) number: u32,
    pub(super) info: Retained<WKFrameInfo>,
    /// The parent's number; `None` for children of the main frame.
    parent: Option<u32>,
    url: String,
}

struct Listed {
    web_view: Weak<WKWebView>,
    frames: Vec<Frame>,
    /// Numbers given to frames by WebKit frame ID, so they stay the same across listings.
    numbers: Vec<(u64, u32)>,
    next: u32,
}

thread_local! {
    static LISTED: RefCell<Vec<Listed>> = const { RefCell::new(Vec::new()) };
}

/// Splits a ref into its frame number and the ref inside the frame (`f2e5` → `(2, "e5")`).
pub(super) fn split_ref(reference: &str) -> Option<(u32, &str)> {
    let rest = reference.strip_prefix('f')?;
    let digits = rest.find('e')?;
    let number = rest[..digits].parse().ok()?;
    Some((number, &rest[digits..]))
}

/// The frame a call runs in, from its refs, and the call with the frame prefix removed.
pub(super) fn route(
    web_view: &WKWebView,
    call: &PageCall,
) -> Result<(Option<Frame>, Value), String> {
    let mut value = serde_json::to_value(call).map_err(|e| e.to_string())?;
    let mut frame_number = None;
    if let Some(args) = value.get_mut("args").and_then(Value::as_object_mut) {
        for key in ["ref", "to_ref"] {
            let Some(reference) = args.get(key).and_then(Value::as_str) else {
                continue;
            };
            let (number, local) = match split_ref(reference) {
                Some((number, local)) => (Some(number), local.to_owned()),
                None => (None, reference.to_owned()),
            };
            if key == "to_ref" && number != frame_number {
                return Err("the start and end of a drag must be in the same frame".into());
            }
            frame_number = number;
            args.insert(key.to_owned(), Value::String(local));
        }
    }
    let Some(number) = frame_number else {
        return Ok((None, value));
    };
    match find(web_view, number) {
        Some(frame) => Ok((Some(frame), value)),
        None => Err(format!(
            "frame f{number} is no longer on the page; take a new page_snapshot"
        )),
    }
}

/// The frame numbered `number` in the last listing for `web_view`.
pub(super) fn find(web_view: &WKWebView, number: u32) -> Option<Frame> {
    LISTED.with(|listed| {
        listed
            .borrow()
            .iter()
            .find(|l| l.web_view.load().is_some_and(|w| &*w == web_view))
            .and_then(|l| l.frames.iter().find(|f| f.number == number).cloned())
    })
}

/// Lists the page's subframes depth-first and numbers them; empty where WebKit cannot list them.
pub(super) fn list(web_view: &WKWebView, done: impl FnOnce(Vec<Frame>) + 'static) {
    if !crate::webkit::can_list_frames(web_view) {
        return done(Vec::new());
    }
    let target = web_view.retain();
    crate::webkit::frame_tree(web_view, move |root| {
        let mut found = Vec::new();
        if let Some(root) = root {
            for child in children(&root) {
                collect(&child, None, 1, &mut found);
            }
        }
        done(number(&target, found));
    });
}

/// Every subframe of a page, for checks that must not miss one.
pub(super) struct AllFrames {
    pub(super) infos: Vec<Retained<WKFrameInfo>>,
    /// False when the frames could not be listed or there were too many.
    pub(super) complete: bool,
}

/// Lists every subframe at any depth, up to [`MAX_ALL_FRAMES`].
pub(super) fn list_all(web_view: &WKWebView, done: impl FnOnce(AllFrames) + 'static) {
    if !crate::webkit::can_list_frames(web_view) {
        return done(AllFrames {
            infos: Vec::new(),
            complete: false,
        });
    }
    crate::webkit::frame_tree(web_view, move |root| {
        let Some(root) = root else {
            return done(AllFrames {
                infos: Vec::new(),
                complete: false,
            });
        };
        let mut infos = Vec::new();
        let mut pending = children(&root);
        let mut complete = true;
        while let Some(node) = pending.pop() {
            if infos.len() >= MAX_ALL_FRAMES {
                complete = false;
                break;
            }
            if let Some(info) = node_info(&node) {
                infos.push(info);
            }
            pending.extend(children(&node));
        }
        done(AllFrames { infos, complete });
    });
}

/// The URL of the document in a frame.
pub(super) fn frame_url(info: &WKFrameInfo) -> String {
    // SAFETY: Reads the request of a frame info on the main thread.
    unsafe { info.request() }
        .URL()
        .and_then(|u| u.absoluteString())
        .map_or_default(|u| u.to_string())
}

/// A frame before numbering: its info, WebKit frame ID and parent's index in the list.
struct Found {
    info: Retained<WKFrameInfo>,
    id: Option<u64>,
    parent: Option<usize>,
}

fn collect(node: &AnyObject, parent: Option<usize>, depth: usize, found: &mut Vec<Found>) {
    if found.len() >= MAX_FRAMES || depth > MAX_DEPTH {
        return;
    }
    let Some(info) = node_info(node) else { return };
    let id = crate::webkit::frame_id(&info);
    found.push(Found { info, id, parent });
    let index = found.len() - 1;
    for child in children(node) {
        collect(&child, Some(index), depth + 1, found);
    }
}

/// The WKFrameInfo of a `_WKFrameTreeNode` (its `info`, or the node itself in older versions).
fn node_info(node: &AnyObject) -> Option<Retained<WKFrameInfo>> {
    if crate::webkit::responds_to(node, sel!(info)) {
        // SAFETY: `info` on a frame tree node returns a WKFrameInfo.
        unsafe { msg_send![node, info] }
    } else {
        node.downcast_ref::<WKFrameInfo>().map(Message::retain)
    }
}

fn children(node: &AnyObject) -> Vec<Retained<AnyObject>> {
    if !crate::webkit::responds_to(node, sel!(childFrames)) {
        return Vec::new();
    }
    // SAFETY: `childFrames` on a frame tree node returns an array of frame tree nodes.
    let children: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![node, childFrames] };
    children.map_or_else(Vec::new, |c| c.to_vec())
}

/// Numbers frames, reusing the numbers of frames listed before.
fn number(web_view: &WKWebView, found: Vec<Found>) -> Vec<Frame> {
    LISTED.with(|listed| {
        let mut listed = listed.borrow_mut();
        listed.retain(|l| l.web_view.load().is_some());
        let index = if let Some(index) = listed
            .iter()
            .position(|l| l.web_view.load().is_some_and(|w| &*w == web_view))
        {
            index
        } else {
            listed.push(Listed {
                web_view: Weak::from(web_view),
                frames: Vec::new(),
                numbers: Vec::new(),
                next: 1,
            });
            listed.len() - 1
        };
        let entry = &mut listed[index];
        let mut numbers = Vec::with_capacity(found.len());
        for frame in &found {
            let known = frame
                .id
                .and_then(|id| entry.numbers.iter().find(|(i, _)| *i == id))
                .map(|(_, n)| *n);
            let number = known.unwrap_or_else(|| {
                let n = entry.next;
                entry.next += 1;
                if let Some(id) = frame.id {
                    entry.numbers.push((id, n));
                }
                n
            });
            numbers.push(number);
        }
        let frames: Vec<Frame> = found
            .into_iter()
            .zip(&numbers)
            .map(|(frame, &number)| {
                let url = frame_url(&frame.info);
                Frame {
                    number,
                    parent: frame.parent.map(|p| numbers[p]),
                    info: frame.info,
                    url,
                }
            })
            .collect();
        entry.frames.clone_from(&frames);
        frames
    })
}

/// Prefixes the refs in an outline with the frame number.
fn prefix_refs(outline: &str, number: u32) -> String {
    outline
        .lines()
        .take(MAX_FRAME_LINES)
        .map(|line| match line.strip_prefix("[e") {
            Some(rest) => format!("[f{number}e{rest}"),
            None => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The main frame's outline followed by each subframe's that lists anything.
pub(super) fn snapshot(web_view: &WKWebView, done: impl FnOnce(Result<String, String>) + 'static) {
    let target = web_view.retain();
    run_page_function_in(web_view, None, &PageCall::Snapshot, move |result| {
        let page = match result.and_then(decode::<Snapshot>) {
            Ok(page) => page,
            Err(message) => return done(Err(message)),
        };
        let text = format!(
            "Title: {}\nURL: {}\n\n{}",
            page.title, page.url, page.outline
        );
        list(&target.clone(), move |frames| {
            each_frame(
                target,
                frames,
                &PageCall::Snapshot,
                text,
                |text, frame, value| {
                    if let Ok(page) = decode::<Snapshot>(value)
                        && !page.outline.is_empty()
                    {
                        let _ = write!(
                            text,
                            "\n\nInside frame f{} ({}):\n{}",
                            frame.number,
                            page.url,
                            prefix_refs(&page.outline, frame.number)
                        );
                    }
                },
                done,
            );
        });
    });
}

/// The main frame's text followed by each subframe's, within `max` characters in all.
pub(super) fn text(
    web_view: &WKWebView,
    max: u32,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let target = web_view.retain();
    run_page_function_in(web_view, None, &PageCall::Text { max }, move |result| {
        let page = match result {
            Ok(page) => page,
            Err(message) => return done(Err(message)),
        };
        list(&target.clone(), move |frames| {
            let call = PageCall::Text { max };
            each_frame(
                target,
                frames,
                &call,
                page,
                move |page, frame, value| {
                    let used = page["text"].as_str().map_or(0, |t| t.chars().count());
                    let left = (max as usize).saturating_sub(used);
                    let Some(text) = value["text"].as_str().filter(|t| !t.trim().is_empty()) else {
                        return;
                    };
                    if left == 0 {
                        page["truncated"] = Value::Bool(true);
                        return;
                    }
                    let header = format!("\n\n[Inside frame f{} ({})]\n", frame.number, frame.url);
                    let mut added: String = format!("{header}{text}").chars().take(left).collect();
                    if added.chars().count() < header.chars().count() + text.chars().count() {
                        page["truncated"] = Value::Bool(true);
                    }
                    added.insert_str(0, page["text"].as_str().unwrap_or_default());
                    page["text"] = Value::String(added);
                },
                done,
            );
        });
    });
}

type Fold<A> = Box<dyn Fn(&mut A, &Frame, Value)>;
type Done<A> = Box<dyn FnOnce(Result<A, String>)>;

/// Runs `call` in each frame in turn, folding the results into `acc`.
fn each_frame<A: 'static>(
    web_view: Retained<WKWebView>,
    frames: Vec<Frame>,
    call: &PageCall,
    acc: A,
    fold: impl Fn(&mut A, &Frame, Value) + 'static,
    done: impl FnOnce(Result<A, String>) + 'static,
) {
    struct Step<A> {
        web_view: Retained<WKWebView>,
        frames: std::vec::IntoIter<Frame>,
        call: PageCall,
        acc: A,
        fold: Fold<A>,
        done: Done<A>,
    }
    fn next<A: 'static>(mut step: Step<A>) {
        let Some(frame) = step.frames.next() else {
            return (step.done)(Ok(step.acc));
        };
        let web_view = step.web_view.clone();
        let call = step.call.clone();
        let step = Rc::new(RefCell::new(Some(step)));
        let info = frame.info.clone();
        run_page_function_in(&web_view, Some(&info), &call, move |result| {
            let Some(mut step) = step.borrow_mut().take() else {
                return;
            };
            if let Ok(value) = result {
                (step.fold)(&mut step.acc, &frame, value);
            }
            next(step);
        });
    }
    next(Step {
        web_view,
        frames: frames.into_iter(),
        call: call.clone(),
        acc,
        fold: Box::new(fold),
        done: Box::new(done),
    });
}

/// Places a point resolved for `reference` in the top-level viewport: refs in a frame give
/// points in the frame's viewport. `None` when the frame cannot be placed.
pub(super) fn place(
    web_view: &WKWebView,
    reference: Option<&str>,
    point: PagePoint,
    done: impl FnOnce(Option<PagePoint>) + 'static,
) {
    let frame = reference
        .and_then(split_ref)
        .and_then(|(number, _)| find(web_view, number));
    match frame {
        Some(frame) => top_point(web_view, &frame, point, done),
        None => done(Some(point)),
    }
}

/// Places a point in `frame` in the top-level viewport; `None` when the frame element cannot be
/// matched (the caller falls back to synthetic events).
fn top_point(
    web_view: &WKWebView,
    frame: &Frame,
    point: PagePoint,
    done: impl FnOnce(Option<PagePoint>) + 'static,
) {
    let target = web_view.retain();
    let parent_number = frame.parent;
    run_page_function_in(
        web_view,
        Some(&frame.info),
        &PageCall::FrameSize,
        move |result| {
            let Ok(size) = result.and_then(decode::<FrameSize>) else {
                return done(None);
            };
            let parent = parent_number.and_then(|n| find(&target, n));
            let parent_info = parent.as_ref().map(|p| p.info.clone());
            let web_view = target.clone();
            run_page_function_in(
                &target,
                parent_info.as_deref(),
                &PageCall::FrameBoxes,
                move |result| {
                    let Ok(boxes) = result.and_then(decode::<FrameBoxes>) else {
                        return done(None);
                    };
                    let Some(owner) = match_owner(&boxes, &size) else {
                        return done(None);
                    };
                    let inside = point.x >= 0.0
                        && point.y >= 0.0
                        && point.x < owner.width
                        && point.y < owner.height;
                    let moved = PagePoint {
                        x: owner.x + point.x,
                        y: owner.y + point.y,
                        viewport: boxes.viewport,
                        native: point.native && inside,
                        label: point.label,
                        target: point.target,
                        moves: point.moves,
                        local: point.local,
                    };
                    match parent {
                        Some(parent) => top_point(&web_view, &parent, moved, done),
                        None => done(Some(moved)),
                    }
                },
            );
        },
    );
}

/// The frame element showing a frame of `size`: the only one of that size, or the one of that
/// size whose `src` is the frame's URL.
fn match_owner<'a>(
    boxes: &'a FrameBoxes,
    size: &FrameSize,
) -> Option<&'a crate::scripts::FrameBox> {
    let same_size: Vec<_> = boxes
        .frames
        .iter()
        .filter(|b| {
            (b.width - size.width).abs() <= SIZE_TOLERANCE
                && (b.height - size.height).abs() <= SIZE_TOLERANCE
        })
        .collect();
    if let [only] = same_size.as_slice() {
        return Some(only);
    }
    let mut same_url = same_size.into_iter().filter(|b| b.src == size.url);
    match (same_url.next(), same_url.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripts::FrameBox;

    #[test]
    fn frame_refs_split_into_number_and_local_ref() {
        assert_eq!(split_ref("f2e15"), Some((2, "e15")));
        assert_eq!(split_ref("e15"), None);
        assert_eq!(split_ref("fe1"), None);
    }

    #[test]
    fn outline_refs_get_the_frame_prefix() {
        assert_eq!(
            prefix_refs("# Title\n[e1] button \"Pay\"", 3),
            "# Title\n[f3e1] button \"Pay\""
        );
    }

    fn frame_box(width: f64, src: &str) -> FrameBox {
        FrameBox {
            x: 10.0,
            y: 20.0,
            width,
            height: 100.0,
            src: src.into(),
        }
    }

    #[test]
    fn frame_elements_match_by_size_then_url() {
        let size = FrameSize {
            width: 300.0,
            height: 100.0,
            url: "https://b.example/".into(),
        };
        let boxes = FrameBoxes {
            viewport: 1000.0,
            frames: vec![frame_box(300.0, "https://a.example/"), frame_box(200.0, "")],
        };
        assert!(match_owner(&boxes, &size).is_some());
        let boxes = FrameBoxes {
            viewport: 1000.0,
            frames: vec![
                frame_box(300.0, "https://a.example/"),
                frame_box(300.0, "https://b.example/"),
            ],
        };
        assert_eq!(
            match_owner(&boxes, &size).map(|b| b.src.as_str()),
            Some("https://b.example/")
        );
        let boxes = FrameBoxes {
            viewport: 1000.0,
            frames: vec![frame_box(300.0, ""), frame_box(300.0, "")],
        };
        assert!(match_owner(&boxes, &size).is_none());
    }
}
