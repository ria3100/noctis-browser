// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/entries/translation-collect.ts
	const collect = () => {
		const state = globalThis.noctisTranslation ??= {
			nodes: [],
			originals: /* @__PURE__ */ new Map(),
			apply(start, texts) {
				texts.forEach((text, i) => {
					const node = this.nodes[start + i];
					if (!node || !node.isConnected) return;
					if (!this.originals.has(node)) this.originals.set(node, node.data);
					const [, lead = "", trail = ""] = node.data.match(/^(\s*)[\s\S]*?(\s*)$/) ?? [];
					node.data = lead + text + trail;
				});
			},
			restore() {
				for (const [node, text] of this.originals) node.data = text;
				this.originals.clear();
				this.nodes = [];
			}
		};
		const skip = "script, style, noscript, template, textarea, code, pre, kbd, samp, var, svg, math, [translate=\"no\"], .notranslate, [contenteditable]:not([contenteditable=\"false\"])";
		const walker = document.createTreeWalker(document.body ?? document.documentElement, NodeFilter.SHOW_TEXT, { acceptNode: (node) => !/\p{L}/u.test(node.data) || state.originals.has(node) || node.parentElement?.closest(skip) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT });
		state.nodes = [];
		const texts = [];
		const paragraphs = [];
		const blockIds = /* @__PURE__ */ new Map();
		const blockOf = (node) => {
			let element = node.parentElement;
			while (element && element.parentElement && getComputedStyle(element).display.startsWith("inline")) element = element.parentElement;
			if (!blockIds.has(element)) blockIds.set(element, blockIds.size);
			return blockIds.get(element) ?? 0;
		};
		while (walker.nextNode()) {
			const node = walker.currentNode;
			state.nodes.push(node);
			texts.push(node.data.trim().replace(/\s+/g, " "));
			paragraphs.push(blockOf(node));
		}
		return JSON.stringify({
			texts,
			paragraphs
		});
	};
	return collect();
})();
