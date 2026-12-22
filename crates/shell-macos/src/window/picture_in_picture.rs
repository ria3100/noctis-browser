// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Picture in Picture for the page's playing video, from View > Picture in Picture or
//! automatically when leaving a tab that plays a video (a setting, off by default).
//!
//! Whether there is a video and whether Picture in Picture is showing come from WebKit's private
//! video controls API (checked with respondsToSelector: first); toggling uses the page's API.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::{DefinedClass as _, Message as _, msg_send, sel};
use objc2_foundation::{NSString, NSUserDefaults};
use objc2_web_kit::{WKMediaPlaybackState, WKWebView};

use super::{TabId, WindowController};
use crate::cocoa::WebViewExt as _;
use crate::webkit::responds_to;

const DEFAULTS_AUTO: &str = "AutoPictureInPicture";

thread_local! {
    /// Tabs put into Picture in Picture automatically; it ends when they are shown again.
    static AUTO_TABS: RefCell<Vec<TabId>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn auto_enabled() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(DEFAULTS_AUTO))
}

pub(crate) fn set_auto_enabled(on: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, &NSString::from_str(DEFAULTS_AUTO));
}

pub(crate) fn is_active(web_view: &WKWebView) -> bool {
    // SAFETY: A private property checked first; a getter returning BOOL.
    responds_to(web_view, sel!(_isPictureInPictureActive))
        && unsafe { msg_send![web_view, _isPictureInPictureActive] }
}

/// Whether the page has a video that Picture in Picture can show (or already shows).
pub(crate) fn has_video(web_view: &WKWebView) -> bool {
    // SAFETY: Private properties checked first; getters returning BOOL.
    let video = responds_to(web_view, sel!(_hasActiveVideoForControlsManager))
        && unsafe { msg_send![web_view, _hasActiveVideoForControlsManager] };
    // SAFETY: As above.
    let can_toggle = responds_to(web_view, sel!(_canTogglePictureInPicture))
        && unsafe { msg_send![web_view, _canTogglePictureInPicture] };
    is_active(web_view) || (video && can_toggle)
}

/// Uses the page's Picture in Picture API, so the video element itself is shown.
pub(crate) fn toggle(web_view: &WKWebView) {
    web_view.evaluate_script(crate::scripts::PICTURE_IN_PICTURE, None);
}

impl WindowController {
    /// The tab `previous` stopped being shown: with the setting on, a playing video moves to
    /// Picture in Picture.
    pub(super) fn picture_in_picture_on_leave(&self, previous: TabId) {
        if !auto_enabled() {
            return;
        }
        let Some(web_view) = self.web_view_of(previous) else {
            return;
        };
        if !has_video(&web_view) || is_active(&web_view) {
            return;
        }
        let target = web_view.retain();
        let controller = objc2::rc::Weak::from(self);
        let handler = RcBlock::new(move |state: WKMediaPlaybackState| {
            // The answer is asynchronous: the user may have come back to the tab meanwhile.
            let shown = controller.load().is_some_and(|c| c.is_tab_shown(previous));
            if state == WKMediaPlaybackState::Playing && !shown && !is_active(&target) {
                toggle(&target);
                AUTO_TABS.with_borrow_mut(|tabs| {
                    if !tabs.contains(&previous) {
                        tabs.push(previous);
                    }
                });
            }
        });
        // SAFETY: The handler runs on the main thread and only captures the retained web view.
        unsafe { web_view.requestMediaPlaybackStateWithCompletionHandler(&handler) };
    }

    /// Whether tab `id` is on screen: the active tab or its Split View partner.
    fn is_tab_shown(&self, id: TabId) -> bool {
        let active = self.ivars().active_tab.get();
        active == Some(id) || active.is_some_and(|a| self.split_partner_of(a) == Some(id))
    }

    /// The tab `id` is shown again: ends Picture in Picture that was started automatically.
    pub(super) fn picture_in_picture_on_return(&self, id: TabId) {
        let was_auto = AUTO_TABS.with_borrow_mut(|tabs| {
            let before = tabs.len();
            tabs.retain(|t| *t != id);
            tabs.len() != before
        });
        if was_auto
            && let Some(web_view) = self.web_view_of(id)
            && is_active(&web_view)
        {
            toggle(&web_view);
        }
    }
}
