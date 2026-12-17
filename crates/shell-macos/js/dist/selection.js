// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/entries/selection.ts
	const selection = () => {
		const s = window.getSelection();
		if (!s || s.isCollapsed || s.rangeCount === 0) return null;
		const r = s.getRangeAt(0).getBoundingClientRect();
		const info = {
			text: String(s),
			x: r.left,
			y: r.top,
			w: r.width,
			h: r.height
		};
		return JSON.stringify(info);
	};
	return selection();
})();
