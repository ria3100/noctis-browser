// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/entries/translation-bilingual.ts
	const collect = () => {
		const state = globalThis.noctisBilingual ??= {
			blocks: [],
			apply(start, texts) {
				texts.forEach((text, i) => {
					const block = this.blocks[start + i];
					if (!block || !block.isConnected) return;
					const line = document.createElement("noctis-translation");
					line.setAttribute("translate", "no");
					line.style.cssText = "display:block;margin-top:0.3em;opacity:0.72;font-size:0.95em;";
					line.textContent = text;
					block.appendChild(line);
				});
			},
			restore() {
				document.querySelectorAll("noctis-translation").forEach((line) => line.remove());
				this.blocks = [];
			}
		};
		state.blocks = [];
		const selector = "p, li, h1, h2, h3, h4, h5, h6, blockquote, dt, dd, td, th, figcaption, summary, caption";
		const skip = "script, style, noscript, template, textarea, code, pre, svg, math, [translate=\"no\"], .notranslate, [contenteditable]:not([contenteditable=\"false\"])";
		const texts = [];
		for (const block of (document.body ?? document.documentElement).querySelectorAll(selector)) {
			if (block.closest(skip) || block.querySelector(selector) || block.querySelector(":scope > noctis-translation")) continue;
			const text = block.innerText.trim().replace(/\s+/g, " ");
			if (!/\p{L}/u.test(text)) continue;
			state.blocks.push(block);
			texts.push(text);
		}
		const collected = {
			texts,
			paragraphs: texts.map((_, i) => i)
		};
		return JSON.stringify(collected);
	};
	return collect();
})();
