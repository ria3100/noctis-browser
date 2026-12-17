// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/entries/console-capture.ts
	const LEVELS = [
		"log",
		"info",
		"warn",
		"error",
		"debug"
	];
	const start = () => {
		if (window.__noctisConsole) return false;
		const buffer = [];
		const format = (value) => {
			try {
				if (value instanceof Error) return String(value) + (/\d/.test(value.stack || "") ? "\n" + value.stack : "");
				if (typeof value === "object" && value !== null) return JSON.stringify(value).slice(0, 2e3);
				return String(value);
			} catch {
				return String(value);
			}
		};
		const push = (level, values) => {
			buffer.push({
				level,
				time: (/* @__PURE__ */ new Date()).toISOString(),
				text: Array.from(values).map(format).join(" ").slice(0, 4e3)
			});
			if (buffer.length > 500) buffer.shift();
		};
		for (const level of LEVELS) {
			const original = console[level];
			console[level] = function(...values) {
				push(level, values);
				return original.apply(this, values);
			};
		}
		addEventListener("error", (event) => {
			if (event.target && event.target !== window) {
				const el = event.target;
				push("error", [`Failed to load <${el.tagName?.toLowerCase()}> ${el.src || el.href || ""}`]);
			} else {
				const where = event.filename ? ` (${event.filename}:${event.lineno}:${event.colno})` : "";
				push("error", [`Uncaught ${event.message}${where}`]);
			}
		}, true);
		addEventListener("unhandledrejection", (event) => push("error", ["Unhandled promise rejection: " + format(event.reason)]));
		Object.defineProperty(window, "__noctisConsole", {
			value: buffer,
			enumerable: false
		});
		return true;
	};
	return start();
})();
