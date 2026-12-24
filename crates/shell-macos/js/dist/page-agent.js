// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/page/dom.ts
	const getter = (proto, name) => {
		for (let p = proto; p; p = Object.getPrototypeOf(p)) {
			const owner = p;
			if (Object.getOwnPropertyDescriptor(owner, name)?.get) return (target) => Reflect.get(owner, name, target);
		}
		throw new Error(`no built-in ${name}`);
	};
	const formControlsOf = getter(HTMLFormElement.prototype, "elements");
	const activeElementOf = getter(Document.prototype, "activeElement");
	const bodyOf = getter(Document.prototype, "body");
	const tagNameOf = getter(Element.prototype, "tagName");
	const innerTextOf = getter(HTMLElement.prototype, "innerText");
	const titleOf = getter(HTMLElement.prototype, "title");
	const isContentEditableOf = getter(HTMLElement.prototype, "isContentEditable");
	const formControls = (form) => Array.from(formControlsOf(form));
	const documentBody = () => bodyOf(document);
	const tagName = (el) => tagNameOf(el);
	const innerText = (el) => innerTextOf(el);
	const title = (el) => titleOf(el);
	const isContentEditable = (el) => isContentEditableOf(el) === true;
	const closestTo = (el, selector) => Element.prototype.closest.call(el, selector);
	const matchesSelector = (el, selector) => Element.prototype.matches.call(el, selector);
	const descendants = (el, selector) => Array.from(Element.prototype.querySelectorAll.call(el, selector));
	const attribute = (el, name) => Element.prototype.getAttribute.call(el, name);
	/** The innermost element at a viewport point, descending into open shadow roots. */
	const elementAt = (x, y) => {
		let el = Document.prototype.elementFromPoint.call(document, x, y);
		while (el?.shadowRoot) {
			const inner = el.shadowRoot.elementFromPoint(x, y);
			if (!inner || inner === el) break;
			el = inner;
		}
		return el;
	};
	/** Whether `node` is `root` or inside it, crossing shadow root boundaries. */
	const containsComposed = (root, node) => {
		for (let n = node; n; n = n.parentNode ?? (n instanceof ShadowRoot ? n.host : null)) if (n === root) return true;
		return false;
	};
	/** The focused element, descending into open shadow roots. */
	const activeElement = () => {
		let el = activeElementOf(document);
		while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
		return el;
	};
	// src/shared/secret.ts
	const WITHHELD = "(withheld)";
	const HIDDEN = "(hidden)";
	const SECRET_AUTOCOMPLETE = {
		"current-password": "password",
		"new-password": "password",
		"one-time-code": "code",
		"cc-number": "card",
		"cc-csc": "card",
		"cc-exp": "card",
		"cc-exp-month": "card",
		"cc-exp-year": "card"
	};
	/** The words of a name: `user[newPassword2]` gives user, new, password, 2. */
	const nameWords = (name) => name.normalize("NFKC").replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2").replace(/(\p{Lu}+)(\p{Lu}\p{Ll})/gu, "$1 $2").replace(/(\p{L})(\p{N})/gu, "$1 $2").replace(/(\p{N})(\p{L})/gu, "$1 $2").toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
	const FIELD_WORDS = {
		password: "password",
		passwd: "password",
		passphrase: "password",
		pwd: "password",
		pass: "password",
		pin: "password",
		pincode: "password",
		passcode: "code",
		otp: "code",
		totp: "code",
		cvc: "card",
		cvv: "card",
		csc: "card",
		cardnumber: "card",
		cardnum: "card",
		ccnumber: "card",
		ccnum: "card",
		ccexp: "card",
		cardexpiry: "card",
		expmonth: "card",
		expyear: "card"
	};
	const FIELD_PAIRS = [
		[
			"card",
			[
				"number",
				"num",
				"no",
				"exp",
				"expiry",
				"expiration",
				"cvc",
				"cvv",
				"code"
			],
			"card"
		],
		[
			"cc",
			[
				"number",
				"num",
				"exp",
				"expiry",
				"expiration",
				"csc",
				"cvc",
				"cvv"
			],
			"card"
		],
		[
			"exp",
			[
				"month",
				"year",
				"date"
			],
			"card"
		],
		[
			"expiry",
			[
				"month",
				"year",
				"date"
			],
			"card"
		],
		[
			"expiration",
			[
				"month",
				"year",
				"date"
			],
			"card"
		],
		[
			"security",
			["code"],
			"card"
		],
		[
			"one",
			["time"],
			"code"
		],
		[
			"verification",
			["code"],
			"code"
		]
	];
	const FIELD_PARTS = [
		[/passw(or)?d|passphrase|pwd|pass$/, "password"],
		[/card(num|no|exp)|creditcard|ccnum|ccexp|cvv|cvc|securitycode/, "card"],
		[/^otp|otp$|onetime|verificationcode|passcode/, "code"]
	];
	const ORDINARY_WORDS = /* @__PURE__ */ new Set([
		"bypass",
		"compass",
		"encompass",
		"overpass",
		"underpass",
		"surpass",
		"trespass",
		"impass"
	]);
	const partKind = (word) => ORDINARY_WORDS.has(word) ? null : FIELD_PARTS.find(([part]) => part.test(word))?.[1] ?? null;
	/** The kind of secret a form field's name or id marks, if any. */
	const secretNameKind = (name) => {
		const words = nameWords(name);
		if (words.length === 1 && words[0] === "card") return "card";
		for (const [index, word] of words.entries()) {
			const single = FIELD_WORDS[word];
			if (single) return single;
			const next = words[index + 1];
			const pair = next === void 0 ? void 0 : FIELD_PAIRS.find(([first, seconds]) => first === word && seconds.includes(next));
			if (pair) return pair[2];
		}
		for (const word of words) {
			const kind = partKind(word);
			if (kind) return kind;
		}
		return null;
	};
	const KEY_WORDS = /* @__PURE__ */ new Set([
		"secret",
		"secrets",
		"token",
		"tokens",
		"credential",
		"credentials",
		"apikey",
		"apikeys",
		"accesstoken",
		"refreshtoken",
		"idtoken",
		"authtoken",
		"csrftoken",
		"xsrftoken",
		"sessionid",
		"sessiontoken",
		"clientsecret",
		"privatekey",
		"signature",
		"csrf",
		"xsrf",
		"authorization"
	]);
	const KEY_PAIRS = [
		["api", ["key", "keys"]],
		["private", ["key"]],
		["secret", ["key"]],
		["access", ["key"]],
		["signing", ["key"]],
		["session", [
			"id",
			"key",
			"token"
		]],
		["auth", ["code", "key"]]
	];
	/** Whether a JSON key or form field name holds a secret; its whole value is withheld. */
	const KEY_PARTS = /token|secret|apikey|accesskey|privatekey|sessionid|sessionkey|csrf|xsrf|credential/;
	const ORDINARY_KEY = /tokeni[sz]|secretar/;
	const isSecretKey = (name) => {
		if (secretNameKind(name)) return true;
		const words = nameWords(name);
		return words.some((word, index) => {
			if (KEY_WORDS.has(word)) return true;
			if (KEY_PARTS.test(word) && !ORDINARY_KEY.test(word)) return true;
			const next = words[index + 1];
			return next !== void 0 && KEY_PAIRS.some(([first, seconds]) => first === word && seconds.includes(next));
		});
	};
	const formerPasswords = /* @__PURE__ */ new WeakSet();
	let watched = null;
	const watch = (doc) => {
		if (watched === doc || typeof MutationObserver === "undefined" || !doc.documentElement) return;
		watched = doc;
		for (const input of doc.querySelectorAll("input")) if (input.type === "password") formerPasswords.add(input);
		new MutationObserver((records) => {
			for (const record of records) if (record.oldValue?.toLowerCase() === "password") formerPasswords.add(record.target);
		}).observe(doc.documentElement, {
			attributes: true,
			attributeFilter: ["type"],
			attributeOldValue: true,
			subtree: true
		});
	};
	/** Starts remembering the page's password fields, so that they stay secret if shown as text. */
	const watchPasswordFields = () => {
		if (typeof document !== "undefined") watch(document);
	};
	/** The kind of secret a form field holds, judged by its type, autocomplete and name. */
	const secretKind = (el) => {
		if (!(el instanceof HTMLInputElement)) return null;
		if (el.ownerDocument === document) watch(document);
		if (el.type === "password") {
			formerPasswords.add(el);
			return "password";
		}
		if (formerPasswords.has(el)) return "password";
		for (const token of (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/)) {
			const kind = SECRET_AUTOCOMPLETE[token];
			if (kind) return kind;
		}
		return secretNameKind(el.name) ?? secretNameKind(el.id);
	};
	const isSecretField = (el) => secretKind(el) !== null;
	/** outerHTML with the value attribute of secret fields replaced. */
	const safeOuterHTML = (el) => {
		const inputs = (root) => root instanceof HTMLInputElement ? [root] : Array.from(root.querySelectorAll("input"));
		const original = inputs(el);
		if (!original.some((i) => isSecretField(i) && i.hasAttribute("value"))) return el.outerHTML;
		const copy = el.cloneNode(true);
		const copied = inputs(copy);
		original.forEach((input, index) => {
			if (isSecretField(input)) copied[index]?.setAttribute("value", HIDDEN);
		});
		return copy.outerHTML;
	};
	const HTML_START = /^\s*(<!--[\s\S]*?-->\s*)*<(!doctype|html|head|body|form|input|div|span|meta|title|link|script|style|table|main|section|header|nav|p)[\s>/]/i;
	/** Whether a text body is HTML, by its MIME type or how it starts. */
	const isHtml = (text, mimeType = "") => /\bhtml\b/i.test(mimeType) || HTML_START.test(text.replace(/^\uFEFF/, ""));
	/**
	* HTML text with the value attribute of secret fields replaced. DOMParser builds an inert
	* document: its scripts do not run and its images do not load. Text without such values comes
	* back unchanged.
	*/
	const safeHtmlSource = (text) => {
		if (!/<input/i.test(text) || typeof DOMParser === "undefined") return text;
		const doc = new DOMParser().parseFromString(text, "text/html");
		const secrets = Array.from(doc.querySelectorAll("input")).filter((input) => input.hasAttribute("value") && isSecretField(input));
		if (secrets.length === 0) return text;
		for (const input of secrets) input.setAttribute("value", HIDDEN);
		const d = doc.doctype;
		return (d ? `<!DOCTYPE ${d.name}${d.publicId ? ` PUBLIC "${d.publicId}"` : ""}${d.systemId ? ` "${d.systemId}"` : ""}>\n` : "") + doc.documentElement.outerHTML;
	};
	/**
	* The selector as CSS reads it outside strings: comments removed and escapes (`\76 alue`, `\v`)
	* decoded, which could hide an attribute name. Strings are kept as written, so comment markers or
	* escapes inside them do not shift what counts as code. An escaped quote outside a string stays
	* a plain character.
	*/
	const decodeCss = (selector) => {
		let out = "";
		let quote = null;
		let i = 0;
		while (i < selector.length) {
			const c = selector.charAt(i);
			if (quote) {
				if (c === "\\") {
					out += selector.slice(i, i + 2);
					i += 2;
					continue;
				}
				if (c === quote || c === "\n") quote = null;
				out += c;
				i += 1;
			} else if (c === "\"" || c === "'") {
				quote = c;
				out += c;
				i += 1;
			} else if (selector.startsWith("/*", i)) {
				const end = selector.indexOf("*/", i + 2);
				i = end < 0 ? selector.length : end + 2;
			} else if (c === "\\") {
				const hex = /^[0-9a-f]{1,6}\s?/i.exec(selector.slice(i + 1, i + 8));
				if (hex) {
					const code = Number.parseInt(hex[0], 16);
					const decoded = String.fromCodePoint(Math.min(code, 1114111) || 65533);
					out += decoded === "\"" || decoded === "'" ? "_" : decoded;
					i += 1 + hex[0].length;
				} else {
					const next = selector.charAt(i + 1);
					out += next === "\"" || next === "'" ? "_" : next;
					i += 2;
				}
			} else {
				out += c;
				i += 1;
			}
		}
		return out;
	};
	/** Whether a selector tests the value attribute. */
	const testsValueAttribute = (selector) => /\[\s*(?:[\w*-]*\|)?value\s*(?:[~|^$*]?=|\])/i.test(decodeCss(selector));
	/**
	* Refuses a selector that tests the value attribute on a page where a secret field has one: its
	* matches, their count or a `:has` around them would tell the value.
	*/
	const checkSelector = (selector, root = document) => {
		if (!testsValueAttribute(selector)) return;
		if (Array.from(root.querySelectorAll("input[value]")).some(isSecretField)) throw new Error("selectors that test the value attribute cannot be used on this page, which has password, card or one-time-code fields; select by other attributes");
	};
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
			checkSelector(selector);
			const el = document.querySelector(selector);
			if (!el) throw new Error(`no element matches ${selector}`);
			return el;
		}
		return null;
	};
	// src/page/actions.ts
	const parseModifiers = (text) => {
		const keys = new Set(text.toLowerCase().split("+").map((k) => k.trim()).filter(Boolean));
		for (const key of keys) if (![
			"cmd",
			"meta",
			"command",
			"ctrl",
			"control",
			"alt",
			"option",
			"shift"
		].includes(key)) throw new Error(`unknown modifier ${key}; use cmd, ctrl, alt or shift`);
		return {
			metaKey: keys.has("cmd") || keys.has("meta") || keys.has("command"),
			ctrlKey: keys.has("ctrl") || keys.has("control"),
			altKey: keys.has("alt") || keys.has("option"),
			shiftKey: keys.has("shift")
		};
	};
	const NO_MODIFIERS = parseModifiers("");
	const pointer = (el, type, x, y, options = {}) => {
		const init = {
			bubbles: !type.endsWith("enter") && !type.endsWith("leave"),
			cancelable: true,
			composed: true,
			clientX: x,
			clientY: y,
			screenX: x + window.screenX,
			screenY: y + window.screenY,
			button: options.button ?? 0,
			buttons: options.buttons ?? 0,
			detail: options.detail ?? 0,
			relatedTarget: options.related ?? null,
			view: window,
			...options.modifiers ?? NO_MODIFIERS
		};
		if (type.startsWith("pointer")) return el.dispatchEvent(new PointerEvent(type, {
			...init,
			pointerId: 1,
			pointerType: "mouse",
			isPrimary: true
		}));
		return el.dispatchEvent(new MouseEvent(type, init));
	};
	/** The element under a ref or point, and the point to use. */
	const resolvePoint = (ref, x, y) => {
		if (ref) {
			const el = element(ref);
			el.scrollIntoView({
				block: "center",
				inline: "center",
				behavior: "instant"
			});
			const rect = el.getBoundingClientRect();
			const cx = rect.left + rect.width / 2;
			const cy = rect.top + rect.height / 2;
			const top = elementAt(cx, cy);
			return {
				el: top && containsComposed(el, top) ? top : el,
				x: cx,
				y: cy,
				label: ref
			};
		}
		if (x === null || y === null) throw new Error("give ref, or both x and y");
		const el = elementAt(x, y);
		if (!el) throw new Error(`nothing at (${x}, ${y}); the point must be inside the viewport`);
		return {
			el,
			x,
			y,
			label: `(${Math.round(x)}, ${Math.round(y)})`
		};
	};
	/** Input types whose native click opens a picker or panel on screen. */
	const PICKER_INPUTS = /* @__PURE__ */ new Set([
		"file",
		"color",
		"date",
		"datetime-local",
		"month",
		"week",
		"time"
	]);
	const opensPicker = (el) => {
		const control = el instanceof HTMLLabelElement ? el.control : el;
		return el.closest("select, option") !== null || control instanceof HTMLSelectElement || control instanceof HTMLInputElement && PICKER_INPUTS.has(control.type);
	};
	const inViewport = (x, y) => x >= 0 && y >= 0 && x < window.innerWidth && y < window.innerHeight;
	/** Whether a native event at the point reaches `el` (not an overlay or another element). */
	const reaches = (el, x, y) => {
		if (!inViewport(x, y)) return false;
		const top = elementAt(x, y);
		return top !== null && (containsComposed(el, top) || containsComposed(top, el));
	};
	let trustedMoves = 0;
	if (typeof window !== "undefined") window.addEventListener("mousemove", (e) => {
		if (e.isTrusted) trustedMoves++;
	}, {
		capture: true,
		passive: true
	});
	const pagePoint = (at) => ({
		x: at.x,
		y: at.y,
		label: at.label,
		viewport: window.innerWidth,
		native: !opensPicker(at.el) && reaches(at.el, at.x, at.y),
		target: remember(at.el),
		moves: trustedMoves
	});
	const point = (ref, x, y) => pagePoint(resolvePoint(ref, x, y));
	/** The deepest element in the hover state, in shadow roots too. */
	const deepestHovered = () => {
		let root = document;
		let found = null;
		for (;;) {
			const hovered = root.querySelectorAll(":hover");
			const last = hovered[hovered.length - 1];
			if (!last) return found;
			found = last;
			if (!last.shadowRoot) return found;
			root = last.shadowRoot;
		}
	};
	/**
	* Whether the pointer is over `container` (or the ref's element) or something inside it: the
	* element the page hovered for a real move that arrived since `moves`, or else the topmost
	* element at the point. Nothing is scrolled or measured again.
	*/
	const underPointer = (ref, container, x, y, moves) => {
		const name = container ?? ref;
		if (!name) throw new Error("give ref or container");
		const moved = trustedMoves !== moves;
		const hit = moved ? deepestHovered() : elementAt(x, y);
		return {
			moved,
			same: hit !== null && containsComposed(element(name), hit)
		};
	};
	const html5Source = (el) => {
		const source = el.closest("[draggable=\"true\"]") ?? el;
		return source.draggable || source instanceof HTMLImageElement || source instanceof HTMLAnchorElement && source.href !== "";
	};
	const dragPoints = (ref, x, y, toRef, toX, toY) => {
		let from = resolvePoint(ref, x, y);
		const to = resolvePoint(toRef, toX, toY);
		if (ref) {
			const rect = element(ref).getBoundingClientRect();
			from = {
				...from,
				x: rect.left + rect.width / 2,
				y: rect.top + rect.height / 2
			};
		}
		const start = pagePoint(from);
		return {
			from: {
				...start,
				native: start.native && !html5Source(from.el)
			},
			to: pagePoint(to)
		};
	};
	let hovered = null;
	/** Moves the pointer onto `el`, sending leave events to the previous element. */
	const moveTo = (el, x, y, options = {}) => {
		if (hovered !== el) {
			const previous = hovered?.isConnected ? hovered : null;
			if (previous) {
				pointer(previous, "pointerout", x, y, {
					...options,
					related: el
				});
				pointer(previous, "mouseout", x, y, {
					...options,
					related: el
				});
				for (let node = previous; node && !node.contains(el);) {
					pointer(node, "pointerleave", x, y, {
						...options,
						related: el
					});
					pointer(node, "mouseleave", x, y, {
						...options,
						related: el
					});
					node = node.parentElement;
				}
			}
			pointer(el, "pointerover", x, y, {
				...options,
				related: previous
			});
			pointer(el, "mouseover", x, y, {
				...options,
				related: previous
			});
			const entered = [];
			for (let node = el; node && !node.contains(previous);) {
				entered.unshift(node);
				node = node.parentElement;
			}
			for (const node of entered) {
				pointer(node, "pointerenter", x, y, {
					...options,
					related: previous
				});
				pointer(node, "mouseenter", x, y, {
					...options,
					related: previous
				});
			}
			hovered = el;
		}
		pointer(el, "pointermove", x, y, options);
		pointer(el, "mousemove", x, y, options);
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
	const press = (el, key, modifiers = NO_MODIFIERS) => {
		const init = {
			...keyInit(key),
			...modifiers
		};
		const allowed = el.dispatchEvent(new KeyboardEvent("keydown", init));
		const plain = !modifiers.metaKey && !modifiers.ctrlKey;
		if (allowed && plain && key.length === 1) el.dispatchEvent(new KeyboardEvent("keypress", init));
		if (allowed && plain && key === "Enter") el.dispatchEvent(new KeyboardEvent("keypress", init));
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
	const BUTTONS = {
		left: 0,
		middle: 1,
		right: 2
	};
	const click = (ref, x, y, buttonName, count, modifierText) => {
		const button = BUTTONS[buttonName || "left"];
		if (button === void 0) throw new Error(`unknown button ${buttonName}; use left, right or middle`);
		const modifiers = parseModifiers(modifierText);
		const clicks = Math.min(Math.max(Math.round(count) || 1, 1), 3);
		const at = resolvePoint(ref, x, y);
		const { el } = at;
		moveTo(el, at.x, at.y, { modifiers });
		const pressed = 1 << [
			0,
			2,
			1
		][button];
		for (let detail = 1; detail <= clicks; detail++) {
			const down = {
				button,
				buttons: pressed,
				detail,
				modifiers
			};
			const up = {
				button,
				buttons: 0,
				detail,
				modifiers
			};
			pointer(el, "pointerdown", at.x, at.y, down);
			pointer(el, "mousedown", at.x, at.y, down);
			if (detail === 1 && button === 0 && typeof el.focus === "function") el.focus({ preventScroll: true });
			pointer(el, "pointerup", at.x, at.y, up);
			pointer(el, "mouseup", at.x, at.y, up);
			if (button === 0) pointer(el, "click", at.x, at.y, up);
			else if (button === 1) pointer(el, "auxclick", at.x, at.y, up);
			if (button === 0 && detail === 2) pointer(el, "dblclick", at.x, at.y, up);
		}
		if (button === 2) pointer(el, "contextmenu", at.x, at.y, {
			button,
			detail: 1,
			modifiers
		});
		if (button === 0 && clicks === 3) window.getSelection()?.selectAllChildren(el.closest("p, li, td, th, div") ?? el);
		return { done: `${button === 2 ? "right-" : button === 1 ? "middle-" : ""}${clicks === 2 ? "double-clicked" : clicks === 3 ? "triple-clicked" : "clicked"} ${at.label}` };
	};
	const hover = (ref, x, y) => {
		const at = resolvePoint(ref, x, y);
		moveTo(at.el, at.x, at.y);
		return { done: `moved the pointer over ${at.label}` };
	};
	const DRAG_STEPS = 8;
	const drag = (ref, x, y, toRef, toX, toY, modifierText) => {
		const modifiers = parseModifiers(modifierText);
		const from = resolvePoint(ref, x, y);
		const to = resolvePoint(toRef, toX, toY);
		const source = from.el.closest("[draggable=\"true\"]") ?? from.el;
		const html5 = html5Source(from.el);
		moveTo(from.el, from.x, from.y, { modifiers });
		const down = {
			button: 0,
			buttons: 1,
			detail: 1,
			modifiers
		};
		pointer(from.el, "pointerdown", from.x, from.y, down);
		pointer(from.el, "mousedown", from.x, from.y, down);
		if (html5) {
			const data = new DataTransfer();
			const dragEvent = (el, type, px, py) => el.dispatchEvent(new DragEvent(type, {
				bubbles: true,
				cancelable: true,
				composed: true,
				clientX: px,
				clientY: py,
				dataTransfer: data,
				...modifiers
			}));
			if (!dragEvent(source, "dragstart", from.x, from.y)) {
				pointer(from.el, "mouseup", from.x, from.y, { modifiers });
				return { done: "the page cancelled the drag" };
			}
			let over = null;
			for (let i = 1; i <= DRAG_STEPS; i++) {
				const px = from.x + (to.x - from.x) * i / DRAG_STEPS;
				const py = from.y + (to.y - from.y) * i / DRAG_STEPS;
				const el = elementAt(px, py) ?? to.el;
				dragEvent(source, "drag", px, py);
				if (el !== over) {
					if (over) dragEvent(over, "dragleave", px, py);
					dragEvent(el, "dragenter", px, py);
					over = el;
				}
				dragEvent(el, "dragover", px, py);
			}
			const dropped = !dragEvent(to.el, "drop", to.x, to.y);
			dragEvent(source, "dragend", to.x, to.y);
			return { done: `dragged ${from.label} to ${to.label}${dropped ? "" : " (the page did not accept the drop)"}` };
		}
		for (let i = 1; i <= DRAG_STEPS; i++) {
			const px = from.x + (to.x - from.x) * i / DRAG_STEPS;
			const py = from.y + (to.y - from.y) * i / DRAG_STEPS;
			const el = elementAt(px, py) ?? to.el;
			moveTo(el, px, py, {
				buttons: 1,
				modifiers
			});
		}
		const up = {
			button: 0,
			buttons: 0,
			detail: 1,
			modifiers
		};
		pointer(to.el, "pointerup", to.x, to.y, up);
		pointer(to.el, "mouseup", to.x, to.y, up);
		return { done: `dragged ${from.label} to ${to.label}` };
	};
	const NON_TEXT_INPUTS = /* @__PURE__ */ new Set([
		"button",
		"checkbox",
		"color",
		"file",
		"hidden",
		"image",
		"radio",
		"range",
		"reset",
		"submit"
	]);
	const acceptsText = (el) => el.isContentEditable || el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement && !NON_TEXT_INPUTS.has(el.type);
	const describeElement = (el) => {
		const kind = el instanceof HTMLInputElement ? `input type="${el.type}"` : el.localName;
		const label = (el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 40);
		const article = /^[aeiou]/.test(kind) ? "an" : "a";
		return label ? `${article} ${kind} ("${label}")` : `${article} ${kind}`;
	};
	const textField = (ref) => {
		const el = element(ref);
		if (!acceptsText(el)) {
			const hint = el instanceof HTMLInputElement && el.type === "file" ? "use upload_file or upload_image" : el instanceof HTMLSelectElement ? "use select_option" : "take a new page_snapshot and use the ref of a text field";
			throw new Error(`${ref} is ${describeElement(el)}, not a text field; ${hint}`);
		}
		return el;
	};
	/** Focuses a text field for native typing; whether focus is in it. */
	const focusText = (ref) => {
		const el = textField(ref);
		el.scrollIntoView({
			block: "center",
			behavior: "instant"
		});
		el.focus({ preventScroll: true });
		return containsComposed(el, activeElement());
	};
	/** Whether focus is still in the field and not in a frame inside it. */
	const focused = (ref) => {
		const el = element(ref);
		const active = activeElement();
		return document.hasFocus() && containsComposed(el, active) && !["iframe", "frame"].includes(active?.localName ?? "");
	};
	const normalize = (text) => text.replace(/\s+/g, " ").trim();
	/** Whether the field holds exactly `text` (contenteditable: ignoring whitespace differences). */
	const typed = (ref, text) => {
		const el = element(ref);
		if (el.isContentEditable) return normalize(el.innerText) === normalize(text);
		return el.value === text;
	};
	const type = (ref, text, submit) => {
		const el = textField(ref);
		el.scrollIntoView({
			block: "center",
			behavior: "instant"
		});
		if (typeof el.focus === "function") el.focus({ preventScroll: true });
		setValue(el, text);
		if (!submit) return { done: `typed into ${ref}` };
		return { done: press(el, "Enter") ? submitFrom(el) : "pressed Enter (the page handled it)" };
	};
	const pressKey = (key, modifierText) => {
		const modifiers = parseModifiers(modifierText);
		const el = activeElement() || document.body;
		if (press(el, key, modifiers) && key === "Enter" && el instanceof HTMLInputElement && !modifierText.trim()) return { done: submitFrom(el) };
		return { done: `pressed ${modifierText ? `${modifierText}+` : ""}${key}` };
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
	// src/page/frames.ts
	const frameSize = () => ({
		width: window.innerWidth,
		height: window.innerHeight,
		url: location.href
	});
	const frameOwners = (root, found) => {
		for (const el of root.querySelectorAll("*")) {
			if (el instanceof HTMLIFrameElement || el instanceof HTMLFrameElement) found.push(el);
			if (el.shadowRoot) frameOwners(el.shadowRoot, found);
		}
		return found;
	};
	/** The content boxes of the frame elements in this document, in viewport CSS pixels. */
	const frameBoxes = () => ({
		viewport: window.innerWidth,
		frames: frameOwners(document, []).map((el) => {
			const rect = el.getBoundingClientRect();
			const style = getComputedStyle(el);
			const left = el.clientLeft + parseFloat(style.paddingLeft);
			const top = el.clientTop + parseFloat(style.paddingTop);
			return {
				x: rect.left + left,
				y: rect.top + top,
				width: el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
				height: el.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom),
				src: el.src || ""
			};
		})
	});
	// src/shared/text.ts
	/** Collapses whitespace and cuts to `max` characters with an ellipsis. */
	const clean = (text, max = 80) => {
		const t = (text || "").replace(/\s+/g, " ").trim();
		return t.length > max ? t.slice(0, max - 1) + "…" : t;
	};
	// src/page/outline.ts
	const MAX_ELEMENTS = 600;
	/** Nested open shadow roots to look into. */
	const MAX_SHADOW_DEPTH = 8;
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
	const label$1 = (el) => {
		const aria = el.getAttribute("aria-label");
		if (aria) return clean(aria);
		const by = el.getAttribute("aria-labelledby");
		if (by) {
			const root = el.getRootNode();
			const text = by.split(" ").map((id) => root.getElementById?.(id)?.innerText || "").join(" ");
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
	const DIALOG_ROLES = /* @__PURE__ */ new Set(["dialog", "alertdialog"]);
	/** States shown after an element, as the accessibility tree reports them. */
	const states = (el, r) => {
		let text = "";
		const aria = (name) => el.getAttribute(`aria-${name}`);
		if ((r === "checkbox" || r === "radio" || r === "switch" || r === "menuitemcheckbox" || r === "menuitemradio") && (el.checked || aria("checked") === "true")) text += " checked";
		if (aria("checked") === "mixed" || el.indeterminate) text += " mixed";
		if (aria("pressed") === "true") text += " pressed";
		if (aria("selected") === "true" || el instanceof HTMLOptionElement && el.selected) text += " selected";
		const expanded = aria("expanded");
		if (expanded === "true" || el.localName === "summary" && el.parentElement?.hasAttribute("open")) text += " expanded";
		else if (expanded === "false" || el.localName === "summary") text += " collapsed";
		if (el.required || aria("required") === "true") text += " required";
		if (aria("invalid") === "true") text += " invalid";
		if (el.disabled || aria("disabled") === "true") text += " disabled";
		return text;
	};
	const describe = (el, r, tag) => {
		let line = `[${remember(el)}] ${r} "${label$1(el)}"`;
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
		line += states(el, r);
		if (el === activeElement()) line += " focused";
		return line;
	};
	const snapshot = () => {
		forgetGone();
		const lines = [];
		let count = 0;
		let truncated = false;
		const walk = (root, depth) => {
			const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
			for (let node = walker.nextNode(); node; node = walker.nextNode()) {
				if (count >= MAX_ELEMENTS) {
					truncated = true;
					return;
				}
				const el = node;
				const tag = el.tagName.toLowerCase();
				if (tag === "script" || tag === "style" || tag === "noscript" || tag === "template") continue;
				if (/^h[1-6]$/.test(tag)) {
					if (visible(el) && clean(el.innerText)) {
						lines.push("#".repeat(Number(tag[1])) + " " + clean(el.innerText, 120));
						count++;
					}
				} else {
					const r = role(el);
					if ((r !== null && DIALOG_ROLES.has(r) || tag === "dialog" && el.hasAttribute("open")) && visible(el)) {
						const modal = el.getAttribute("aria-modal") === "true" || el.matches(":modal");
						lines.push(`${modal ? "modal " : ""}dialog "${label$1(el) || clean(el.innerText, 60)}":`);
						count++;
					} else if (r && INTERACTIVE_ROLES.has(r) && visible(el) && !el.closest("[aria-hidden=true]")) {
						count++;
						lines.push(describe(el, r, tag));
					}
				}
				if (el.shadowRoot && depth < MAX_SHADOW_DEPTH) walk(el.shadowRoot, depth + 1);
			}
		};
		walk(document.body || document.documentElement, 0);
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
	const cssPath$1 = (el) => {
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
	/** A selector matching only `el`, from the document root; null inside a shadow root. */
	const rootPath = (el) => {
		if (el.getRootNode() !== document) return null;
		const parts = [];
		for (let node = el; node; node = node.parentElement) {
			const parent = node.parentElement;
			if (!parent) {
				parts.unshift(":root");
				break;
			}
			parts.unshift(`:nth-child(${Array.prototype.indexOf.call(parent.children, node) + 1})`);
		}
		return parts.join(" > ");
	};
	const label = (el) => {
		const id = el.id ? `#${el.id}` : "";
		const classes = Array.from(el.classList).slice(0, 3).map((c) => `.${c}`).join("");
		return clean(`${el.tagName.toLowerCase()}${id}${classes}`, 80);
	};
	const ancestors = (el) => {
		const list = [];
		for (let node = el.parentElement; node; node = node.parentElement) list.push(label(node));
		return list;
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
		checkSelector(selector);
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
			path: cssPath$1(el),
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
			outer_html: outer.length > 2e3 ? outer.slice(0, 2e3) + "…" : outer,
			__style: {
				path: rootPath(el),
				ancestors: ancestors(el),
				hide_value_rules: Array.from(document.querySelectorAll("input[value]")).some(isSecretField)
			}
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
	const round = (n) => typeof n === "number" && n > 0 ? Math.round(n) : void 0;
	/** Load and paint timings of the page, in milliseconds from navigation start. */
	const metrics = () => {
		const [nav] = performance.getEntriesByType("navigation");
		const paint = Object.fromEntries(performance.getEntriesByType("paint").map((e) => [e.name, Math.round(e.startTime)]));
		const lcp = performance.getEntriesByType("largest-contentful-paint").at(-1);
		const resources = performance.getEntriesByType("resource");
		return {
			url: location.href,
			navigation: nav ? {
				type: nav.type,
				dns: round(nav.domainLookupEnd - nav.domainLookupStart),
				connect: round(nav.connectEnd - nav.connectStart),
				time_to_first_byte: round(nav.responseStart),
				response: round(nav.responseEnd - nav.responseStart),
				dom_interactive: round(nav.domInteractive),
				dom_content_loaded: round(nav.domContentLoadedEventEnd),
				load: round(nav.loadEventEnd),
				transfer_bytes: nav.transferSize || void 0
			} : void 0,
			first_paint: paint["first-paint"],
			first_contentful_paint: paint["first-contentful-paint"],
			largest_contentful_paint: lcp ? Math.round(lcp.startTime) : void 0,
			resources: resources.length,
			resource_transfer_bytes: resources.reduce((sum, r) => sum + (r.transferSize || 0), 0),
			dom_nodes: document.getElementsByTagName("*").length
		};
	};
	// src/page/locator.ts
	const MAX_DEPTH = 8;
	const unique = (selector) => {
		try {
			return document.querySelectorAll(selector).length === 1;
		} catch {
			return false;
		}
	};
	/** A CSS path: the nearest id, then tag:nth-of-type steps. */
	const cssPath = (el) => {
		if (el.id && unique(`#${CSS.escape(el.id)}`)) return `#${CSS.escape(el.id)}`;
		const steps = [];
		let node = el;
		for (let depth = 0; node && node !== document.documentElement && depth < MAX_DEPTH; depth++) {
			if (node.id && unique(`#${CSS.escape(node.id)}`)) {
				steps.unshift(`#${CSS.escape(node.id)}`);
				break;
			}
			const tag = node.tagName.toLowerCase();
			const parent = node.parentElement;
			const same = parent ? Array.from(parent.children).filter((c) => c.tagName === node?.tagName) : [];
			steps.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(node) + 1})` : tag);
			node = parent;
		}
		return steps.join(" > ");
	};
	const locate = (ref) => {
		const el = element(ref);
		return {
			role: role(el),
			name: label$1(el) || null,
			selector: cssPath(el),
			text: clean(el.innerText, 60) || null
		};
	};
	const candidates = () => Array.from(document.querySelectorAll("body *")).filter(visible);
	/** A ref for the element the locator describes; role and name first, then the CSS path, then text. */
	const resolve = (locator) => {
		if (locator.selector) checkSelector(locator.selector);
		if (locator.role) {
			const name = locator.name ?? "";
			const matches = candidates().filter((el) => role(el) === locator.role && label$1(el) === name);
			const [first] = matches;
			if (first && (matches.length === 1 || !locator.selector)) return remember(first);
			if (matches.length > 1 && locator.selector) {
				const exact = matches.find((el) => el.matches(locator.selector ?? ""));
				if (exact) return remember(exact);
				return remember(matches[0]);
			}
		}
		if (locator.selector) {
			const el = document.querySelector(locator.selector);
			if (el && visible(el)) return remember(el);
		}
		if (locator.text) {
			const text = locator.text;
			const el = candidates().find((c) => clean(c.innerText, 60) === text && c.children.length === 0);
			if (el) return remember(el);
		}
		throw new Error(`could not find the element (${locator.role ?? "element"} "${locator.name ?? locator.text ?? ""}")`);
	};
	// src/page/mask.ts
	const PROPERTY = "-webkit-text-security";
	/** Hidden text shows again by itself after this long, in case the capture never ends. */
	const MASK_TIMEOUT_MS = 15e3;
	const masked = [];
	let restoreTimer;
	/** Filled secret fields other than passwords (which show dots already), in shadow roots too. */
	const secretFields = (root, found) => {
		for (const el of root.querySelectorAll("*")) {
			if (el instanceof HTMLInputElement && el.type !== "password" && el.value && isSecretField(el)) found.push(el);
			if (el.shadowRoot) secretFields(el.shadowRoot, found);
		}
	};
	/** Shows the text of the fields hidden by `maskSecrets` again, as it was. */
	const unmaskSecrets = () => {
		clearTimeout(restoreTimer);
		const count = masked.length;
		for (const { el, value, priority, hadStyle } of masked.splice(0)) {
			if (value) el.style.setProperty(PROPERTY, value, priority);
			else el.style.removeProperty(PROPERTY);
			if (!hadStyle && el.style.length === 0) el.removeAttribute("style");
		}
		return count;
	};
	/**
	* Hides the text of card number, security code and one-time code fields as dots, for an agent's
	* screenshot; `unmaskSecrets` shows it again.
	*/
	const maskSecrets = () => {
		unmaskSecrets();
		const found = [];
		secretFields(document, found);
		for (const el of found) {
			masked.push({
				el,
				value: el.style.getPropertyValue(PROPERTY),
				priority: el.style.getPropertyPriority(PROPERTY),
				hadStyle: el.hasAttribute("style")
			});
			el.style.setProperty(PROPERTY, "disc", "important");
		}
		if (found.length > 0) restoreTimer = setTimeout(unmaskSecrets, MASK_TIMEOUT_MS);
		return found.length;
	};
	// src/devtools/analysis.ts
	/** The value with everything under a secret key withheld, or the same value if nothing is. */
	const redactValue = (value) => {
		if (Array.isArray(value)) {
			const items = value.map(redactValue);
			return items.some((item, index) => item !== value[index]) ? items : value;
		}
		if (value && typeof value === "object") {
			let changed = false;
			const entries = Object.entries(value).map(([key, inner]) => {
				const redacted = isSecretKey(key) && inner !== null && inner !== "" ? WITHHELD : redactValue(inner);
				if (redacted !== inner) changed = true;
				return [key, redacted];
			});
			return changed ? Object.fromEntries(entries) : value;
		}
		return value;
	};
	const JSON_GUARD = /^\s*(\)\]\}'?,?|while\s*\(\s*1\s*\)\s*;|for\s*\(\s*;\s*;\s*\)\s*;)\s*/;
	const FORM_BODY = /^[^=&\s]+=[^&]*(&[^=&\s]+=[^&]*)*$/;
	const SECRET_MENTION = /(pass(word|wd|phrase|code)?|pwd|secret|token|api.?key|session.?id|csrf|xsrf|credential|cvc|cvv|card.?number|otp)["'\]]?\s*[:=]/i;
	const CODE_TYPE = /javascript|ecmascript|css|wasm/i;
	const unparsed = (body, type) => !CODE_TYPE.test(type) && SECRET_MENTION.test(body) ? `${WITHHELD} the body could not be parsed and names secret-like fields` : body;
	const redactJson = (body) => {
		const guard = JSON_GUARD.exec(body)?.[0] ?? "";
		const rest = body.slice(guard.length).trim();
		if (!rest.startsWith("{") && !rest.startsWith("[")) return null;
		let parsed;
		try {
			parsed = JSON.parse(rest);
		} catch {
			return null;
		}
		const redacted = redactValue(parsed);
		return redacted === parsed ? body : guard + JSON.stringify(redacted);
	};
	const redactForm = (body) => {
		const params = new URLSearchParams(body.trim());
		let changed = false;
		for (const key of new Set(params.keys())) if (isSecretKey(key)) {
			params.set(key, WITHHELD);
			changed = true;
		}
		return changed ? params.toString() : body;
	};
	const redactMultipart = (body, boundary) => {
		const delimiter = `--${boundary}`;
		if (!body.includes(delimiter)) return null;
		const parts = body.split(delimiter);
		let changed = false;
		const redacted = parts.map((part, index) => {
			if (index === 0 || part.startsWith("--")) return part;
			const split = part.search(/\r?\n\r?\n/);
			if (split < 0) return part;
			const head = part.slice(0, split);
			const separator = /\r?\n\r?\n/.exec(part.slice(split))?.[0] ?? "\n\n";
			const content = part.slice(split + separator.length);
			const name = /\bname="([^"]*)"/i.exec(head)?.[1] ?? "";
			const type = /^content-type:\s*(.+)$/im.exec(head)?.[1] ?? "";
			const ending = /\r?\n$/.exec(content)?.[0] ?? "";
			const value = content.slice(0, content.length - ending.length);
			const next = isSecretKey(name) && value !== "" ? WITHHELD : redactBody(value, type);
			if (next === value) return part;
			changed = true;
			return head + separator + next + ending;
		});
		return changed ? redacted.join(delimiter) : body;
	};
	/**
	* A request or response body with secret values withheld: secret fields of JSON, form and
	* multipart bodies, and secret input values in HTML. A body with nothing to withhold comes back
	* unchanged, as does a body that cannot be parsed unless it names secret-like fields.
	*/
	const redactBody = (body, contentType = "") => {
		const type = contentType.toLowerCase();
		const boundary = /boundary="?([^";]+)"?/i.exec(contentType)?.[1] ?? /^--([^\r\n]{1,200})\r?\n[Cc]ontent-[Dd]isposition/.exec(body)?.[1] ?? null;
		if (boundary) {
			const multipart = redactMultipart(body, boundary);
			if (multipart !== null) return multipart;
		}
		if (isHtml(body, type)) return safeHtmlSource(body);
		const json = redactJson(body);
		if (json !== null) return json;
		if (/x-www-form-urlencoded/.test(type) || FORM_BODY.test(body.trim())) return redactForm(body);
		return unparsed(body, type);
	};
	// src/page/requests.ts
	/**
	* Fetch with the page's cookies and CORS rules; the body is returned only for text responses, with
	* secret values withheld as in network reads. Without `follow`, a redirect is not followed but
	* reported, since it may lead to another origin.
	*/
	const request = async (url, method, headers, body, max, follow) => {
		const response = await fetch(new URL(url, location.href).href, {
			method,
			headers,
			body: body ?? void 0,
			credentials: "include",
			redirect: follow ? "follow" : "manual"
		});
		if (response.type === "opaqueredirect") return { redirect_blocked: true };
		const type = response.headers.get("content-type") || "";
		const textual = !type || /^(text\/|application\/(json|xml|javascript|x-www-form-urlencoded))|\+(json|xml)\b/i.test(type);
		const text = method === "HEAD" ? "" : textual || /html/i.test(type) ? redactBody(await response.text(), type) : `(binary response: ${type})`;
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
	const toFile = (file) => {
		const bytes = Uint8Array.from(atob(file.data), (c) => c.charCodeAt(0));
		return new File([bytes], file.name, { type: file.type });
	};
	/** Scrolls the element into view and returns its rect in the viewport. */
	const rect = (ref, selector) => {
		const el = target(ref, selector);
		if (!el) throw new Error("give ref or selector");
		el.scrollIntoView({
			block: "nearest",
			inline: "nearest",
			behavior: "instant"
		});
		const r = el.getBoundingClientRect();
		const x = Math.max(Math.floor(r.left), 0);
		const y = Math.max(Math.floor(r.top), 0);
		const width = Math.min(Math.ceil(r.right), window.innerWidth) - x;
		const height = Math.min(Math.ceil(r.bottom), window.innerHeight) - y;
		if (width <= 0 || height <= 0) throw new Error("the element is not visible");
		return {
			x,
			y,
			width,
			height
		};
	};
	/** Drops a file onto an element, as dragging it from Finder would. */
	const drop = (ref, file) => {
		const el = element(ref);
		if (el instanceof HTMLInputElement && el.type === "file") return upload(ref, [file]);
		el.scrollIntoView({
			block: "center",
			behavior: "instant"
		});
		const r = el.getBoundingClientRect();
		const x = r.left + r.width / 2;
		const y = r.top + r.height / 2;
		const data = new DataTransfer();
		data.items.add(toFile(file));
		const send = (type) => el.dispatchEvent(new DragEvent(type, {
			bubbles: true,
			cancelable: true,
			composed: true,
			clientX: x,
			clientY: y,
			dataTransfer: data
		}));
		send("dragenter");
		send("dragover");
		return { done: !send("drop") ? `dropped ${file.name} on ${ref}` : `dropped ${file.name} on ${ref} (the page did not handle the drop)` };
	};
	/** Sets a file input as if the user picked the files. */
	const upload = (ref, files) => {
		const el = element(ref);
		if (!(el instanceof HTMLInputElement) || el.type !== "file") throw new Error(`${ref} is not a file input`);
		if (files.length > 1 && !el.multiple) throw new Error(`${ref} accepts only one file`);
		const transfer = new DataTransfer();
		for (const file of files) transfer.items.add(toFile(file));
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
	const RISKY_WORD_LIST = [
		"購入",
		"注文",
		"支払",
		"決済",
		"送金",
		"振込",
		"振り込",
		"削除",
		"退会",
		"解約",
		"申し込",
		"申込",
		"契約",
		"購読する",
		"定期購入",
		"寄付",
		"出金",
		"引き出す",
		"アカウントを無効",
		"消去",
		"ゴミ箱を空",
		"レジに進む",
		"登録を解除",
		"メンバーシップをキャンセル",
		"サブスクリプションをキャンセル",
		"purchase",
		"buy",
		"place order",
		"checkout",
		"pay",
		"payment",
		"delete",
		"unsubscribe",
		"close account",
		"cancel subscription",
		"transfer",
		"send money",
		"place your order",
		"submit order",
		"confirm order",
		"complete order",
		"complete purchase",
		"order now",
		"=check out",
		"check out now",
		"proceed to check out",
		"^subscribe",
		"^donat",
		"^withdraw",
		"=remove",
		"remove account",
		"remove card",
		"remove payment",
		"remove member",
		"remove user",
		"remove permanently",
		"permanently remove",
		"^deactivat",
		"cancel membership",
		"cancel my membership",
		"end membership",
		"cancel my subscription",
		"cancel plan",
		"cancel order",
		"^erase$",
		"erase all",
		"erase data",
		"empty trash",
		"empty the trash",
		"empty bin",
		"empty recycle bin",
		"^kaufen",
		"kauf abschließen",
		"kauf bestätigen",
		"kostenpflichtig",
		"zahlungspflichtig",
		"bestellen",
		"bezahlen",
		"jetzt zahlen",
		"zahlung bestätigen",
		"zahlung abschließen",
		"verbindlich buchen",
		"jetzt buchen",
		"löschen",
		"kündigen",
		"abo beenden",
		"mitgliedschaft beenden",
		"vertrag beenden",
		"newsletter abmelden",
		"konto schließen",
		"account schließen",
		"konto auflösen",
		"konto deaktivieren",
		"account deaktivieren",
		"überweisen",
		"überweisung senden",
		"überweisung ausführen",
		"geld senden",
		"auszahlen",
		"geld abheben",
		"spenden",
		"^abonnieren",
		"jetzt abonnieren",
		"^spende",
		"geld abheben",
		"=entfernen",
		"konto entfernen",
		"mitgliedschaft kündigen",
		"papierkorb leeren",
		"zur kasse",
		"acheter",
		"^commander",
		"passer commande",
		"passer la commande",
		"valider la commande",
		"confirmer la commande",
		"finaliser la commande",
		"payer",
		"valider le paiement",
		"confirmer le paiement",
		"procéder au paiement",
		"effectuer le paiement",
		"supprimer",
		"désabonner",
		"désinscri",
		"résilier",
		"annuler l'abonnement",
		"annuler mon abonnement",
		"mettre fin à l'abonnement",
		"clôturer",
		"fermer le compte",
		"fermer mon compte",
		"désactiver le compte",
		"désactiver mon compte",
		"effectuer un virement",
		"faire un virement",
		"valider le virement",
		"envoyer de l'argent",
		"transférer de l'argent",
		"retirer de l'argent",
		"effectuer un retrait",
		"faire un don",
		"^s'abonner",
		"abonnez-vous",
		"=retirer",
		"annuler l'adhésion",
		"^effacer",
		"vider la corbeille",
		"passer à la caisse",
		"passer au paiement",
		"comprar",
		"finalizar compra",
		"confirmar compra",
		"completar compra",
		"realizar pedido",
		"confirmar pedido",
		"finalizar pedido",
		"completar pedido",
		"hacer pedido",
		"^pagar",
		"confirmar pago",
		"realizar pago",
		"completar pago",
		"eliminar",
		"borrar",
		"darse de baja",
		"darme de baja",
		"dar de baja",
		"desuscribir",
		"cancelar suscripción",
		"cancelar suscripcion",
		"anular suscripción",
		"finalizar suscripción",
		"cancelar membresía",
		"cancelar plan",
		"cerrar cuenta",
		"cerrar mi cuenta",
		"desactivar cuenta",
		"transferir",
		"realizar transferencia",
		"hacer transferencia",
		"enviar dinero",
		"retirar dinero",
		"retirar fondos",
		"donar ahora",
		"hacer una donación",
		"^suscribir",
		"^suscríbete",
		"^donar",
		"=retirar",
		"=quitar",
		"vaciar papelera",
		"vaciar la papelera",
		"ir a caja",
		"ir a pagar",
		"tramitar pedido",
		"acquista",
		"compra ora",
		"conferma ordine",
		"effettua ordine",
		"invia ordine",
		"concludi ordine",
		"concludi l'ordine",
		"completa ordine",
		"completa l'ordine",
		"paga ora",
		"paga con",
		"^pagare",
		"conferma pagamento",
		"completa pagamento",
		"procedi al pagamento",
		"elimina",
		"disdici",
		"disdetta",
		"annulla abbonamento",
		"cancella abbonamento",
		"termina abbonamento",
		"annulla iscrizione",
		"annulla l'iscrizione",
		"cancella iscrizione",
		"disiscriviti",
		"chiudi account",
		"chiudi il tuo account",
		"chiudi conto",
		"chiudi il conto",
		"disattiva account",
		"esegui bonifico",
		"disponi bonifico",
		"invia bonifico",
		"trasferisci denaro",
		"trasferisci fondi",
		"invia denaro",
		"preleva",
		"fai una donazione",
		"dona ora",
		"^abbonati",
		"^abbonarsi",
		"=rimuovi",
		"rimuovi account",
		"svuota cestino",
		"svuota il cestino",
		"vai alla cassa",
		"finalizar compra",
		"concluir compra",
		"confirmar compra",
		"fazer pedido",
		"confirmar pedido",
		"concluir pedido",
		"pagar agora",
		"confirmar pagamento",
		"efetuar pagamento",
		"concluir pagamento",
		"fazer pix",
		"enviar pix",
		"pagar com pix",
		"transferir via pix",
		"excluir",
		"apagar",
		"deletar",
		"cancelar assinatura",
		"cancelar inscrição",
		"descadastrar",
		"cancelar recebimento",
		"cancelar plano",
		"cancelar renovação",
		"encerrar assinatura",
		"encerrar conta",
		"fechar conta",
		"desativar conta",
		"transferir dinheiro",
		"fazer transferência",
		"enviar dinheiro",
		"sacar dinheiro",
		"solicitar saque",
		"^doar",
		"^assinar",
		"^assine",
		"=remover",
		"remover conta",
		"esvaziar lixeira",
		"esvaziar a lixeira",
		"ir para o pagamento",
		"finalizar pedido",
		"购买",
		"下单",
		"提交订单",
		"确认订单",
		"立即订购",
		"买单",
		"支付",
		"付款",
		"删除",
		"注销账号",
		"注销账户",
		"关闭账号",
		"关闭账户",
		"停用账号",
		"退订",
		"取消订阅",
		"取消自动续费",
		"关闭自动续费",
		"取消续费",
		"取消会员",
		"解约",
		"转账",
		"汇款",
		"提现",
		"充值",
		"打赏",
		"捐款",
		"订阅",
		"捐赠",
		"取款",
		"清空回收站",
		"去结算",
		"结算",
		"移除账号",
		"抹掉",
		"購買",
		"下單",
		"送出訂單",
		"提交訂單",
		"確認訂單",
		"成立訂單",
		"立即訂購",
		"繳費",
		"繳款",
		"刷卡",
		"扣款",
		"刪除",
		"註銷帳號",
		"註銷帳戶",
		"關閉帳號",
		"關閉帳戶",
		"停用帳號",
		"取消訂閱",
		"取消自動續訂",
		"取消續訂",
		"取消會員",
		"終止訂閱",
		"終止合約",
		"轉帳",
		"轉賬",
		"匯款",
		"提領",
		"提款",
		"儲值",
		"訂閱",
		"捐贈",
		"清空垃圾桶",
		"清空資源回收筒",
		"結帳",
		"移除帳號",
		"구매",
		"주문",
		"결제",
		"지불",
		"납부",
		"납입",
		"삭제",
		"탈퇴",
		"구독 취소",
		"구독취소",
		"수신 거부",
		"수신거부",
		"멤버십 취소",
		"멤버십취소",
		"플랜 취소",
		"해지하기",
		"구독 해지",
		"계약 해지",
		"멤버십 해지",
		"계좌 해지",
		"계정 폐쇄",
		"계좌 폐쇄",
		"계정 비활성화",
		"송금",
		"이체",
		"출금",
		"인출",
		"기부",
		"후원",
		"구독하기",
		"구독 신청",
		"휴지통 비우기",
		"=제거",
		"계정 삭제"
	];
	const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
	const pattern = (word) => {
		if (word.startsWith("=")) return `^[\\s\\p{P}]*${escape(word.slice(1))}[\\s\\p{P}]*$`;
		const start = word.startsWith("^");
		const end = word.endsWith("$");
		const core = escape(word.slice(start ? 1 : 0, end ? -1 : void 0));
		return `${start ? "(?<![\\p{L}\\p{N}])" : ""}${core}${end ? "(?![\\p{L}\\p{N}])" : ""}`;
	};
	const RISKY_WORDS = new RegExp(`(${RISKY_WORD_LIST.map(pattern).join("|")})`, "iu");
	/** Text as compared with the words: NFKC, without soft hyphens and zero-width characters. */
	const normalizeLabel = (text) => text.normalize("NFKC").replace(/[\u00AD\u180E\u200B-\u200F\u2060-\u2064\uFEFF]/g, "").replaceAll("’", "'").replace(/\s+/g, " ").trim();
	const isRisky = (label) => RISKY_WORDS.test(normalizeLabel(label));
	/** Characters of a control's text shown to the user as its label. */
	const LABEL_LENGTH = 40;
	/** Descendants whose names count as a control's text (images, icons, titled elements). */
	const NAMED_DESCENDANTS = "img[alt], input[type=image][alt], [aria-label], [title], svg title";
	/** Descendants read for names, at most. */
	const MAX_NAMED_DESCENDANTS = 20;
	/** The text of the nodes assigned to the slots in a control's shadow tree or in the control. */
	const slottedText = (el) => {
		return [
			...el instanceof HTMLSlotElement ? [el] : [],
			...descendants(el, "slot").filter((slot) => slot instanceof HTMLSlotElement),
			...Array.from(el.shadowRoot?.querySelectorAll("slot") ?? [])
		].flatMap((slot) => slot.assignedNodes({ flatten: true })).map((node) => (node instanceof HTMLElement ? node.innerText : node.textContent) ?? "").join(" ");
	};
	/**
	* A control's texts, each checked on its own: its visible text and value, the name the page
	* outline shows (aria-labelledby, label elements, alt), its title, the names of images and icons
	* inside it, and text placed in its slots.
	*/
	const labelParts = (el) => {
		const html = el;
		const named = descendants(el, NAMED_DESCENDANTS).slice(0, MAX_NAMED_DESCENDANTS);
		const parts = [
			el instanceof HTMLElement ? innerText(el) : "",
			isSecretField(el) ? "" : html.value,
			attribute(el, "aria-label"),
			attribute(el, "alt"),
			el instanceof HTMLElement ? title(el) : "",
			el instanceof HTMLElement ? label$1(el) : "",
			...Array.from(html.labels ?? []).map((l) => l.innerText),
			...named.map((d) => d.getAttribute("alt") || d.getAttribute("aria-label") || d.getAttribute("title") || (d.localName === "title" ? d.textContent : "")),
			slottedText(el)
		];
		return [...new Set(parts.filter((t) => typeof t === "string" && t.trim() !== "").map((t) => clean(t)))];
	};
	/** The label to show when one of the control's texts reads as risky. */
	const riskyLabel = (el) => {
		const parts = labelParts(el);
		return parts.some(isRisky) ? clean(parts.join(" "), LABEL_LENGTH) : null;
	};
	/** The button that submits `form` on Enter in one of its fields: its first submit button. */
	const defaultButton = (form) => formControls(form).find((el) => el instanceof HTMLButtonElement && el.type === "submit" || el instanceof HTMLInputElement && (el.type === "submit" || el.type === "image")) ?? null;
	/** Submitting `form` with `submitter` (or its default button). */
	const sensitiveForm = (form, submitter) => {
		if (!form) return null;
		const fields = formControls(form);
		if (fields.some((el) => secretKind(el) === "password")) return { kind: "password_form" };
		if (fields.some((el) => isCardField(el))) return { kind: "card_form" };
		const button = submitter ?? defaultButton(form);
		const label = button ? riskyLabel(button) : null;
		return label ? {
			kind: "risky_form",
			label
		} : null;
	};
	/** Card number, security code or expiry, by autocomplete or by name/id. */
	const isCardField = (el) => (el.getAttribute("autocomplete") || "").toLowerCase().startsWith("cc-") || secretKind(el) === "card";
	const FRAME_TAGS = /* @__PURE__ */ new Set([
		"IFRAME",
		"FRAME",
		"EMBED",
		"OBJECT"
	]);
	const CLICKABLE = "button, a, [role=\"button\"], [role=\"link\"], [role=\"menuitem\"], summary, input[type=\"submit\"], input[type=\"button\"], input[type=\"image\"], input[type=\"reset\"]";
	/** Whether a control submits its form when pressed. */
	const submits = (el) => el instanceof HTMLButtonElement && el.type === "submit" || el instanceof HTMLInputElement && (el.type === "submit" || el.type === "image");
	/** Pressing `el` (by a click, or Enter or Space while it has focus). */
	const pressReason = (el) => {
		if (FRAME_TAGS.has(tagName(el))) return { kind: "frame" };
		const clickable = closestTo(el, CLICKABLE) ?? el;
		for (const candidate of /* @__PURE__ */ new Set([el, clickable])) {
			const label = riskyLabel(candidate);
			if (label) return {
				kind: "risky_button",
				label
			};
		}
		return submits(clickable) && clickable.form ? sensitiveForm(clickable.form, clickable) : null;
	};
	/** Enter or Space on the focused element. */
	const ENTER_KEYS = /* @__PURE__ */ new Set([
		"enter",
		"return",
		"numpadenter",
		"\r",
		"\n",
		"\r\n"
	]);
	const SPACE_KEYS = /* @__PURE__ */ new Set([
		" ",
		"space",
		"spacebar",
		"\xA0"
	]);
	const keyReason = (el, key) => {
		const name = key.length === 1 ? key : key.toLowerCase();
		const enter = ENTER_KEYS.has(name);
		if (!enter && !SPACE_KEYS.has(name)) return null;
		if (FRAME_TAGS.has(tagName(el))) return { kind: "frame" };
		if (matchesSelector(el, CLICKABLE)) return pressReason(el);
		if (!enter) return null;
		if (el instanceof HTMLTextAreaElement || el instanceof HTMLElement && isContentEditable(el)) return null;
		return sensitiveForm(formOf(el), null);
	};
	/** The form a control belongs to, or the form around an element (a form itself included). */
	const formOf = (el) => el instanceof HTMLFormElement ? el : el.form ?? closestTo(el, "form");
	const none = (target) => ({
		reason: null,
		target: target ? remember(target) : null
	});
	/**
	* Whether the action may be irreversible, and the element it would reach (as a ref), which is
	* checked again after the user answers so that a changed page does not receive the action.
	*/
	const risk = (tool, ref, x, y, submit, key = null) => {
		if (tool === "press_key") {
			const focused = activeElement();
			if (!focused || focused === documentBody()) return none(null);
			return {
				reason: keyReason(focused, key ?? (submit ? "Enter" : "")),
				target: remember(focused)
			};
		}
		if (tool === "click") {
			if (!ref && (x === null || y === null)) return none(null);
			const hit = resolvePoint(ref, x, y).el;
			const own = ref ? element(ref) : hit;
			const body = documentBody();
			if (hit === body && own === body) return none(hit);
			return {
				reason: pressReason(hit) ?? (own === hit ? null : pressReason(own)),
				target: remember(hit)
			};
		}
		const el = ref ? element(ref) : null;
		if (!el || el === documentBody()) return none(el);
		let reason = null;
		if (tool === "type") {
			if (secretKind(el) === "password") reason = { kind: "password_input" };
			else if (isCardField(el)) reason = { kind: "card_input" };
			else if (submit || key === "Enter" && el instanceof HTMLInputElement) reason = FRAME_TAGS.has(tagName(el)) ? { kind: "frame" } : sensitiveForm(formOf(el), null);
		}
		return {
			reason,
			target: remember(el)
		};
	};
	// src/page/wait.ts
	const CANDIDATES = "a, button, input, select, textarea, summary, details, [role], [contenteditable=\"\"], [contenteditable=\"true\"], [tabindex], h1, h2, h3, h4, h5, h6, img, dialog";
	const enabled = (el) => !el.disabled && el.getAttribute("aria-disabled") !== "true" && !el.closest("fieldset:disabled");
	/** Whether `url` (part of the URL, or /regex/) matches the current page. */
	const urlMatches = (pattern, href) => {
		const regex = /^\/(.+)\/([a-z]*)$/.exec(pattern);
		if (regex) try {
			return new RegExp(regex[1] ?? "", regex[2]).test(href);
		} catch (e) {
			throw new Error(`url is not a valid regular expression: ${e.message}`, { cause: e });
		}
		return href.includes(pattern);
	};
	const elements = (c) => {
		let list = [];
		if (c.selector) {
			checkSelector(c.selector);
			try {
				list = Array.from(document.querySelectorAll(c.selector));
			} catch (e) {
				throw new Error(`not a valid CSS selector: ${c.selector}`, { cause: e });
			}
		}
		if (c.role) {
			const wanted = c.role.toLowerCase();
			const name = clean(c.name ?? "").toLowerCase();
			list = (c.selector ? list : Array.from(document.querySelectorAll(CANDIDATES))).filter((el) => {
				const html = el;
				const tag = el.tagName.toLowerCase();
				return (role(html) ?? (/^h[1-6]$/.test(tag) ? "heading" : tag === "img" ? "img" : null)) === wanted && (!name || label$1(html).toLowerCase().includes(name));
			});
		}
		return list;
	};
	const waitFor = (c) => {
		const want = c.state || "visible";
		if (![
			"visible",
			"hidden",
			"enabled"
		].includes(want)) throw new Error(`unknown state ${want}; use visible, hidden or enabled`);
		const checks = [];
		if (c.url) checks.push(urlMatches(c.url, location.href));
		if (c.text) {
			const shown = (document.body?.innerText || "").includes(c.text);
			checks.push(want === "hidden" ? !shown : shown);
		}
		if (c.selector || c.role) {
			const shown = elements(c).filter(visible);
			if (want === "hidden") checks.push(shown.length === 0);
			else if (want === "enabled") checks.push(shown.some(enabled));
			else checks.push(shown.length > 0);
		}
		return { matched: checks.every(Boolean) };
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
		wait_for: waitFor,
		risk: (a) => risk(a.tool, a.ref, a.x, a.y, a.submit, a.key),
		click: (a) => click(a.ref, a.x, a.y, a.button, a.count, a.modifiers),
		hover: (a) => hover(a.ref, a.x, a.y),
		drag: (a) => drag(a.ref, a.x, a.y, a.to_ref, a.to_x, a.to_y, a.modifiers),
		point: (a) => point(a.ref, a.x, a.y),
		drag_points: (a) => dragPoints(a.ref, a.x, a.y, a.to_ref, a.to_x, a.to_y),
		focus_text: (a) => focusText(a.ref),
		typed: (a) => typed(a.ref, a.text),
		frame_size: () => frameSize(),
		frame_boxes: () => frameBoxes(),
		rect: (a) => rect(a.ref, a.selector),
		drop: (a) => drop(a.ref, a.file),
		metrics: () => metrics(),
		mask_secrets: () => maskSecrets(),
		unmask_secrets: () => unmaskSecrets(),
		locate: (a) => locate(a.ref),
		resolve: (a) => resolve(a.locator),
		type: (a) => type(a.ref, a.text, a.submit),
		focused: (a) => focused(a.ref),
		under_pointer: (a) => underPointer(a.ref, a.container, a.x, a.y, a.moves),
		press_key: (a) => pressKey(a.key, a.modifiers),
		select: (a) => select(a.ref, a.value),
		scroll: (a) => scroll(a.direction, a.ref),
		html: (a) => html(a.ref, a.selector, a.offset, a.max),
		find: (a) => find(a.selector, a.limit),
		safe_source: (a) => safeHtmlSource(a.text),
		inspect: (a) => inspect(a.ref, a.selector, a.styles),
		network: (a) => network(a.filter, a.type, a.limit),
		request: (a) => request(a.url, a.method, a.headers, a.body, a.max, a.follow),
		upload: (a) => upload(a.ref, a.files)
	};
	const call = (c) => {
		watchPasswordFields();
		return (0, handlers[c.fn])("args" in c ? c.args : void 0);
	};
	globalThis.__noctisAgent ??= { call };
})();
