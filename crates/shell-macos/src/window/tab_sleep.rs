// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sleeping idle tabs: unloads pages not shown for a while and reloads them when shown again
//! (history is kept). Visible, Split View, agent-operated and audible tabs never sleep.

use std::time::{Duration, Instant};

use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2_foundation::{NSString, NSTimer, NSUserDefaults};
use url::Url;

use super::tabs::snapshot_tab;
use super::{TabId, WindowController, all_controllers};

/// `NSUserDefaults` key; enabled when unset.
const DEFAULTS_ENABLED: &str = "TabSleep";

const SLEEP_AFTER: Duration = Duration::from_mins(30);

/// Seconds.
const CHECK_INTERVAL: f64 = 60.0;

pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
}

/// Starts the periodic idle-tab check. Call once at launch.
pub(crate) fn start() {
    let block = block2::RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
        // Also drop expired translations so they don't hold memory.
        crate::agent::translate::forget_expired();
        if enabled() {
            for controller in all_controllers() {
                controller.sleep_idle_tabs();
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

    fn sleep_idle_tabs(&self) {
        let active = self.ivars().active_tab.get();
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
                    && tab.last_active.elapsed() >= SLEEP_AFTER
            })
            .map(|tab| tab.id)
            .collect();
        for id in idle {
            self.sleep_tab(id);
        }
    }

    pub(crate) fn can_sleep_tab(&self, id: TabId) -> bool {
        if Some(id) == self.ivars().active_tab.get() || Some(id) == self.split_partner() {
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
            })
    }

    /// Unloads the page; it reloads when the tab is next shown.
    pub(crate) fn sleep_tab(&self, id: TabId) {
        if !self.can_sleep_tab(id) {
            return;
        }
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
