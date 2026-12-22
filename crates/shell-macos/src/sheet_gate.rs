// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! While a browser window shows a sheet, menu actions (other than editing and quitting) reach only
//! the sheet, never the window behind it: its menu items are disabled and their shortcuts do
//! nothing.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSView, NSWindow};

use crate::window::controller_for_window;

/// Actions that keep working with a sheet in front (they act on the focused field or the app).
fn always_allowed(action: Sel) -> bool {
    [
        sel!(cut:),
        sel!(copy:),
        sel!(paste:),
        sel!(pasteAsPlainText:),
        sel!(pasteAndMatchStyle:),
        sel!(delete:),
        sel!(selectAll:),
        sel!(undo:),
        sel!(redo:),
        sel!(terminate:),
    ]
    .contains(&action)
}

/// The sheet shown on the key or main browser window, if any.
fn browser_sheet(app: &NSApplication) -> Option<Retained<NSWindow>> {
    let key_sheet = app.keyWindow().filter(|w| {
        w.sheetParent()
            .is_some_and(|p| controller_for_window(&p).is_some())
    });
    key_sheet.or_else(|| {
        app.mainWindow()
            .filter(|w| controller_for_window(w).is_some())
            .and_then(|w| w.attachedSheet())
    })
}

/// Whether `target` belongs to `sheet`: one of its views, the sheet itself or its delegate.
fn in_sheet(target: &AnyObject, sheet: &NSWindow) -> bool {
    let same = |a: &AnyObject, b: &AnyObject| std::ptr::eq(a, b);
    let delegate_is_target = sheet
        .delegate()
        .is_some_and(|d| same(objc2::runtime::ProtocolObject::as_ref(&*d), target));
    target
        .downcast_ref::<NSView>()
        .is_some_and(|v| v.window().is_some_and(|w| same(&w, sheet)))
        || same(target, sheet)
        || delegate_is_target
}

/// Whether the app object or its delegate handles `action` itself (not by forwarding it to the
/// front browser window).
fn handled_by_app(target: &AnyObject, action: Sel, app: &NSApplication) -> bool {
    let is_app = std::ptr::eq(target, &**app as &AnyObject);
    let is_delegate = target.downcast_ref::<crate::app::AppController>().is_some();
    (is_app || is_delegate) && target.class().instance_method(action).is_some()
}

/// `target` (what AppKit found for `action`), or null when a browser window's sheet is in front
/// and `target` is outside it.
pub(crate) fn filter_target(action: Option<Sel>, target: *mut AnyObject) -> *mut AnyObject {
    let Some(mtm) = MainThreadMarker::new() else {
        return target;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: AppKit returns a valid object or null.
    let Some(found) = (unsafe { target.as_ref() }) else {
        return target;
    };
    let blocked = action.is_some_and(|action| {
        !always_allowed(action)
            && browser_sheet(&app).is_some_and(|sheet| {
                !in_sheet(found, &sheet) && !handled_by_app(found, action, &app)
            })
    });
    if blocked {
        std::ptr::null_mut()
    } else {
        target
    }
}
