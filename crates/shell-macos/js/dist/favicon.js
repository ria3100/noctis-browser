// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/shared/favicon.ts
	/** The page's icon URL, defaulting to /favicon.ico. */
	const faviconHref = () => {
		const links = [...document.querySelectorAll("link[rel~=\"icon\"], link[rel=\"apple-touch-icon\"]")];
		const link = links.find((l) => /(^|\s)icon(\s|$)/i.test(l.rel)) || links[0];
		return link ? link.href : new URL("/favicon.ico", location.href).href;
	};
	return faviconHref();
})();
