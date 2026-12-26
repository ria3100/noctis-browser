// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! macOS (AppKit + WebKit) browser.
//!
//! Each tab owns one WKWebView; only the selected tab's view is visible.

// WindowController's define_class! has many methods and exceeds the default macro recursion depth (128).
#![recursion_limit = "512"]

#[macro_use]
mod i18n;

mod agent;
mod agent_prompts;
mod agent_recipes;
mod app;
mod assistant;
mod chat;
mod cocoa;
mod content_blocker;
mod content_filters;
mod defaults;
mod downloads;
mod extensions;
mod favicon_cache;
mod find_bar;
mod https_only;
mod library;
mod link_status;
mod menu;
mod notifications;
mod page_backdrop;
mod page_url;
mod pdf;
mod profile;
mod profile_removal;
mod prompts;
mod reader;
mod scripts;
mod security;
mod session;
mod sheet;
mod sheet_gate;
mod shortcuts;
mod site_data;
mod site_permissions;
mod site_permissions_window;
mod sleep_guard;
mod space;
mod suggestions;
mod swift_ui;
mod swipe;
mod swipe_shadow;
mod terminal;
mod terminal_restore;
mod terminal_settings;
mod terminal_themes;
mod tour;
mod translate;
mod ui;
mod user_profile;
mod webkit;
mod window;

use objc2::MainThreadMarker;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::NSApplicationActivationPolicy;

use crate::app::{APP_CONTROLLER, AppController};
use crate::menu::build_main_menu;

fn main() {
    terminal::prepare_environment();
    let mtm = MainThreadMarker::new().expect("must run on the main thread");
    let app = app::shared_application(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setMainMenu(Some(&build_main_menu(mtm)));

    let controller = AppController::new(mtm);
    // NSApplication holds its delegate weakly, so keep it alive until exit.
    APP_CONTROLLER.with(|c| {
        let _ = c.set(controller.clone());
    });
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    // Rebuild the Bookmarks and Extensions menus right before they open.
    if let Some(menu) = menu::bookmarks_menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }
    if let Some(menu) = menu::extensions_menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }
    if let Some(menu) = menu::recently_closed_menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }
    if let Some(menu) = menu::closed_terminals_menu() {
        menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));
    }

    #[expect(
        deprecated,
        reason = "activate() sometimes fails to bring the app in front of other apps"
    )]
    app.activateIgnoringOtherApps(true);
    app.run();
}
