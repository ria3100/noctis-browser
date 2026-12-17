// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/entries/cookie-consent.ts
	const WATCH_INTERVAL_MS = 500;
	const WATCH_SECONDS = 15;
	const page = window;
	if (!page.__noctisConsentWatch) {
		Object.defineProperty(window, "__noctisConsentWatch", { value: true });
		const done = /* @__PURE__ */ new Set();
		const attempt = (name, fn) => {
			if (done.has(name)) return;
			try {
				if (fn()) done.add(name);
			} catch {
				done.add(name);
			}
		};
		const quietly = (value) => Promise.resolve(value).catch(() => {});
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
				if (typeof d.shouldConsentBeCollected === "function" && !d.shouldConsentBeCollected()) return true;
				d.setUserDisagreeToAll();
				return true;
			});
			attempt("cookiebot", () => {
				const c = page.Cookiebot;
				if (!c || typeof c.submitCustomConsent !== "function") return false;
				if (c.hasResponse) return true;
				c.submitCustomConsent(false, false, false);
				return true;
			});
			attempt("usercentrics2", () => {
				const u = page.UC_UI;
				if (!u || typeof u.denyAllConsents !== "function") return false;
				if (typeof u.isInitialized === "function" && !u.isInitialized()) return false;
				if (typeof u.isConsentRequired === "function" && !u.isConsentRequired()) return true;
				quietly(Promise.resolve(u.denyAllConsents()).then(() => u.closeCMP && u.closeCMP()));
				return true;
			});
			attempt("usercentrics3", () => {
				const u = page.__ucCmp;
				if (!u || typeof u.denyAllConsents !== "function") return false;
				quietly(Promise.resolve(u.isConsentRequired ? u.isConsentRequired() : true).then((required) => {
					if (required) return Promise.resolve(u.denyAllConsents()).then(() => u.saveConsents && u.saveConsents());
				}));
				return true;
			});
		};
		let left = WATCH_SECONDS * 1e3 / WATCH_INTERVAL_MS;
		const timer = setInterval(() => {
			step();
			left -= 1;
			if (left <= 0 || done.size === 5) clearInterval(timer);
		}, WATCH_INTERVAL_MS);
		step();
	}
})();
