// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS（AppKit + WebKit）版のブラウザ。
//!
//! タブごとに WKWebView を 1 つ持ち、表示中のタブ以外は非表示にする。
//! キー入力・IME・スクロール・カーソル・コンテキストメニュー・`<select>` などは WKWebView が処理する。

mod app;
mod downloads;
mod find_bar;
mod library;
mod menu;
mod notifications;
mod pdf;
mod profile;
mod prompts;
mod security;
mod session;
mod site_data;
mod suggestions;
mod terminal;
mod ui;
mod webkit;
mod window;

use objc2::MainThreadMarker;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::NSString;

use crate::app::{APP_CONTROLLER, AppController};
use crate::menu::{BOOKMARKS_MENU_TITLE, build_main_menu};

fn main() {
    terminal::prepare_environment();
    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&build_main_menu(mtm)));

    let controller = AppController::new(mtm);
    // NSApplication の delegate は弱参照なので、終了まで持っておく
    APP_CONTROLLER.with(|c| {
        let _ = c.set(controller.clone());
    });
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    // 「ブックマーク」メニューは開く前にブックマークを並べ直す
    if let Some(menu) = app
        .mainMenu()
        .and_then(|m| m.itemWithTitle(&NSString::from_str(BOOKMARKS_MENU_TITLE)))
        .and_then(|item| item.submenu())
    {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }

    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    app.run();
}
