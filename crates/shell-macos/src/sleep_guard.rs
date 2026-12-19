// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Keeps the Mac from sleeping when idle (the display may still sleep) while a terminal runs a
//! program or an agent is working.

use std::cell::RefCell;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString, NSTimer};

/// How often activity is checked.
const CHECK_SECONDS: f64 = 15.0;

/// Shown by `pmset -g assertions`; not UI.
const REASON: &str = "A terminal command or an agent is running in noctis";

thread_local! {
    static ACTIVITY: RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>> =
        const { RefCell::new(None) };
}

/// Starts checking; call once at launch.
pub(crate) fn start() {
    let block = RcBlock::new(|_: NonNull<NSTimer>| refresh());
    // SAFETY: Adds a timer to the main run loop; the block captures nothing.
    let timer = unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(CHECK_SECONDS, true, &block)
    };
    // Runs until the app exits.
    std::mem::forget(timer);
}

/// Begins or ends the activity to match the setting and what is running.
pub(crate) fn refresh() {
    let wanted = crate::terminal_settings::prevent_sleep() && busy();
    ACTIVITY.with_borrow_mut(|activity| match (wanted, activity.is_some()) {
        (true, false) => {
            *activity = Some(
                NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                    NSActivityOptions::IdleSystemSleepDisabled,
                    &NSString::from_str(REASON),
                ),
            );
        }
        (false, true) => {
            if let Some(token) = activity.take() {
                // SAFETY: `token` was returned by beginActivityWithOptions:reason: and ends once.
                unsafe { NSProcessInfo::processInfo().endActivity(&token) };
            }
        }
        _ => {}
    });
}

fn busy() -> bool {
    let terminals = crate::window::all_controllers().iter().any(|c| {
        c.terminals()
            .iter()
            .any(|v| v.is_working() || v.is_running_program())
    });
    terminals
        || crate::agent::sessions()
            .iter()
            .any(|s| crate::agent::is_busy(s.id))
}
