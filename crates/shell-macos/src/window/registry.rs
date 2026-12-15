// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 開いているブラウザのウィンドウの一覧と、ウィンドウやビューからの引き当て。

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSView, NSWindow};

use crate::window::WindowController;

thread_local! {
    /// 開いているブラウザのウィンドウ（開いた順）
    static CONTROLLERS: RefCell<Vec<Retained<WindowController>>> = const { RefCell::new(Vec::new()) };
}

/// いちばん手前のブラウザのウィンドウ（履歴や設定のウィンドウが手前にあっても、その後ろのもの）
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

/// `window` を受け持つブラウザのウィンドウ
pub(crate) fn controller_for_window(window: &NSWindow) -> Option<Retained<WindowController>> {
    all_controllers().into_iter().find(|c| {
        c.ivars()
            .window
            .get()
            .is_some_and(|w| std::ptr::eq(&raw const **w, window))
    })
}

/// `view` を載せているブラウザのウィンドウ
pub(crate) fn controller_for_view(view: &NSView) -> Option<Retained<WindowController>> {
    controller_for_window(&*view.window()?)
}

pub(crate) fn all_controllers() -> Vec<Retained<WindowController>> {
    CONTROLLERS.with(|c| c.borrow().clone())
}

/// 開いたウィンドウを一覧に加える（一覧が強参照を持ち、ウィンドウが閉じるまで保つ）
pub(crate) fn register(controller: &Retained<WindowController>) {
    CONTROLLERS.with(|c| c.borrow_mut().push(controller.clone()));
}

/// 閉じたウィンドウを一覧から外す
pub(crate) fn unregister(controller: &WindowController) {
    CONTROLLERS.with(|c| {
        c.borrow_mut()
            .retain(|c| !std::ptr::eq(&raw const **c, controller));
    });
}
