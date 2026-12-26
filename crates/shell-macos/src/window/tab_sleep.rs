// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sleeping idle tabs: unloads pages not shown for a while and reloads them when shown again
//! (history is kept). Visible, Split View, agent-operated and audible tabs never sleep, nor do tabs
//! capturing the camera, microphone or screen, or showing Picture in Picture. Tabs whose page
//! crashed while hidden are unloaded the same way.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::{DefinedClass, msg_send, sel};
use objc2_foundation::{NSString, NSTimer};
use objc2_web_kit::{WKMediaCaptureState, WKWebView};

use crate::cocoa::WebViewExt as _;
use url::Url;

use super::tabs::snapshot_tab;
use super::{TabId, WindowController, all_controllers};

/// Earlier on/off setting, read only when `DEFAULTS_MINUTES` is unset: off maps to never.
const DEFAULTS_ENABLED: &str = "TabSleep";

/// `NSUserDefaults` key: minutes before an unseen tab sleeps; 0 is never.
const DEFAULTS_MINUTES: &str = "TabSleepMinutes";

const DEFAULT_MINUTES: u64 = 30;

/// Choices in settings, in minutes; 0 is never.
pub(crate) const CHOICES: [u64; 7] = [0, 5, 15, 30, 60, 120, 360];

/// Seconds.
const CHECK_INTERVAL: f64 = 60.0;

/// A tab whose page crashes more than this many times within `CRASH_WINDOW` is not reloaded.
const CRASH_RELOAD_LIMIT: usize = 3;

const CRASH_WINDOW: Duration = Duration::from_secs(60);

thread_local! {
    /// By tab, when its page's web content process ended recently.
    static CRASHES: RefCell<HashMap<TabId, Vec<Instant>>> = RefCell::new(HashMap::new());
}

/// Minutes before an unseen tab sleeps; 0 is never.
pub(crate) fn minutes() -> u64 {
    let defaults = crate::defaults::store();
    let key = NSString::from_str(DEFAULTS_MINUTES);
    if defaults.objectForKey(&key).is_some() {
        return u64::try_from(defaults.integerForKey(&key)).unwrap_or(0);
    }
    let old = NSString::from_str(DEFAULTS_ENABLED);
    if defaults.objectForKey(&old).is_some() && !defaults.boolForKey(&old) {
        0
    } else {
        DEFAULT_MINUTES
    }
}

pub(crate) fn set_minutes(minutes: u64) {
    crate::defaults::store().setInteger_forKey(
        isize::try_from(minutes).unwrap_or(0),
        &NSString::from_str(DEFAULTS_MINUTES),
    );
}

/// Whether the page is capturing the camera, microphone or screen, or showing Picture in Picture.
fn is_capturing_or_pip(web_view: &WKWebView) -> bool {
    use crate::webkit::responds_to;
    // SAFETY: Public getters returning WKMediaCaptureState.
    let (camera, microphone) = unsafe {
        (
            web_view.cameraCaptureState(),
            web_view.microphoneCaptureState(),
        )
    };
    let display = responds_to(web_view, sel!(_displayCaptureState)) && {
        // SAFETY: A private property checked above; a getter returning WKMediaCaptureState.
        let state: WKMediaCaptureState = unsafe { msg_send![web_view, _displayCaptureState] };
        state != WKMediaCaptureState::None
    };
    // SAFETY: A private property checked first; a getter returning BOOL.
    let pip = responds_to(web_view, sel!(_isPictureInPictureActive))
        && unsafe { msg_send![web_view, _isPictureInPictureActive] };
    camera != WKMediaCaptureState::None || microphone != WKMediaCaptureState::None || display || pip
}

/// Starts the periodic idle-tab check. Call once at launch.
pub(crate) fn start() {
    let block = block2::RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
        // Also drop expired translations so they don't hold memory.
        crate::agent::translate::forget_expired();
        let minutes = minutes();
        if minutes > 0 {
            for controller in all_controllers() {
                controller.sleep_idle_tabs(Duration::from_mins(minutes));
            }
        }
    });
    // The run loop retains the timer, so the return value can be dropped.
    // SAFETY: Schedules a repeating timer on the main thread; the timer retains the block.
    let _: Retained<NSTimer> = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CHECK_INTERVAL, true, &block)
    };
}

impl WindowController {
    /// Records when the tab was shown or hidden.
    pub(super) fn touch_tab(&self, id: TabId) {
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
        {
            tab.last_active = Instant::now();
        }
    }

    fn sleep_idle_tabs(&self, after: Duration) {
        let active = self.active_tab();
        let partner = self.split_partner();
        let idle: Vec<TabId> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| {
                Some(tab.id) != active
                    && Some(tab.id) != partner
                    && tab.pending.is_none()
                    && tab.last_active.elapsed() >= after
            })
            .map(|tab| tab.id)
            .collect();
        for id in idle {
            self.sleep_tab(id);
        }
    }

    pub(crate) fn can_sleep_tab(&self, id: TabId) -> bool {
        if Some(id) == self.active_tab() || Some(id) == self.split_partner() {
            return false;
        }
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .is_some_and(|tab| {
                tab.pending.is_none()
                    && !tab.agent_operated
                    && tab.responsive.is_none()
                    && !crate::webkit::is_playing_audio(&tab.web_view)
                    && !is_capturing_or_pip(&tab.web_view)
            })
    }

    /// Unloads the page; it reloads when the tab is next shown.
    pub(crate) fn sleep_tab(&self, id: TabId) {
        if self.can_sleep_tab(id) {
            self.unload_tab(id);
        }
    }

    /// The page's web content process ended. Shown and agent-operated tabs reload; others reload
    /// when next shown. A page that keeps crashing gets an error page instead.
    pub(crate) fn web_content_crashed(&self, web_view: &WKWebView) {
        let Some(id) = self.tab_of(web_view) else {
            web_view.reload_page();
            return;
        };
        let now = Instant::now();
        let crashes = CRASHES.with(|crashes| {
            let mut crashes = crashes.borrow_mut();
            crashes.retain(|_, times| {
                times.retain(|t| now.duration_since(*t) < CRASH_WINDOW);
                !times.is_empty()
            });
            let times = crashes.entry(id).or_default();
            times.push(now);
            times.len()
        });
        if crashes > CRASH_RELOAD_LIMIT {
            let html = crate::security::error_page(&tr!("pages-crashed"));
            let url = web_view.url();
            self.remember_error_page(web_view.load_html(&html, url.as_deref()));
            return;
        }
        let shown = Some(id) == self.active_tab() || Some(id) == self.split_partner();
        let agent = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .any(|t| t.id == id && t.agent_operated);
        if shown || agent {
            crate::page_backdrop::notify(web_view, crate::page_backdrop::Event::Emptied);
            web_view.reload_page();
        } else {
            self.unload_tab(id);
        }
    }

    fn unload_tab(&self, id: TabId) {
        let web_view = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return;
            };
            // Nothing to restore for about:blank.
            let Some(saved) = snapshot_tab(tab) else {
                return;
            };
            tab.pending = Some(saved);
            tab.web_view.clone()
        };
        if let Ok(blank) = Url::parse("about:blank") {
            crate::webkit::load(&web_view, &blank);
        }
        self.refresh_tab_list();
    }
}
