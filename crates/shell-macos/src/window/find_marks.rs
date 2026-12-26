// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The marks find in page puts on the matches, through WebKit's private find interface: the other
//! matches stand out of a dimmed page and the current one is bright, in frames and shadow trees
//! too, without touching the page's content.

use noctis_core::find::Direction;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use objc2_foundation::{NSArray, NSRect, NSString};
use objc2_web_kit::WKWebView;

use crate::webkit::responds_to;

/// Matches counted and marked; more show as this many "+".
pub(super) const MAX_MATCHES: usize = 9999;

// `_WKFindOptions`
const CASE_INSENSITIVE: usize = 1;
const BACKWARDS: usize = 1 << 3;
const WRAP_AROUND: usize = 1 << 4;
const SHOW_OVERLAY: usize = 1 << 5;
const SHOW_FIND_INDICATOR: usize = 1 << 6;

/// The current match's mark, a layer in the web view.
const INDICATOR_CLASS: &str = "TextIndicatorLayer";

pub(super) fn supported(web_view: &WKWebView) -> bool {
    responds_to(web_view, sel!(_findString:options:maxCount:))
        && responds_to(web_view, sel!(_hideFindUI))
        && responds_to(web_view, sel!(_setFindDelegate:))
}

/// Selects and marks the next match of `query`, then tells `delegate` how many there are. Only
/// after `supported`.
pub(super) fn find(
    web_view: &WKWebView,
    delegate: &AnyObject,
    query: &NSString,
    direction: Direction,
    case_sensitive: bool,
) {
    let mut options = WRAP_AROUND | SHOW_OVERLAY | SHOW_FIND_INDICATOR;
    if direction == Direction::Backward {
        options |= BACKWARDS;
    }
    if !case_sensitive {
        options |= CASE_INSENSITIVE;
    }
    // SAFETY: The caller checked `supported`; the delegate is held weakly by the web view.
    unsafe {
        let _: () = msg_send![web_view, _setFindDelegate: delegate];
        let _: () =
            msg_send![web_view, _findString: query, options: options, maxCount: MAX_MATCHES];
    }
}

/// Removes the marks, leaving the current match selected.
pub(super) fn hide(web_view: &WKWebView) {
    if supported(web_view) {
        // SAFETY: Checked with respondsToSelector:; takes no arguments.
        let _: () = unsafe { msg_send![web_view, _hideFindUI] };
    }
}

/// The current match's mark in the web view's coordinates, or `None` if there is none.
pub(super) fn current_match(web_view: &WKWebView) -> Option<NSRect> {
    let root = layer(web_view)?;
    let mark = indicator(&root)?;
    // SAFETY: CALayer getters and conversion between two layers of one tree.
    Some(unsafe {
        let bounds: NSRect = msg_send![&*mark, bounds];
        msg_send![&*root, convertRect: bounds, fromLayer: &*mark]
    })
}

/// Stops the current match's mark from bouncing.
pub(super) fn still(web_view: &WKWebView) {
    let Some(mark) = layer(web_view).and_then(|root| indicator(&root)) else {
        return;
    };
    for layer in sublayers(&mark) {
        // SAFETY: A CALayer method that takes no arguments.
        let _: () = unsafe { msg_send![&*layer, removeAllAnimations] };
    }
}

fn layer(web_view: &WKWebView) -> Option<Retained<AnyObject>> {
    // SAFETY: NSView's layer getter.
    unsafe { msg_send![web_view, layer] }
}

fn sublayers(layer: &AnyObject) -> Vec<Retained<AnyObject>> {
    // SAFETY: CALayer's sublayers getter, an array of layers or nil.
    let layers: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![layer, sublayers] };
    layers.map_or_else(Vec::new, |layers| layers.to_vec())
}

fn indicator(layer: &AnyObject) -> Option<Retained<AnyObject>> {
    sublayers(layer).into_iter().find_map(|child| {
        if child
            .class()
            .name()
            .to_string_lossy()
            .contains(INDICATOR_CLASS)
        {
            Some(child)
        } else {
            indicator(&child)
        }
    })
}
