// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/shared/blank-page.ts
	/** More elements than this count as a page with something to show. */
	const MAX_ELEMENTS = 200;
	/** Media up to this many pixels is a tracking pixel. */
	const MIN_MEDIA_AREA = 16;
	const POLL_MS = 200;
	const INVISIBLE = "script, style, template, noscript, link, meta, title, base";
	const DRAWS_ITSELF = "img, svg, canvas, video, audio, iframe, object, embed, input, button, select, textarea, progress, meter, hr";
	const hasBackground = (element) => {
		const style = getComputedStyle(element);
		const color = style.backgroundColor;
		return color !== "" && color !== "transparent" && color !== "rgba(0, 0, 0, 0)" || style.backgroundImage !== "" && style.backgroundImage !== "none";
	};
	const hasText = (element) => [...element.childNodes].some((node) => node.nodeType === Node.TEXT_NODE && (node.nodeValue ?? "").trim() !== "");
	const draws = (element) => {
		if (element.matches(INVISIBLE) || !element.checkVisibility()) return false;
		const { width, height } = element.getBoundingClientRect();
		if (element.matches(DRAWS_ITSELF)) return width * height > MIN_MEDIA_AREA;
		return hasText(element) || element.shadowRoot !== null || element.localName.includes("-") || width * height > 0 && hasBackground(element);
	};
	/**
	* Whether the page shows only the web view's own background. In doubt it is not blank, and text
	* that is merely transparent counts as shown.
	*/
	const isBlank = (page) => {
		const { body, documentElement: root } = page;
		if (root?.localName !== "html" || body?.localName !== "body") return false;
		if (body.getElementsByTagName("*").length > MAX_ELEMENTS) return false;
		return !hasBackground(root) && ![body, ...body.querySelectorAll("*")].some(draws);
	};
	/** Resolves once the page is no longer blank. */
	const filled = (page) => new Promise((resolve) => {
		let timer = 0;
		const observer = new MutationObserver(() => check());
		const check = () => {
			if (isBlank(page)) return;
			observer.disconnect();
			window.clearInterval(timer);
			page.removeEventListener("load", check, true);
			resolve();
		};
		observer.observe(page, {
			attributes: true,
			characterData: true,
			childList: true,
			subtree: true
		});
		page.addEventListener("load", check, true);
		timer = window.setInterval(check, POLL_MS);
		check();
	});
	return filled(document);
})();
