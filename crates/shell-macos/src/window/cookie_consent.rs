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

const WATCH_INTERVAL_MS: u32 = 500;
const WATCH_SECONDS: u32 = 15;

/// `{interval}` and `{times}` are substituted. Each platform is tried once, as soon as its API is ready.
const REJECT_SCRIPT: &str = r"(() => {
  if (window.__noctisConsentWatch) return;
  Object.defineProperty(window, '__noctisConsentWatch', { value: true });
  const done = new Set();
  // fn returns true when finished and false when the API is not ready yet.
  const attempt = (name, fn) => {
    if (done.has(name)) return;
    try {
      if (fn()) done.add(name);
    } catch (e) {
      done.add(name);
    }
  };
  const quietly = (value) => Promise.resolve(value).catch(() => {});
  const step = () => {
    attempt('onetrust', () => {
      const ot = window.OneTrust;
      if (!ot || typeof ot.RejectAll !== 'function') return false;
      if (typeof ot.IsAlertBoxClosed === 'function' && ot.IsAlertBoxClosed()) return true;
      ot.RejectAll();
      return true;
    });
    attempt('didomi', () => {
      const d = window.Didomi;
      if (!d || typeof d.setUserDisagreeToAll !== 'function') return false;
      if (typeof d.isReady === 'function' && !d.isReady()) return false;
      if (typeof d.shouldConsentBeCollected === 'function' && !d.shouldConsentBeCollected()) return true;
      d.setUserDisagreeToAll();
      return true;
    });
    attempt('cookiebot', () => {
      const c = window.Cookiebot;
      if (!c || typeof c.submitCustomConsent !== 'function') return false;
      if (c.hasResponse) return true;
      // Decline preferences, statistics and marketing.
      c.submitCustomConsent(false, false, false);
      return true;
    });
    attempt('usercentrics2', () => {
      const u = window.UC_UI;
      if (!u || typeof u.denyAllConsents !== 'function') return false;
      if (typeof u.isInitialized === 'function' && !u.isInitialized()) return false;
      if (typeof u.isConsentRequired === 'function' && !u.isConsentRequired()) return true;
      quietly(Promise.resolve(u.denyAllConsents()).then(() => u.closeCMP && u.closeCMP()));
      return true;
    });
    attempt('usercentrics3', () => {
      const u = window.__ucCmp;
      if (!u || typeof u.denyAllConsents !== 'function') return false;
      quietly(Promise.resolve(u.isConsentRequired ? u.isConsentRequired() : true).then((required) => {
        if (required) return Promise.resolve(u.denyAllConsents()).then(() => u.saveConsents && u.saveConsents());
      }));
      return true;
    });
  };
  let left = {times};
  const timer = setInterval(() => {
    step();
    left -= 1;
    if (left <= 0 || done.size === 5) clearInterval(timer);
  }, {interval});
  step();
})();";

pub(crate) fn enabled() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_ENABLED);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_enabled(enabled: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(enabled, &NSString::from_str(DEFAULTS_ENABLED));
}

fn reject_script() -> String {
    REJECT_SCRIPT
        .replace("{interval}", &WATCH_INTERVAL_MS.to_string())
        .replace(
            "{times}",
            &(WATCH_SECONDS * 1000 / WATCH_INTERVAL_MS).to_string(),
        )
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
        web_view.evaluate_script(&reject_script(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_has_no_placeholders() {
        let script = reject_script();
        assert!(!script.contains("{interval}") && !script.contains("{times}"));
        assert!(script.contains("let left = 30;"));
    }
}
