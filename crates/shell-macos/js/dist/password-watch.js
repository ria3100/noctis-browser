// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/shared/messages.ts
	const post = (name, body) => {
		window.webkit.messageHandlers[name].postMessage(body);
	};
	// src/entries/password-watch.ts
	let last = null;
	let waiting = false;
	const check = () => {
		waiting = false;
		const found = !!document.querySelector("input[type=password]");
		if (found !== last) {
			last = found;
			post("noctisPasswordField", found);
		}
	};
	const later = () => {
		if (!waiting) {
			waiting = true;
			setTimeout(check, 300);
		}
	};
	new MutationObserver(later).observe(document.documentElement, {
		childList: true,
		subtree: true,
		attributes: true,
		attributeFilter: ["type"]
	});
	check();
})();
