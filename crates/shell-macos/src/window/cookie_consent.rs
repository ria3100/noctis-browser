// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rejects cookie consent banners through the JavaScript APIs of major consent
//! management platforms rather than by clicking buttons.
//!
//! The platforms often load late, so the script polls for `WATCH_SECONDS`. Sites where the user
//! already chose, and sites with blocking disabled, are left alone. The script runs in the page
//! world because the APIs live there, without counting as a click. Other banners are only hidden
//! by cosmetic filters.

use objc2::runtime::AnyObject;
use objc2_foundation::{NSError, NSObjectProtocol, NSString, NSUserDefaults};
use objc2_web_kit::WKWebView;

use super::WindowController;
use crate::cocoa::WebViewExt;

/// NSUserDefaults key; enabled when unset.
const DEFAULTS_ENABLED: &str = "RejectCookieConsent";

pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
}

impl WindowController {
    pub(super) fn cookie_consent_row(&self) -> super::settings_window::Row {
        super::settings_window::Row {
            title: tr!("privacy-cookie-consent"),
            description: None,
            help: Some(tr!("privacy-cookie-consent-description")),
            reveal: false,
            control: self.settings_switch(enabled(), objc2::sel!(rejectCookieConsentChanged:)),
        }
    }

    pub(crate) fn reject_cookie_consent(&self, web_view: &WKWebView) {
        if !enabled() {
            return;
        }
        let Some(url) = web_view.url() else {
            return;
        };
        let scheme = url.scheme().map(|s| s.to_string());
        if !matches!(scheme.as_deref(), Some("http" | "https")) {
            return;
        }
        let Some(host) = url.host().map(|h| h.to_string()) else {
            return;
        };
        if self
            .data_scope_of(web_view)
            .is_none_or(|scope| crate::content_blocker::is_exception(&scope, &host))
        {
            return;
        }
        evaluate_without_user_gesture(web_view, crate::scripts::COOKIE_CONSENT);
    }
}

/// Runs `script` in the page's world without counting it as a click, so that page functions it
/// calls (consent managers' own APIs) can't open pop-ups. Private API; skipped if missing.
fn evaluate_without_user_gesture(web_view: &WKWebView, script: &str) {
    let selector = objc2::sel!(_evaluateJavaScriptWithoutUserGesture:completionHandler:);
    if !web_view.respondsToSelector(selector) {
        return;
    }
    let completion: Option<&block2::DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>> = None;
    // SAFETY: The web view responds to this private method, which takes an NSString and a
    // completion block (nil here) and returns nothing.
    unsafe {
        let _: () = objc2::msg_send![
            web_view,
            _evaluateJavaScriptWithoutUserGesture: &*NSString::from_str(script),
            completionHandler: completion
        ];
    }
}
