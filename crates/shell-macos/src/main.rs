// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS（AppKit + WebKit）版のブラウザ。
//!
//! タブごとに WKWebView を 1 つ持ち、表示中のタブ以外は非表示にする。
//! キー入力・IME・スクロール・カーソル・コンテキストメニュー・`<select>` などは WKWebView が処理する。

// WindowController の define_class! はメソッドが多く、マクロの展開が既定の深さ（128）を超える
#![recursion_limit = "256"]

mod agent;
mod agent_prompts;
mod agent_recipes;
mod app;
mod assistant;
mod chat;
mod cocoa;
mod content_blocker;
mod content_filters;
mod downloads;
mod extensions;
mod find_bar;
mod library;
mod link_status;
mod menu;
mod notifications;
mod pdf;
mod profile;
mod prompts;
mod reader;
mod security;
mod session;
mod shortcuts;
mod site_data;
mod site_permissions;
mod site_permissions_window;
mod space;
mod suggestions;
mod terminal;
mod translate;
mod ui;
mod webkit;
mod window;

use objc2::MainThreadMarker;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

use crate::app::{APP_CONTROLLER, AppController};
use crate::menu::build_main_menu;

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
    if let Some(menu) = menu::bookmarks_menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }
    // 「拡張機能」メニューも、開く前に表示中のスペースの拡張を並べ直す
    if let Some(menu) = menu::extensions_menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }

    #[expect(
        deprecated,
        reason = "activate() では他のアプリの前に出ないことがあるため"
    )]
    app.activateIgnoringOtherApps(true);
    app.run();
}
