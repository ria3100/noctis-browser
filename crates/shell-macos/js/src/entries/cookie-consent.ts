// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Rejects non-essential cookies through the APIs of common consent platforms, polling for
// WATCH_SECONDS until each platform's API is ready. Runs in the page world.

const WATCH_INTERVAL_MS = 500;
const WATCH_SECONDS = 15;

/* eslint-disable typescript/no-explicit-any -- these are third-party page globals */
type PageGlobals = Window & {
  __noctisConsentWatch?: boolean;
  OneTrust?: any;
  Didomi?: any;
  Cookiebot?: any;
  UC_UI?: any;
  __ucCmp?: any;
};
/* eslint-enable typescript/no-explicit-any */

const page = window as PageGlobals;

if (!page.__noctisConsentWatch) {
  Object.defineProperty(window, "__noctisConsentWatch", { value: true });
  const done = new Set<string>();
  // `fn` returns true when finished and false when the API is not ready yet.
  const attempt = (name: string, fn: () => boolean) => {
    if (done.has(name)) return;
    try {
      if (fn()) done.add(name);
    } catch {
      done.add(name);
    }
  };
  const quietly = (value: unknown) => Promise.resolve(value).catch(() => {});
  const step = () => {
    attempt("onetrust", () => {
      const ot = page.OneTrust;
      if (!ot || typeof ot.RejectAll !== "function") return false;
      if (typeof ot.IsAlertBoxClosed === "function" && ot.IsAlertBoxClosed()) return true;
      ot.RejectAll();
      return true;
    });
    attempt("didomi", () => {
      const d = page.Didomi;
      if (!d || typeof d.setUserDisagreeToAll !== "function") return false;
      if (typeof d.isReady === "function" && !d.isReady()) return false;
      if (typeof d.shouldConsentBeCollected === "function" && !d.shouldConsentBeCollected()) {
        return true;
      }
      d.setUserDisagreeToAll();
      return true;
    });
    attempt("cookiebot", () => {
      const c = page.Cookiebot;
      if (!c || typeof c.submitCustomConsent !== "function") return false;
      if (c.hasResponse) return true;
      // Decline preferences, statistics and marketing.
      c.submitCustomConsent(false, false, false);
      return true;
    });
    attempt("usercentrics2", () => {
      const u = page.UC_UI;
      if (!u || typeof u.denyAllConsents !== "function") return false;
      if (typeof u.isInitialized === "function" && !u.isInitialized()) return false;
      if (typeof u.isConsentRequired === "function" && !u.isConsentRequired()) return true;
      void quietly(Promise.resolve(u.denyAllConsents()).then(() => u.closeCMP && u.closeCMP()));
      return true;
    });
    attempt("usercentrics3", () => {
      const u = page.__ucCmp;
      if (!u || typeof u.denyAllConsents !== "function") return false;
      void quietly(
        Promise.resolve(u.isConsentRequired ? u.isConsentRequired() : true).then((required) => {
          if (required) {
            return Promise.resolve(u.denyAllConsents()).then(
              () => u.saveConsents && u.saveConsents(),
            );
          }
          return undefined;
        }),
      );
      return true;
    });
  };
  let left = (WATCH_SECONDS * 1000) / WATCH_INTERVAL_MS;
  const timer = setInterval(() => {
    step();
    left -= 1;
    if (left <= 0 || done.size === 5) clearInterval(timer);
  }, WATCH_INTERVAL_MS);
  step();
}
