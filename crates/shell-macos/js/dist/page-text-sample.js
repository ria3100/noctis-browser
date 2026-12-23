// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/shared/text-sample.ts
	const SKIPPED = "script, style, noscript, template, textarea, code, pre, kbd, samp, var, svg, math, [translate=\"no\"], .notranslate, [hidden], [aria-hidden=\"true\"]";
	const textSample = (root, limit) => {
		if (!root) return "";
		const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, { acceptNode: (node) => !/\p{L}/u.test(node.data) || node.parentElement?.closest(SKIPPED) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT });
		let sample = "";
		while (sample.length < limit && walker.nextNode()) sample += `${walker.currentNode.nodeValue?.trim().replace(/\s+/g, " ") ?? ""}\n`;
		return sample.slice(0, limit);
	};
	return textSample(document.body, 600);
})();
