// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rejects cookie consent banners through the JavaScript APIs of major consent
//! management platforms rather than by clicking buttons.
//!
//! The platforms often load late, so the script polls for `WATCH_SECONDS`. Sites where the user
//! already chose, and sites with blocking disabled, are left alone. The script runs in the page
//! world because the APIs live there. Other banners are only hidden by cosmetic filters.

use objc2_foundation::{NSString, NSUserDefaults};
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
            title: "Cookie の同意を拒否".into(),
            description: Some(
                "主な同意管理ツール（OneTrust・Didomi・Cookiebot・Usercentrics）のバナーに、すべて拒否すると答えます。すでに選んだサイトと、ブロックを止めたサイトでは答えません"
                    .into(),
            ),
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
        let space = self.space_of(web_view);
        if crate::content_blocker::is_exception(space.as_deref(), &host) {
            return;
        }
        web_view.evaluate_script(crate::scripts::COOKIE_CONSENT, None);
    }
}
