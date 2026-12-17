// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/page/refs.ts
	const refs = /* @__PURE__ */ new Map();
	const refOf = /* @__PURE__ */ new WeakMap();
	let lastRef = 0;
	const remember = (el) => {
		const known = refOf.get(el);
		if (known && refs.get(known)?.deref() === el) return known;
		const ref = `e${++lastRef}`;
		refs.set(ref, new WeakRef(el));
		refOf.set(el, ref);
		return ref;
	};
	const forgetGone = () => {
		for (const [ref, weak] of refs) {
			const el = weak.deref();
			if (!el || !el.isConnected) refs.delete(ref);
		}
	};
	const element = (ref) => {
		const el = refs.get(ref)?.deref();
		if (!el || !el.isConnected) throw new Error(`element ${ref} is no longer on the page; use the latest outline`);
		return el;
	};
	/** The element given by `ref` or `selector`, or null when neither is given. */
	const target = (ref, selector) => {
		if (ref) return element(ref);
		if (selector) {
			const el = document.querySelector(selector);
			if (!el) throw new Error(`no element matches ${selector}`);
			return el;
		}
		return null;
	};
	// src/page/actions.ts
	const pointer = (el, type, x, y) => {
		const init = {
			bubbles: true,
			cancelable: true,
			composed: true,
			clientX: x,
			clientY: y,
			button: 0,
			view: window
		};
		if (type.startsWith("pointer")) return el.dispatchEvent(new PointerEvent(type, {
			...init,
			pointerId: 1,
			pointerType: "mouse",
			isPrimary: true
		}));
		return el.dispatchEvent(new MouseEvent(type, init));
	};
	const KEY_CODES = {
		Enter: 13,
		Escape: 27,
		Tab: 9,
		Backspace: 8,
		ArrowUp: 38,
		ArrowDown: 40,
		ArrowLeft: 37,
		ArrowRight: 39,
		" ": 32
	};
	const keyInit = (key) => {
		const code = key.length === 1 ? /[a-z]/i.test(key) ? "Key" + key.toUpperCase() : "" : key;
		const keyCode = KEY_CODES[key] ?? (key.length === 1 ? key.toUpperCase().charCodeAt(0) : 0);
		return {
			key,
			code,
			keyCode,
			which: keyCode,
			bubbles: true,
			cancelable: true,
			composed: true
		};
	};
	const press = (el, key) => {
		const init = keyInit(key);
		const allowed = el.dispatchEvent(new KeyboardEvent("keydown", init));
		if (allowed && key.length === 1) el.dispatchEvent(new KeyboardEvent("keypress", init));
		if (allowed && key === "Enter") el.dispatchEvent(new KeyboardEvent("keypress", init));
		el.dispatchEvent(new KeyboardEvent("keyup", init));
		return allowed;
	};
	const setValue = (el, text) => {
		if (el.isContentEditable) {
			el.focus();
			document.execCommand("selectAll", false);
			document.execCommand("insertText", false, text);
			return;
		}
		const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
		const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
		if (setter) setter.call(el, text);
		else el.value = text;
		el.dispatchEvent(new InputEvent("input", {
			bubbles: true,
			composed: true,
			inputType: "insertText",
			data: text
		}));
		el.dispatchEvent(new Event("change", { bubbles: true }));
	};
	const submitFrom = (el) => {
		const form = el.form || el.closest?.("form");
		if (form) {
			if (form.requestSubmit) form.requestSubmit();
			else form.submit();
			return "submitted the form";
		}
		return "pressed Enter";
	};
	const click = (ref) => {
		const el = element(ref);
		el.scrollIntoView({
			block: "center",
			inline: "center",
			behavior: "instant"
		});
		const rect = el.getBoundingClientRect();
		const x = rect.left + rect.width / 2;
		const y = rect.top + rect.height / 2;
		const top = document.elementFromPoint(x, y);
		const target = top && (el === top || el.contains(top)) ? top : el;
		pointer(target, "pointerdown", x, y);
		pointer(target, "mousedown", x, y);
		if (typeof target.focus === "function") target.focus({ preventScroll: true });
		pointer(target, "pointerup", x, y);
		pointer(target, "mouseup", x, y);
		pointer(target, "click", x, y);
		return { done: `clicked ${ref}` };
	};
	const type = (ref, text, submit) => {
		const el = element(ref);
		el.scrollIntoView({
			block: "center",
			behavior: "instant"
		});
		if (typeof el.focus === "function") el.focus({ preventScroll: true });
		setValue(el, text);
		if (!submit) return { done: `typed into ${ref}` };
		return { done: press(el, "Enter") ? submitFrom(el) : "pressed Enter (the page handled it)" };
	};
	const pressKey = (key) => {
		const el = document.activeElement || document.body;
		if (press(el, key) && key === "Enter" && el instanceof HTMLInputElement) return { done: submitFrom(el) };
		return { done: `pressed ${key}` };
	};
	const select = (ref, value) => {
		const el = element(ref);
		if (!(el instanceof HTMLSelectElement)) throw new Error(`${ref} is not a select element; click it instead`);
		const option = Array.from(el.options).find((o) => o.value === value) || Array.from(el.options).find((o) => o.label.trim() === value.trim());
		if (!option) throw new Error(`no option "${value}" in ${ref}`);
		setValue(el, option.value);
		return { done: `selected "${option.label.trim()}"` };
	};
	const scroll = (direction, ref) => {
		if (ref) {
			element(ref).scrollIntoView({
				block: "center",
				behavior: "instant"
			});
			return { done: `scrolled ${ref} into view` };
		}
		const amount = window.innerHeight * .8 * (direction === "up" ? -1 : 1);
		window.scrollBy({
			top: amount,
			behavior: "instant"
		});
		return {
			done: `scrolled ${direction === "up" ? "up" : "down"}`,
			at_top: window.scrollY <= 0,
			at_bottom: window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2
		};
	};
	// src/shared/secret.ts
	const SECRET_AUTOCOMPLETE = /* @__PURE__ */ new Set([
		"current-password",
		"new-password",
		"one-time-code",
		"cc-number",
		"cc-csc",
		"cc-exp",
		"cc-exp-month",
		"cc-exp-year"
	]);
	const SECRET_NAME = /card.?num|cc.?num|cvc|cvv|csc|security.?code|otp|one.?time|totp|passcode|verification.?code/i;
	const isSecretField = (el) => {
		if (!(el instanceof HTMLInputElement)) return false;
		if (el.type === "password") return true;
		return (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/).some((t) => SECRET_AUTOCOMPLETE.has(t)) || SECRET_NAME.test(`${el.name} ${el.id}`);
	};
	/** outerHTML with the value attribute of secret fields replaced. */
	const safeOuterHTML = (el) => {
		const inputs = (root) => root instanceof HTMLInputElement ? [root] : Array.from(root.querySelectorAll("input"));
		const original = inputs(el);
		if (!original.some((i) => isSecretField(i) && i.hasAttribute("value"))) return el.outerHTML;
		const copy = el.cloneNode(true);
		const copied = inputs(copy);
		original.forEach((input, index) => {
			if (isSecretField(input)) copied[index]?.setAttribute("value", "(hidden)");
		});
		return copy.outerHTML;
	};
	// src/shared/text.ts
	/** Collapses whitespace and cuts to `max` characters with an ellipsis. */
	const clean = (text, max = 80) => {
		const t = (text || "").replace(/\s+/g, " ").trim();
		return t.length > max ? t.slice(0, max - 1) + "…" : t;
	};
	// src/page/outline.ts
	const MAX_ELEMENTS = 600;
	const INTERACTIVE_ROLES = /* @__PURE__ */ new Set([
		"button",
		"link",
		"checkbox",
		"radio",
		"switch",
		"tab",
		"menuitem",
		"menuitemcheckbox",
		"menuitemradio",
		"option",
		"combobox",
		"textbox",
		"file",
		"searchbox",
		"slider",
		"spinbutton",
		"treeitem"
	]);
	const visible = (el) => {
		const rect = el.getBoundingClientRect();
		if (rect.width === 0 && rect.height === 0) return false;
		const style = getComputedStyle(el);
		return style.visibility !== "hidden" && style.display !== "none" && style.opacity !== "0";
	};
	const role = (el) => {
		const explicit = el.getAttribute("role");
		if (explicit) return explicit.split(" ")[0] ?? null;
		const tag = el.tagName.toLowerCase();
		if (tag === "a" && el.hasAttribute("href")) return "link";
		if (tag === "button" || tag === "summary") return "button";
		if (tag === "select") return "combobox";
		if (tag === "textarea") return "textbox";
		if (tag === "input") {
			const type = (el.getAttribute("type") || "text").toLowerCase();
			if (type === "hidden") return null;
			if ([
				"button",
				"submit",
				"reset",
				"image"
			].includes(type)) return "button";
			if (type === "checkbox" || type === "radio") return type;
			if (type === "search") return "searchbox";
			if (type === "range") return "slider";
			if (type === "file") return "file";
			return "textbox";
		}
		if (el.isContentEditable && el.parentElement && !el.parentElement.isContentEditable) return "textbox";
		return null;
	};
	const label = (el) => {
		const aria = el.getAttribute("aria-label");
		if (aria) return clean(aria);
		const by = el.getAttribute("aria-labelledby");
		if (by) {
			const text = by.split(" ").map((id) => document.getElementById(id)?.innerText || "").join(" ");
			if (clean(text)) return clean(text);
		}
		const labels = el.labels;
		if (labels && labels.length) return clean(labels[0]?.innerText);
		const tag = el.tagName.toLowerCase();
		if (tag !== "input" && tag !== "textarea" && tag !== "select") {
			const text = clean(el.innerText);
			if (text) return text;
		}
		const input = el;
		return clean(el.getAttribute("placeholder") || el.getAttribute("title") || el.getAttribute("alt") || (tag === "input" && [
			"button",
			"submit",
			"reset"
		].includes(input.type) ? input.value : "") || el.querySelector?.("img[alt]")?.getAttribute("alt") || "");
	};
	const snapshot = () => {
		forgetGone();
		const lines = [];
		let count = 0;
		let truncated = false;
		const walker = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_ELEMENT);
		for (let node = walker.currentNode; node; node = walker.nextNode()) {
			const el = node;
			if (count >= MAX_ELEMENTS) {
				truncated = true;
				break;
			}
			const tag = el.tagName.toLowerCase();
			if (tag === "script" || tag === "style" || tag === "noscript" || tag === "template") continue;
			if (/^h[1-6]$/.test(tag)) {
				if (visible(el) && clean(el.innerText)) {
					lines.push("#".repeat(Number(tag[1])) + " " + clean(el.innerText, 120));
					count++;
				}
				continue;
			}
			const r = role(el);
			if (!r || !INTERACTIVE_ROLES.has(r) || !visible(el)) continue;
			if (el.closest("[aria-hidden=true]") || el.disabled) continue;
			count++;
			let line = `[${remember(el)}] ${r} "${label(el)}"`;
			if (r === "link") {
				const href = el.getAttribute("href");
				if (href && !href.startsWith("javascript:")) line += ` -> ${clean(href, 120)}`;
			}
			if (r === "textbox" || r === "searchbox" || r === "combobox") {
				const select = el;
				const value = tag === "select" ? select.selectedOptions[0]?.innerText : el.value ?? el.innerText;
				if (value) line += isSecretField(el) ? ` (${el.type === "password" ? "password" : "secret"}, filled)` : ` value="${clean(value, 60)}"`;
				if (tag === "select") {
					const options = Array.from(select.options).slice(0, 30).map((o) => JSON.stringify(clean(o.label, 30)));
					line += ` options=[${options.join(", ")}]`;
				}
			}
			const files = el.files;
			if (r === "file" && files?.length) line += ` files=[${Array.from(files).map((f) => JSON.stringify(clean(f.name, 40))).join(", ")}]`;
			if ((r === "checkbox" || r === "radio" || r === "switch") && (el.checked || el.getAttribute("aria-checked") === "true")) line += " checked";
			if (el === document.activeElement) line += " focused";
			lines.push(line);
		}
		if (truncated) lines.push(`(only the first ${MAX_ELEMENTS} elements are listed)`);
		return {
			title: document.title,
			url: location.href,
			outline: lines.join("\n")
		};
	};
	// src/page/inspect.ts
	const slice = (text, offset, max) => {
		const start = Math.max(0, offset | 0);
		const part = text.slice(start, start + max);
		const result = {
			length: text.length,
			offset: start,
			content: part
		};
		if (start + part.length < text.length) result.next_offset = start + part.length;
		return result;
	};
	const doctype = () => {
		const d = document.doctype;
		if (!d) return "";
		const pub = d.publicId ? ` PUBLIC "${d.publicId}"` : "";
		const sys = d.systemId ? ` "${d.systemId}"` : "";
		return `<!DOCTYPE ${d.name}${pub}${sys}>\n`;
	};
	const html = (ref, selector, offset, max) => {
		const el = target(ref, selector);
		const text = el ? safeOuterHTML(el) : doctype() + safeOuterHTML(document.documentElement);
		return {
			url: location.href,
			...slice(text, offset, max)
		};
	};
	const cssPath = (el) => {
		const parts = [];
		for (let node = el; node && node.nodeType === 1 && parts.length < 8; node = node.parentElement) {
			let part = node.tagName.toLowerCase();
			if (node.id) {
				parts.unshift(`${part}#${CSS.escape(node.id)}`);
				break;
			}
			const parent = node.parentElement;
			if (parent) {
				const tagName = node.tagName;
				const same = Array.from(parent.children).filter((c) => c.tagName === tagName);
				if (same.length > 1) part += `:nth-of-type(${same.indexOf(node) + 1})`;
			}
			parts.unshift(part);
		}
		return parts.join(" > ");
	};
	const secret = (el, name) => name === "value" && isSecretField(el);
	const KEY_ATTRIBUTES = [
		"id",
		"class",
		"name",
		"type",
		"href",
		"src",
		"action",
		"method",
		"role",
		"aria-label",
		"placeholder",
		"value"
	];
	const brief = (el) => {
		const attributes = {};
		for (const name of KEY_ATTRIBUTES) {
			const own = el.value;
			const value = name === "value" && "value" in el && typeof own === "string" ? own : el.getAttribute(name);
			if (value) attributes[name] = secret(el, name) ? "(hidden)" : clean(value, 120);
		}
		return {
			ref: remember(el),
			tag: el.tagName.toLowerCase(),
			attributes,
			text: clean(el.innerText || el.textContent, 100),
			visible: visible(el)
		};
	};
	const find = (selector, limit) => {
		const all = document.querySelectorAll(selector);
		const max = Math.min(Math.max(1, limit | 0 || 50), 200);
		return {
			total: all.length,
			matches: Array.from(all).slice(0, max).map(brief)
		};
	};
	const STYLES = [
		"display",
		"position",
		"visibility",
		"opacity",
		"z-index",
		"width",
		"height",
		"margin",
		"padding",
		"color",
		"background-color",
		"font-family",
		"font-size",
		"font-weight",
		"line-height",
		"overflow",
		"pointer-events",
		"cursor"
	];
	const inspect = (ref, selector, extra) => {
		const el = target(ref, selector);
		if (!el) throw new Error("give ref or selector");
		const attributes = {};
		for (const a of el.attributes) attributes[a.name] = secret(el, a.name) ? "(hidden)" : clean(a.value, 300);
		const rect = el.getBoundingClientRect();
		const computed = getComputedStyle(el);
		const styles = {};
		for (const name of STYLES.concat(extra)) styles[name] = computed.getPropertyValue(name);
		const outer = safeOuterHTML(el);
		return {
			ref: remember(el),
			tag: el.tagName.toLowerCase(),
			path: cssPath(el),
			attributes,
			box: {
				x: Math.round(rect.x + scrollX),
				y: Math.round(rect.y + scrollY),
				width: Math.round(rect.width),
				height: Math.round(rect.height),
				in_viewport: rect.bottom > 0 && rect.top < innerHeight
			},
			styles,
			children: el.children.length,
			text: clean(el.innerText || el.textContent, 300),
			outer_html: outer.length > 2e3 ? outer.slice(0, 2e3) + "…" : outer
		};
	};
	const network = (filter, kind, limit) => {
		let list = [...performance.getEntriesByType("navigation"), ...performance.getEntriesByType("resource")].map((e) => {
			const item = {
				url: e.name,
				type: e.initiatorType || e.entryType,
				start_ms: Math.round(e.startTime),
				duration_ms: Math.round(e.duration)
			};
			if (e.transferSize) item.transfer_bytes = e.transferSize;
			if (e.decodedBodySize) item.body_bytes = e.decodedBodySize;
			if (e.responseStatus) item.status = e.responseStatus;
			if (e.nextHopProtocol) item.protocol = e.nextHopProtocol;
			if (e.transferSize === 0 && e.decodedBodySize > 0) item.cached = true;
			return item;
		});
		if (filter) list = list.filter((i) => i.url.includes(filter));
		if (kind) list = list.filter((i) => i.type === kind);
		const max = Math.min(Math.max(1, limit | 0 || 100), 500);
		return {
			url: location.href,
			total: list.length,
			requests: list.slice(-max)
		};
	};
	// src/page/requests.ts
	/** Fetch with the page's cookies and CORS rules; the body is returned only for text responses. */
	const request = async (url, method, headers, body, max) => {
		const response = await fetch(new URL(url, location.href).href, {
			method,
			headers,
			body: body ?? void 0,
			credentials: "include",
			redirect: "follow"
		});
		const type = response.headers.get("content-type") || "";
		const textual = !type || /^(text\/|application\/(json|xml|javascript|x-www-form-urlencoded))|\+(json|xml)\b/i.test(type);
		const text = method === "HEAD" ? "" : textual ? await response.text() : `(binary response: ${type})`;
		return {
			status: response.status,
			status_text: response.statusText,
			url: response.url,
			redirected: response.redirected,
			content_type: type,
			body: text.slice(0, max),
			truncated: text.length > max
		};
	};
	/** Sets a file input as if the user picked the files. */
	const upload = (ref, files) => {
		const el = element(ref);
		if (!(el instanceof HTMLInputElement) || el.type !== "file") throw new Error(`${ref} is not a file input`);
		if (files.length > 1 && !el.multiple) throw new Error(`${ref} accepts only one file`);
		const transfer = new DataTransfer();
		for (const file of files) {
			const bytes = Uint8Array.from(atob(file.data), (c) => c.charCodeAt(0));
			transfer.items.add(new File([bytes], file.name, { type: file.type }));
		}
		el.files = transfer.files;
		el.dispatchEvent(new Event("input", {
			bubbles: true,
			composed: true
		}));
		el.dispatchEvent(new Event("change", { bubbles: true }));
		return { done: `attached ${files.map((f) => f.name).join(", ")} to ${ref}` };
	};
	/** Resolves once DOM changes stop for `quietMs`, or after `maxMs`. */
	const settle = (quietMs = 150, maxMs = 2e3) => new Promise((resolve) => {
		let timer;
		const finish = () => {
			observer.disconnect();
			clearTimeout(timer);
			clearTimeout(limit);
			resolve(true);
		};
		const observer = new MutationObserver(() => {
			clearTimeout(timer);
			timer = setTimeout(finish, quietMs);
		});
		observer.observe(document, {
			subtree: true,
			childList: true,
			attributes: true,
			characterData: true
		});
		timer = setTimeout(finish, quietMs);
		const limit = setTimeout(finish, maxMs);
	});
	// src/page/risk.ts
	const RISKY_WORDS = /(購入|注文|支払|決済|送金|振込|振り込|削除|退会|解約|申し込|申込|契約|purchase|buy|place order|checkout|pay|payment|delete|unsubscribe|close account|cancel subscription|transfer|send money)/i;
	const words = (el) => {
		const html = el;
		return clean([
			html.innerText,
			isSecretField(el) ? "" : html.value,
			el.getAttribute?.("aria-label"),
			html.title
		].filter((t) => typeof t === "string" && t !== "").join(" "), 40);
	};
	const sensitiveForm = (form) => {
		if (!form) return null;
		if (form.querySelector("input[type=\"password\"]")) return { kind: "password_form" };
		if (form.querySelector("[autocomplete^=\"cc-\"], input[name*=\"card\" i], input[name*=\"cvc\" i], input[name*=\"cvv\" i]")) return { kind: "card_form" };
		const button = form.querySelector("[type=\"submit\"], button:not([type=\"button\"])");
		if (button && RISKY_WORDS.test(words(button))) return {
			kind: "risky_form",
			label: words(button)
		};
		return null;
	};
	const risk = (tool, ref, submit) => {
		const el = tool === "press_key" ? document.activeElement : element(ref);
		if (!el || el === document.body) return { reason: null };
		if (tool === "type") {
			if (el instanceof HTMLInputElement && el.type === "password") return { reason: { kind: "password_input" } };
			if ((el.getAttribute("autocomplete") || "").startsWith("cc-")) return { reason: { kind: "card_input" } };
		}
		if (tool === "select_option" || (tool === "type" || tool === "press_key") && !submit) return { reason: null };
		const form = el.form || el.closest?.("form");
		if (tool === "click") {
			const clickable = el.closest?.("button, a, [role=\"button\"], input[type=\"submit\"], input[type=\"button\"]") || el;
			const text = words(clickable);
			if (text && RISKY_WORDS.test(text)) return { reason: {
				kind: "risky_button",
				label: text
			} };
			return { reason: clickable.form && (clickable.type === "submit" || clickable.type === "image") ? sensitiveForm(clickable.form) : null };
		}
		return { reason: sensitiveForm(form) };
	};
	// src/entries/page-agent.ts
	const handlers = {
		snapshot,
		settle: () => settle(),
		text: ({ max }) => {
			const text = (document.body?.innerText || "").replace(/\n{3,}/g, "\n\n").trim();
			return {
				title: document.title,
				url: location.href,
				text: text.slice(0, max),
				truncated: text.length > max
			};
		},
		selection: () => ({ text: String(window.getSelection() || "") }),
		wait_text: ({ text }) => ({
			found: (document.body?.innerText || "").includes(text),
			loading: document.readyState !== "complete"
		}),
		risk: (a) => risk(a.tool, a.ref, a.submit),
		click: (a) => click(a.ref),
		type: (a) => type(a.ref, a.text, a.submit),
		press_key: (a) => pressKey(a.key),
		select: (a) => select(a.ref, a.value),
		scroll: (a) => scroll(a.direction, a.ref),
		html: (a) => html(a.ref, a.selector, a.offset, a.max),
		find: (a) => find(a.selector, a.limit),
		inspect: (a) => inspect(a.ref, a.selector, a.styles),
		network: (a) => network(a.filter, a.type, a.limit),
		request: (a) => request(a.url, a.method, a.headers, a.body, a.max),
		upload: (a) => upload(a.ref, a.files)
	};
	const call = (c) => {
		return (0, handlers[c.fn])("args" in c ? c.args : void 0);
	};
	globalThis.__noctisAgent ??= { call };
})();
