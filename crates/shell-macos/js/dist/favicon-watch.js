// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/shared/favicon.ts
	/** The page's icon URL, defaulting to /favicon.ico. */
	const faviconHref = () => {
		const links = [...document.querySelectorAll("link[rel~=\"icon\"], link[rel=\"apple-touch-icon\"]")];
		const link = links.find((l) => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
		return link ? link.href : new URL("/favicon.ico", location.href).href;
	};
	// src/shared/messages.ts
	const post = (name, body) => {
		window.webkit.messageHandlers[name].postMessage(body);
	};
	// src/entries/favicon-watch.ts
	let last = faviconHref();
	post("noctisFavicon", last);
	let waiting = false;
	const check = () => {
		waiting = false;
		const href = faviconHref();
		if (href !== last) {
			last = href;
			post("noctisFavicon", href);
		}
	};
	new MutationObserver(() => {
		if (!waiting) {
			waiting = true;
			setTimeout(check, 300);
		}
	}).observe(document.head || document.documentElement, {
		childList: true,
		subtree: true,
		attributes: true,
		attributeFilter: ["href", "rel"]
	});
})();
