// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページからのダイアログ（alert / confirm / prompt / ファイル選択）をシートで表示する。
//!
//! WebKit から渡される完了ハンドラは必ず 1 回だけ呼ぶ（呼ばないとページが止まり、
//! 2 回呼ぶと WebKit が例外を投げる）。

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSURL};
use objc2_web_kit::WKOpenPanelParameters;

use crate::AppDelegate;

const ALERT_TITLE: &str = "このページからのメッセージ";
const OK: &str = "OK";
const CANCEL: &str = "キャンセル";

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

impl AppDelegate {
    pub(crate) fn present_alert(&self, message: &NSString, done: RcBlock<dyn Fn()>) {
        self.alert_sheet(&message.to_string(), &[OK], None, move |_| done.call(()));
    }

    pub(crate) fn present_confirm(&self, message: &NSString, done: RcBlock<dyn Fn(Bool)>) {
        self.alert_sheet(&message.to_string(), &[OK, CANCEL], None, move |ok| {
            done.call((Bool::new(ok),))
        });
    }

    pub(crate) fn present_text_input(
        &self,
        prompt: &NSString,
        default_text: Option<&NSString>,
        done: RcBlock<dyn Fn(*mut NSString)>,
    ) {
        let field = NSTextField::textFieldWithString(
            default_text
                .map(|t| t.to_string())
                .as_deref()
                .map(ns)
                .as_deref()
                .unwrap_or(&ns("")),
            self.mtm(),
        );
        field.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(260.0, 24.0),
        ));
        let field_for_handler = field.clone();
        self.alert_sheet(
            &prompt.to_string(),
            &[OK, CANCEL],
            Some(&field),
            move |ok| {
                if ok {
                    let value = field_for_handler.stringValue();
                    done.call((Retained::as_ptr(&value).cast_mut(),));
                } else {
                    done.call((std::ptr::null_mut(),));
                }
            },
        );
    }

    pub(crate) fn present_open_panel(
        &self,
        parameters: &WKOpenPanelParameters,
        done: RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
    ) {
        let Some(window) = self.ivars().window.get().cloned() else {
            done.call((std::ptr::null_mut(),));
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        unsafe {
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(parameters.allowsDirectories());
            panel.setAllowsMultipleSelection(parameters.allowsMultipleSelection());
        }
        let panel_for_handler = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response == NSModalResponseOK {
                let urls = panel_for_handler.URLs();
                done.call((Retained::as_ptr(&urls).cast_mut(),));
            } else {
                done.call((std::ptr::null_mut(),));
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }

    /// NSAlert をシートで表示し、閉じたら `on_close(最初のボタンが押されたか)` を呼ぶ。
    fn alert_sheet(
        &self,
        message: &str,
        buttons: &[&str],
        accessory: Option<&NSView>,
        on_close: impl Fn(bool) + 'static,
    ) {
        let Some(window) = self.ivars().window.get().cloned() else {
            on_close(false);
            return;
        };
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&ns(ALERT_TITLE));
        alert.setInformativeText(&ns(message));
        for button in buttons {
            alert.addButtonWithTitle(&ns(button));
        }
        if let Some(accessory) = accessory {
            alert.setAccessoryView(Some(accessory));
            alert.layout();
            alert.window().setInitialFirstResponder(Some(accessory));
        }

        let sheet: Retained<NSWindow> = alert.window();
        self.ivars().sheets.borrow_mut().push(sheet.clone());
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if let Some(delegate) = crate::app_delegate() {
                delegate
                    .ivars()
                    .sheets
                    .borrow_mut()
                    .retain(|s| !std::ptr::eq(&**s, &*sheet));
            }
            on_close(response == NSAlertFirstButtonReturn);
        });
        alert.beginSheetModalForWindow_completionHandler(&window, Some(&handler));
    }
}
