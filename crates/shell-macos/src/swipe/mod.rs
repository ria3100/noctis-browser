// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Back and forward swipes in tab and link preview web views: navigation and gesture events from
//! their delegates are passed to `snapshots` (images for pages whose own swipe image WebKit
//! discarded) and `cover` (taking WebKit's cover off once the page has drawn).

mod cover;
mod snapshots;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString};
use objc2_web_kit::{WKBackForwardListItem, WKWebView};

/// `_WKRenderingProgressEventFirstVisuallyNonEmptyLayout`.
pub(crate) const FIRST_VISUAL_LAYOUT: usize = 1 << 1;
/// `_WKRenderingProgressEventFirstMeaningfulPaint`.
pub(crate) const FIRST_MEANINGFUL_PAINT: usize = 1 << 8;

pub(crate) enum Event {
    /// The main frame committed a navigation.
    Committed,
    /// The web view's URL changed, which a navigation within the page does without a commit.
    UrlChanged,
    /// The main frame finished loading.
    Finished,
    /// The page reached its first meaningful paint.
    Painted,
    GestureBegan,
    /// The swipe was released to go to another page; its animation continues.
    GestureReleased,
    /// The swipe's animation ended on the other page.
    GestureEnded,
    /// The swipe was cancelled; it stays on the page.
    GestureCancelled,
    /// WebKit took its cover off.
    SnapshotRemoved,
    /// The web view is closed.
    Closed,
}

impl Event {
    /// From `_WKRenderingProgressEvents`.
    pub(crate) fn rendering_progress(events: usize) -> Option<Self> {
        (events & FIRST_MEANINGFUL_PAINT != 0).then_some(Self::Painted)
    }

    /// From the navigation delegate's `_webViewWillEndNavigationGesture:…` (`ended` false) or
    /// `_webViewDidEndNavigationGesture:…`, whose item is nil when the swipe was cancelled.
    pub(crate) fn gesture_end(item: Option<&WKBackForwardListItem>, ended: bool) -> Self {
        match (item, ended) {
            (None, _) => Self::GestureCancelled,
            (Some(_), false) => Self::GestureReleased,
            (Some(_), true) => Self::GestureEnded,
        }
    }
}

pub(crate) fn notify(web_view: &WKWebView, event: &Event) {
    snapshots::notify(web_view, event);
    cover::notify(web_view, event);
}

/// Forgets what was kept of visited pages, when browsing data is cleared.
pub(crate) fn forget_pages() {
    snapshots::forget_all();
}

/// Has WebKit report the first layout and the first meaningful paint to the navigation delegate.
pub(crate) fn observe_rendering_progress(web_view: &WKWebView) {
    if web_view.respondsToSelector(sel!(_setObservedRenderingProgressEvents:)) {
        // SAFETY: Private WKWebView setter taking `_WKRenderingProgressEvents` (NSUInteger);
        // checked with respondsToSelector.
        unsafe {
            let _: () = msg_send![
                web_view,
                _setObservedRenderingProgressEvents: FIRST_VISUAL_LAYOUT | FIRST_MEANINGFUL_PAINT
            ];
        }
    }
}

/// The first layer named `name` at most `depth` levels below `layer` (a CALayer), depth first.
pub(crate) fn find_layer(
    layer: &AnyObject,
    name: &str,
    depth: usize,
) -> Option<Retained<AnyObject>> {
    // SAFETY: CALayer's `sublayers` returns an NSArray of CALayers or nil.
    let sublayers: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![layer, sublayers] };
    for sublayer in &sublayers? {
        // SAFETY: CALayer's `name` returns an NSString or nil.
        let layer_name: Option<Retained<NSString>> = unsafe { msg_send![&*sublayer, name] };
        if layer_name.is_some_and(|n| n.to_string() == name) {
            return Some(sublayer);
        }
        if depth > 0
            && let Some(found) = find_layer(&sublayer, name, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

/// The web view's layer.
pub(crate) fn web_view_layer(web_view: &WKWebView) -> Option<Retained<AnyObject>> {
    // SAFETY: NSView's `layer` returns its CALayer or nil.
    unsafe { msg_send![web_view, layer] }
}
