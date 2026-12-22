// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Registry of open browser windows and lookup from a window or view.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSView, NSWindow};

use crate::window::WindowController;

thread_local! {
    /// In opening order.
    static CONTROLLERS: RefCell<Vec<Retained<WindowController>>> = const { RefCell::new(Vec::new()) };
}

/// The frontmost browser window, ignoring auxiliary windows (history, settings) in front of it.
pub(crate) fn front_controller() -> Option<Retained<WindowController>> {
    let controllers = all_controllers();
    let mtm = MainThreadMarker::new()?;
    for window in &NSApplication::sharedApplication(mtm).orderedWindows() {
        if let Some(controller) = controllers.iter().find(|c| {
            c.ivars()
                .window
                .get()
                .is_some_and(|w| std::ptr::eq(&raw const **w, &raw const *window))
        }) {
            return Some(controller.clone());
        }
    }
    controllers.last().cloned()
}

/// The frontmost window that is not private, if any.
pub(crate) fn front_normal_controller() -> Option<Retained<WindowController>> {
    let mtm = MainThreadMarker::new()?;
    NSApplication::sharedApplication(mtm)
        .orderedWindows()
        .iter()
        .filter_map(|window| controller_for_window(&window))
        .find(|c| !c.is_private())
        .or_else(|| all_controllers().into_iter().rfind(|c| !c.is_private()))
}

pub(crate) fn controller_for_window(window: &NSWindow) -> Option<Retained<WindowController>> {
    all_controllers().into_iter().find(|c| {
        c.ivars()
            .window
            .get()
            .is_some_and(|w| std::ptr::eq(&raw const **w, window))
    })
}

pub(crate) fn controller_for_view(view: &NSView) -> Option<Retained<WindowController>> {
    controller_for_window(&*view.window()?)
}

pub(crate) fn all_controllers() -> Vec<Retained<WindowController>> {
    CONTROLLERS.with(|c| c.borrow().clone())
}

/// The registry holds a strong reference until the window closes.
pub(crate) fn register(controller: &Retained<WindowController>) {
    CONTROLLERS.with(|c| c.borrow_mut().push(controller.clone()));
}

pub(crate) fn unregister(controller: &WindowController) {
    CONTROLLERS.with(|c| {
        c.borrow_mut()
            .retain(|c| !std::ptr::eq(&raw const **c, controller));
    });
}
