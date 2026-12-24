// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
(function() {
	// src/shared/secret.ts
	const WITHHELD$1 = "(withheld)";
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
	const HEADER_WORD = /^(auth|csrf|xsrf|session|cookie|secret|signature|credential|token)|(token|key|secret|session|cookie|signature|credentials?|auth)$/;
	/** Whether a request or response header may carry a credential. */
	const isCredentialHeader = (name) => nameWords(name).some((word) => word !== "authority" && HEADER_WORD.test(word));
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
	// src/devtools/analysis.ts
	const TOP = 10;
	const HEAP_FIELDS = 4;
	const flatten = (records, into = []) => {
		for (const record of records) {
			into.push(record);
			if (record.children?.length) flatten(record.children, into);
		}
		return into;
	};
	const duration = (r) => typeof r.startTime === "number" && typeof r.endTime === "number" ? Math.max(r.endTime - r.startTime, 0) * 1e3 : 0;
	/** Time per record type and the longest records, in milliseconds. */
	const summarizeTimeline = (records) => {
		const all = flatten(records);
		const types = /* @__PURE__ */ new Map();
		for (const record of all) {
			const type = record.type ?? "Unknown";
			const entry = types.get(type) ?? {
				count: 0,
				ms: 0
			};
			entry.count += 1;
			entry.ms += duration(record);
			types.set(type, entry);
		}
		const starts = all.map((r) => r.startTime).filter((t) => typeof t === "number");
		const ends = all.map((r) => r.endTime).filter((t) => typeof t === "number");
		const span = starts.length && ends.length ? (Math.max(...ends) - Math.min(...starts)) * 1e3 : 0;
		return {
			records: all.length,
			span_ms: Math.round(span),
			by_type: [...types.entries()].map(([type, e]) => ({
				type,
				count: e.count,
				total_ms: Math.round(e.ms * 10) / 10
			})).toSorted((a, b) => b.total_ms - a.total_ms),
			longest: all.toSorted((a, b) => duration(b) - duration(a)).slice(0, TOP).map((r) => ({
				type: r.type,
				ms: Math.round(duration(r) * 10) / 10,
				data: JSON.stringify(r.data ?? {}).slice(0, 200)
			}))
		};
	};
	/** Object count and size per class; `className` limits it to classes containing that text. */
	const summarizeHeap = (snapshot, className) => {
		const json = JSON.parse(snapshot);
		const classes = /* @__PURE__ */ new Map();
		let total = 0;
		for (let i = 0; i + HEAP_FIELDS <= json.nodes.length; i += HEAP_FIELDS) {
			const size = json.nodes[i + 1] ?? 0;
			const name = json.nodeClassNames[json.nodes[i + 2] ?? 0] ?? "?";
			total += size;
			const entry = classes.get(name) ?? {
				count: 0,
				size: 0
			};
			entry.count += 1;
			entry.size += size;
			classes.set(name, entry);
		}
		const filter = className?.toLowerCase();
		const list = [...classes.entries()].filter(([name]) => !filter || name.toLowerCase().includes(filter)).map(([name, e]) => ({
			class: name,
			count: e.count,
			bytes: e.size
		})).toSorted((a, b) => b.bytes - a.bytes);
		return {
			objects: json.nodes.length / HEAP_FIELDS,
			total_bytes: total,
			classes: list.slice(0, filter ? 50 : 30)
		};
	};
	/** Replaces text in the page now and as it changes. Patterns are text or /regex/flags. */
	const replaceText = (list) => {
		const rules = list.map(([pattern, replacement]) => {
			const regex = /^\/(.+)\/([a-z]*)$/.exec(pattern);
			const flags = regex ? regex[2]?.includes("g") ? regex[2] : `${regex[2] ?? ""}g` : "g";
			const source = regex ? regex[1] ?? "" : pattern.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
			return {
				regex: new RegExp(source, flags),
				replacement
			};
		});
		const apply = (node) => {
			const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
			for (let text = walker.nextNode(); text; text = walker.nextNode()) {
				const parent = text.parentElement?.tagName;
				if (parent === "SCRIPT" || parent === "STYLE") continue;
				let value = text.nodeValue ?? "";
				for (const rule of rules) value = value.replace(rule.regex, rule.replacement);
				if (value !== text.nodeValue) text.nodeValue = value;
			}
		};
		const start = () => {
			apply(document.documentElement);
			new MutationObserver((changes) => {
				for (const change of changes) {
					if (change.type === "characterData") apply(change.target.parentNode ?? change.target);
					for (const added of change.addedNodes) apply(added);
				}
			}).observe(document.documentElement, {
				subtree: true,
				childList: true,
				characterData: true
			});
		};
		if (document.documentElement) start();
		else document.addEventListener("DOMContentLoaded", start, { once: true });
	};
	/** replaceText as a script to run in the page. */
	const textReplaceScript = (pairs) => `(${replaceText.toString()})(${JSON.stringify(pairs)});`;
	const withoutScreenshots = (records) => records.filter((r) => r.type !== "Screenshot").map((r) => {
		const children = r.children;
		return Array.isArray(children) ? {
			...r,
			children: withoutScreenshots(children)
		} : r;
	});
	const redactHeaders = (headers) => headers && Object.fromEntries(Object.entries(headers).map(([name, value]) => [name, isCredentialHeader(name) ? "(withheld)" : value]));
	/** A header's value by case-insensitive name. */
	const headerValue = (headers, name) => Object.entries(headers ?? {}).find(([key]) => key.toLowerCase() === name)?.[1] ?? "";
	/** The value with everything under a secret key withheld, or the same value if nothing is. */
	const redactValue = (value) => {
		if (Array.isArray(value)) {
			const items = value.map(redactValue);
			return items.some((item, index) => item !== value[index]) ? items : value;
		}
		if (value && typeof value === "object") {
			let changed = false;
			const entries = Object.entries(value).map(([key, inner]) => {
				const redacted = isSecretKey(key) && inner !== null && inner !== "" ? WITHHELD$1 : redactValue(inner);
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
	const unparsed = (body, type) => !CODE_TYPE.test(type) && SECRET_MENTION.test(body) ? `${WITHHELD$1} the body could not be parsed and names secret-like fields` : body;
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
			params.set(key, WITHHELD$1);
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
			const next = isSecretKey(name) && value !== "" ? WITHHELD$1 : redactBody(value, type);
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
	const redactHarMessage = (message) => {
		if (!message) return;
		for (const header of message.headers ?? []) if (isCredentialHeader(header.name)) header.value = WITHHELD$1;
		if (message.cookies) message.cookies = [];
		const post = message.postData;
		if (post?.text) post.text = redactBody(post.text, post.mimeType);
		for (const param of post?.params ?? []) if (isSecretKey(param.name)) param.value = WITHHELD$1;
		const content = message.content;
		if (content?.text && content.encoding !== "base64") content.text = redactBody(content.text, content.mimeType);
	};
	const redactHar = (archive) => {
		const entries = archive.log?.entries ?? [];
		for (const entry of entries) {
			redactHarMessage(entry.request);
			redactHarMessage(entry.response);
		}
		return archive;
	};
	// src/devtools/console.ts
	const MAX_TEXT = 4e3;
	const MAX_STACK_FRAMES = 5;
	const LEVELS = { warning: "warn" };
	const previewText = (object) => {
		const properties = object.preview?.properties ?? [];
		const more = object.preview?.overflow ? ", …" : "";
		if (object.subtype === "array") return `[${properties.map((p) => p.value ?? p.subtype ?? p.type ?? "").join(", ")}${more}]`;
		const fields = properties.map((p) => `${p.name}: ${p.value ?? p.subtype ?? p.type ?? ""}`).join(", ");
		return `${object.description && object.description !== "Object" ? `${object.description} ` : ""}{${fields}${more}}`;
	};
	const stringValue = (object) => typeof object.value === "string" ? object.value : "";
	/** One logged value as text, like the console shows it collapsed. */
	const remoteText = (object) => {
		if (object.type === "string") return stringValue(object);
		if (object.type === "undefined") return "undefined";
		if (object.type !== "object") return object.description ?? String(object.value);
		if (object.subtype === "null") return "null";
		if (object.preview && object.subtype !== "error") return previewText(object);
		return object.description ?? object.className ?? "Object";
	};
	/** Fills `%s`, `%d`, `%i`, `%f`, `%o` and `%O` with the following values; `%c` styles are dropped. */
	const formatted = (values) => {
		const [first, ...rest] = values;
		if (!first || first.type !== "string") return values.map(remoteText);
		const template = stringValue(first);
		if (!/%[sdifoOc]/.test(template)) return values.map(remoteText);
		const queue = [...rest];
		return [template.replace(/%([sdifoOc%])/g, (match, kind) => {
			if (kind === "%") return "%";
			const next = queue.shift();
			if (!next) return match;
			if (kind === "c") return "";
			if (kind === "d" || kind === "i") return String(Math.trunc(Number(next.value)));
			if (kind === "f") return String(Number(next.value));
			return remoteText(next);
		}), ...queue.map(remoteText)];
	};
	const frames = (trace) => (Array.isArray(trace) ? trace : trace?.callFrames ?? []).filter((f) => f.url);
	const at = (url, line, column) => url ? `${url}${line ? `:${line}` : ""}${line && column ? `:${column}` : ""}` : void 0;
	/** A protocol console message as an entry. */
	const consoleEntry = (message, time) => {
		const values = message.parameters ?? [];
		let text = message.source === "console-api" && values.length ? formatted(values).join(" ") : message.text ?? "";
		const level = message.level ?? "log";
		if (level === "error") {
			const stack = frames(message.stackTrace).slice(0, MAX_STACK_FRAMES).map((f) => `    at ${f.functionName || "(anonymous)"} (${at(f.url, f.lineNumber, f.columnNumber)})`);
			if (stack.length) text += `\n${stack.join("\n")}`;
		}
		const entry = {
			level: LEVELS[level] ?? level,
			time: time.toISOString(),
			text: text.length > MAX_TEXT ? `${text.slice(0, MAX_TEXT)}… (cut)` : text
		};
		if (message.source && message.source !== "console-api") entry.source = message.source;
		const location = at(message.url, message.line, message.column);
		if (location) entry.location = location;
		return entry;
	};
	/**
	* Runs `run` once; calls made meanwhile or later share its promise, so they wait until it is done.
	* After a failure the next call runs it again.
	*/
	const sharedUntilFailed = (run) => {
		let running = null;
		return () => {
			running ??= run().catch((error) => {
				running = null;
				throw error;
			});
			return running;
		};
	};
	// src/devtools/events.ts
	const WITHHELD = "(withheld)";
	const BODY_WITHHELD = "(withheld; read bodies with network_response)";
	const HARMLESS_HEADERS = /* @__PURE__ */ new Set([
		"accept",
		"accept-encoding",
		"accept-language",
		"accept-ranges",
		"access-control-allow-methods",
		"age",
		"cache-control",
		"connection",
		"content-encoding",
		"content-language",
		"content-length",
		"content-type",
		"cross-origin-embedder-policy",
		"cross-origin-opener-policy",
		"cross-origin-resource-policy",
		"date",
		"expires",
		"keep-alive",
		"last-modified",
		"pragma",
		"referrer-policy",
		"sec-fetch-dest",
		"sec-fetch-mode",
		"sec-fetch-site",
		"strict-transport-security",
		"timing-allow-origin",
		"transfer-encoding",
		"vary",
		"x-content-type-options",
		"x-frame-options"
	]);
	const HEADER_FIELDS = /* @__PURE__ */ new Set([
		"headers",
		"requestHeaders",
		"responseHeaders"
	]);
	const BODY_FIELDS = /* @__PURE__ */ new Set([
		"postData",
		"payloadData",
		"body",
		"content"
	]);
	const COOKIE_FIELDS = /* @__PURE__ */ new Set(["cookie", "cookies"]);
	const VALUE_FIELDS = /* @__PURE__ */ new Set([
		"value",
		"newValue",
		"oldValue",
		"nodeValue",
		"characterData"
	]);
	const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
	const harmlessHeaders = (headers) => {
		if (!isObject(headers)) return WITHHELD;
		return Object.fromEntries(Object.entries(headers).map(([name, value]) => [name, HARMLESS_HEADERS.has(name.toLowerCase()) ? value : WITHHELD]));
	};
	const attributeNames = (attributes) => Array.isArray(attributes) ? attributes.map((item, index) => index % 2 === 0 ? item : WITHHELD) : WITHHELD;
	const withhold = (value, network) => {
		if (Array.isArray(value)) return value.map((item) => withhold(item, network));
		if (!isObject(value)) return value;
		return Object.fromEntries(Object.entries(value).map(([key, inner]) => {
			if (COOKIE_FIELDS.has(key)) return [key, WITHHELD];
			if (HEADER_FIELDS.has(key)) return [key, harmlessHeaders(inner)];
			if (network && BODY_FIELDS.has(key)) return [key, BODY_WITHHELD];
			if (!network && VALUE_FIELDS.has(key)) return [key, WITHHELD];
			if (!network && key === "attributes") return [key, attributeNames(inner)];
			return [key, withhold(inner, network)];
		}));
	};
	const NETWORK_DOMAINS = /* @__PURE__ */ new Set(["Network"]);
	const VALUE_DOMAINS = /* @__PURE__ */ new Set([
		"DOM",
		"DOMStorage",
		"IndexedDB",
		"Database"
	]);
	const eventParams = (method, params) => {
		const [domain = ""] = method.split(".");
		if (NETWORK_DOMAINS.has(domain)) return withhold(params, true);
		if (VALUE_DOMAINS.has(domain)) return withhold(params, false);
		return params;
	};
	// src/devtools/styles.ts
	const MAX_RULES = 50;
	const MAX_INHERITED_RULES = 20;
	const MAX_ANCESTORS = 10;
	const MAX_DECLARATIONS = 80;
	const ORIGINS = { regular: "author" };
	const declarations = (style, keep) => {
		const all = (style?.cssProperties ?? []).filter((p) => !p.implicit && p.status !== "style");
		return (all.some((p) => p.text) ? all.filter((p) => p.text) : all).filter((p) => keep(p.name)).slice(0, MAX_DECLARATIONS).map((p) => {
			const out = {
				name: p.name,
				value: p.value
			};
			if (p.priority === "important") out.important = true;
			if (p.status && p.status !== "active") out.status = p.status;
			return out;
		});
	};
	const condition = ({ type = "", text }) => {
		if (!text) return null;
		const at = type.replace(/-rule$/, "").replace(/^media-import$/, "media");
		return at === "style" ? text : `@${at} ${text}`;
	};
	/** Shortens matched styles; `ancestors` labels the inherited entries, parent first. */
	const shortenStyles = (matched, inline, inheritedProperties, ancestors, hideValueRules) => {
		let withheld = 0;
		const rule = (match, keep) => {
			const { rule: r } = match;
			const all = r.selectorList?.selectors ?? [];
			if (hideValueRules && testsValueAttribute(r.selectorList?.text ?? all.map((s) => s.text).join())) {
				withheld += 1;
				return null;
			}
			const chosen = (match.matchingSelectors ?? []).map((i) => all[i]?.text).filter(Boolean);
			const out = {
				selector: chosen.length ? chosen.join(", ") : r.selectorList?.text ?? "",
				origin: ORIGINS[r.origin ?? ""] ?? r.origin ?? "author",
				declarations: declarations(r.style, keep)
			};
			if (r.sourceURL) out.source = `${r.sourceURL}:${(r.sourceLine ?? 0) + 1}`;
			const conditions = (r.groupings ?? []).map(condition).filter((c) => c !== null);
			if (conditions.length) out.conditions = conditions;
			return out;
		};
		const rules = (matches, keep, max) => (matches ?? []).toReversed().map((m) => rule(m, keep)).filter((r) => r !== null && r.declarations.length > 0).slice(0, max);
		const own = () => true;
		const inherits = (name) => inheritedProperties.has(name) || name.startsWith("--");
		const styleRule = (selector, origin, style, keep = own) => {
			const list = declarations(style, keep);
			return list.length ? [{
				selector,
				origin,
				declarations: list
			}] : [];
		};
		const result = { rules: [
			...styleRule("style attribute", "inline", inline.inlineStyle),
			...rules(matched.matchedCSSRules, own, MAX_RULES),
			...styleRule("presentational attributes", "attribute", inline.attributesStyle)
		] };
		const pseudo = (matched.pseudoElements ?? []).map((p) => ({
			pseudo: p.pseudoId,
			rules: rules(p.matches, own, MAX_INHERITED_RULES)
		})).filter((p) => p.rules.length);
		if (pseudo.length) result.pseudo_elements = pseudo;
		const inherited = (matched.inherited ?? []).map((entry, i) => ({
			from: ancestors[i] ?? `ancestor ${i + 1}`,
			rules: [...styleRule("style attribute", "inline", entry.inlineStyle, inherits), ...rules(entry.matchedCSSRules, inherits, MAX_INHERITED_RULES)]
		})).filter((entry) => entry.rules.length).slice(0, MAX_ANCESTORS);
		if (inherited.length) result.inherited = inherited;
		if (withheld) result.withheld_rules = withheld;
		return result;
	};
	// src/entries/devtools.ts
	const MAX_EVENTS = 1e3;
	const MAX_EVENT_CHARS = 2e3;
	const MAX_CONSOLE = 1e3;
	const install = () => {
		const rules = [];
		let nextRule = 1;
		const base64 = (text) => {
			const bytes = new TextEncoder().encode(text);
			let binary = "";
			for (let i = 0; i < bytes.length; i += 32768) binary += String.fromCharCode(...bytes.subarray(i, i + 32768));
			return btoa(binary);
		};
		const agentFor = (domain) => {
			const agent = WI.mainTarget?.[`${domain}Agent`];
			if (!agent) throw new Error(`unknown domain: ${domain}`);
			return agent;
		};
		const command = (agent, name) => {
			const found = agent[name];
			if (typeof found?.invoke !== "function") throw new Error(`unknown command: ${name}`);
			return found;
		};
		const interception = (url, stage) => ({
			url,
			stage,
			isRegex: true,
			caseSensitive: false
		});
		const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
		const findRule = (stage, request) => rules.find((r) => r.stage === stage && r.regex.test(request.url) && (!r.method || r.method === request.method) && (!r.bodyPattern || r.bodyPattern.test(request.postData ?? "")));
		const content = (spec) => spec.body_base64 ?? (spec.body !== null ? base64(spec.body) : null);
		const answerRequest = async (agent, requestId, rule) => {
			const { spec } = rule;
			if (spec.delay_ms) await delay(spec.delay_ms);
			if (spec.error) return command(agent, "interceptRequestWithError").invoke({
				requestId,
				errorType: spec.error
			});
			if (spec.modify) {
				const { url, method, headers, post_data } = spec.modify;
				const params = { requestId };
				if (url) params.url = url;
				if (method) params.method = method.toUpperCase();
				if (headers) params.headers = headers;
				if (post_data !== null) params.postData = base64(post_data);
				return command(agent, "interceptWithRequest").invoke(params);
			}
			const type = spec.content_type || "application/json";
			return command(agent, "interceptRequestWithResponse").invoke({
				requestId,
				content: content(spec) ?? "",
				base64Encoded: true,
				mimeType: type,
				status: spec.status ?? 200,
				statusText: "",
				headers: {
					"Content-Type": type,
					...spec.headers
				}
			});
		};
		const answerResponse = async (agent, requestId, response, rule) => {
			const { spec } = rule;
			if (spec.delay_ms) await delay(spec.delay_ms);
			const body = content(spec) ?? "";
			const type = spec.content_type || response.mimeType;
			return command(agent, "interceptWithResponse").invoke({
				requestId,
				content: body,
				base64Encoded: true,
				mimeType: type,
				status: spec.status ?? response.status,
				statusText: spec.status ? "" : response.statusText,
				headers: {
					...response.headers,
					...spec.content_type ? { "Content-Type": spec.content_type } : {},
					...spec.headers
				}
			});
		};
		const observer = WI.NetworkObserver.prototype;
		const originalRequest = observer.requestIntercepted;
		observer.requestIntercepted = function(requestId, request) {
			const rule = findRule("request", request);
			if (!rule) return originalRequest.call(this, requestId, request);
			rule.hits += 1;
			const agent = this._target.NetworkAgent;
			answerRequest(agent, requestId, rule).catch(() => command(agent, "interceptContinue").invoke({
				requestId,
				stage: "request"
			}).catch(() => {}));
		};
		const originalResponse = observer.responseIntercepted;
		observer.responseIntercepted = function(requestId, response) {
			const rule = findRule("response", {
				url: response.url,
				method: ""
			});
			if (!rule) return originalResponse.call(this, requestId, response);
			rule.hits += 1;
			const agent = this._target.NetworkAgent;
			answerResponse(agent, requestId, response, rule).catch(() => command(agent, "interceptContinue").invoke({
				requestId,
				stage: "response"
			}).catch(() => {}));
		};
		const watched = /* @__PURE__ */ new Set();
		const events = [];
		let droppedEvents = 0;
		let timeline = null;
		const consoleEntries = [];
		let droppedConsole = 0;
		let replaying = false;
		const keepConsole = (entry) => {
			consoleEntries.push(entry);
			if (consoleEntries.length > MAX_CONSOLE) {
				consoleEntries.shift();
				droppedConsole += 1;
			}
		};
		const recordConsole = (message) => {
			const params = message.params ?? {};
			switch (message.method) {
				case "Console.messageAdded":
					keepConsole(consoleEntry(params.message, /* @__PURE__ */ new Date()));
					return replaying;
				case "Console.messageRepeatCountUpdated": {
					const last = consoleEntries.at(-1);
					if (last && typeof params.count === "number") last.repeated = params.count;
					return false;
				}
				case "Page.frameNavigated": {
					const frame = params.frame;
					if (frame && !frame.parentId) keepConsole({
						level: "info",
						time: (/* @__PURE__ */ new Date()).toISOString(),
						text: "(the page navigated)",
						navigated_to: frame.url ?? ""
					});
					return false;
				}
				default: return false;
			}
		};
		const connection = InspectorBackend.Connection.prototype;
		const originalDispatch = connection._dispatchEvent;
		connection._dispatchEvent = function(message) {
			const [domain = ""] = message.method.split(".");
			if (timeline && message.method === "Timeline.eventRecorded") timeline.push(message.params.record);
			if (recordConsole(message)) return void 0;
			if (watched.has(domain)) {
				events.push({
					method: message.method,
					params: message.params,
					time: performance.now()
				});
				if (events.length > MAX_EVENTS) {
					events.shift();
					droppedEvents += 1;
				}
			}
			return originalDispatch.call(this, message);
		};
		const readEvents = (prefix, limit, clear) => {
			const chosen = events.filter((e) => !prefix || e.method.startsWith(prefix));
			const max = Math.min(Math.max(limit || 50, 1), MAX_EVENTS);
			const list = chosen.slice(-max).map((e) => {
				const shown = eventParams(e.method, e.params ?? {});
				const params = JSON.stringify(shown);
				return {
					method: e.method,
					time_ms: Math.round(e.time),
					params: params.length > MAX_EVENT_CHARS ? `${params.slice(0, MAX_EVENT_CHARS)}… (cut)` : shown
				};
			});
			const result = {
				domains: [...watched],
				total: chosen.length,
				dropped: droppedEvents,
				events: list
			};
			if (clear) {
				events.length = 0;
				droppedEvents = 0;
			}
			return result;
		};
		const attach = sharedUntilFailed(async () => {
			const agent = agentFor("Console");
			consoleEntries.length = 0;
			replaying = true;
			try {
				await command(agent, "disable").invoke({});
				await command(agent, "enable").invoke({});
			} finally {
				replaying = false;
			}
			return true;
		});
		const readConsole = async (clear) => {
			await attach();
			const result = {
				dropped: droppedConsole,
				entries: consoleEntries.slice()
			};
			if (clear) {
				consoleEntries.length = 0;
				droppedConsole = 0;
			}
			return result;
		};
		let inheritedProperties = null;
		const matchedStyles = async ({ path, ancestors, hide_value_rules }) => {
			const css = agentFor("CSS");
			const dom = agentFor("DOM");
			await command(css, "enable").invoke({}).catch(() => {});
			if (!inheritedProperties) {
				const supported = await command(css, "getSupportedCSSProperties").invoke({});
				inheritedProperties = new Set((supported.cssProperties ?? []).filter((p) => p.inherited).map((p) => p.name));
			}
			const root = WI.domManager ? await new Promise((resolve) => WI.domManager?.requestDocument(resolve)) : { id: (await command(dom, "getDocument").invoke({})).root.nodeId };
			if (!root) throw new Error("the page's document is not available");
			const { nodeId } = await command(dom, "querySelector").invoke({
				nodeId: root.id,
				selector: path
			});
			if (!nodeId) throw new Error("the element is no longer on the page");
			const matched = await command(css, "getMatchedStylesForNode").invoke({
				nodeId,
				includePseudo: true,
				includeInherited: true
			});
			const inline = await command(css, "getInlineStylesForNode").invoke({ nodeId }).catch(() => ({}));
			return shortenStyles(matched, inline, inheritedProperties, ancestors, hide_value_rules);
		};
		const describe = (rule) => {
			const { spec } = rule;
			return {
				id: rule.id,
				url: rule.url,
				stage: rule.stage,
				method: rule.method || void 0,
				body_pattern: spec.body_pattern || void 0,
				delay_ms: spec.delay_ms || void 0,
				hits: rule.hits,
				response: spec.error ? `fails with ${spec.error}` : spec.modify ? { modified: spec.modify } : { status: spec.status ?? (rule.stage === "response" ? "original" : 200) }
			};
		};
		const ready = async () => {
			const runtime = WI.mainTarget?.RuntimeAgent;
			if (!runtime) return false;
			return command(runtime, "evaluate").invoke({ expression: "1" }).then(() => true, () => false);
		};
		const raw = (method, params) => {
			const [domain = "", name] = method.split(".");
			const agent = agentFor(domain);
			watched.add(domain);
			if (!name || typeof agent[name]?.invoke !== "function") throw new Error(`unknown command: ${method}`);
			return command(agent, name).invoke(params || {});
		};
		const regexOf = (name, text) => {
			try {
				return new RegExp(text, "i");
			} catch (e) {
				throw new Error(`${name} is not a valid regular expression: ${e.message}`, { cause: e });
			}
		};
		const ERRORS = [
			"General",
			"AccessControl",
			"Cancellation",
			"Timeout"
		];
		const addMock = async (spec) => {
			const stage = spec.stage === "response" ? "response" : "request";
			if (spec.stage && spec.stage !== "request" && spec.stage !== "response") throw new Error(`unknown stage ${spec.stage}; use request or response`);
			if (spec.error && !ERRORS.includes(spec.error)) throw new Error(`unknown error ${spec.error}; use ${ERRORS.join(", ")}`);
			if (stage === "response" && (spec.error || spec.modify)) throw new Error("error and modify work only at the request stage");
			if (stage === "response" && content(spec) === null) throw new Error("the response stage needs body or path (the real body cannot be kept)");
			const rule = {
				id: `m${nextRule++}`,
				url: spec.url,
				regex: regexOf("url", spec.url),
				method: spec.method ? spec.method.toUpperCase() : null,
				bodyPattern: spec.body_pattern ? regexOf("body_pattern", spec.body_pattern) : null,
				stage,
				spec,
				hits: 0
			};
			const agent = agentFor("Network");
			await command(agent, "setInterceptionEnabled").invoke({ enabled: true }).catch(() => {});
			await command(agent, "addInterception").invoke(interception(rule.url, stage));
			rules.push(rule);
			return describe(rule);
		};
		const removeInterception = (url, stage) => command(agentFor("Network"), "removeInterception").invoke(interception(url, stage)).catch(() => {});
		const removeMock = async (id) => {
			const index = rules.findIndex((r) => r.id === id);
			if (index < 0) throw new Error(`no mock ${id}`);
			const [rule] = rules.splice(index, 1);
			if (rule && !rules.some((r) => r.url === rule.url && r.stage === rule.stage)) await removeInterception(rule.url, rule.stage);
			return { removed: id };
		};
		const clearMocks = async () => {
			const keys = new Map(rules.map((r) => [`${r.stage} ${r.url}`, r]));
			rules.length = 0;
			for (const rule of keys.values()) await removeInterception(rule.url, rule.stage);
			return { cleared: keys.size };
		};
		const allResources = () => {
			const resources = [];
			for (const frame of WI.networkManager.frames) {
				if (frame.mainResource) resources.push(frame.mainResource);
				for (const resource of frame.resourceCollection) resources.push(resource);
			}
			return resources.toSorted((a, b) => (a.requestSentTimestamp ?? 0) - (b.requestSentTimestamp ?? 0));
		};
		const ms = (from, to) => typeof from === "number" && typeof to === "number" && from > 0 && to >= from ? Math.round((to - from) * 1e3) : void 0;
		const responses = async (q) => {
			let list = allResources();
			if (q.request_id) list = list.filter((r) => r.requestIdentifier === q.request_id);
			if (q.url) list = list.filter((r) => r.url.includes(q.url ?? ""));
			if (q.method) list = list.filter((r) => r.requestMethod === q.method?.toUpperCase());
			const total = list.length;
			list = q.all || q.request_id ? list.slice(-200) : list.slice(-1);
			const max = Math.max(q.max_chars || (q.all ? 2e3 : 5e3), 100);
			const out = [];
			for (const r of list) {
				const t = r.timingData;
				const item = {
					request_id: r.requestIdentifier,
					url: r.url,
					method: r.requestMethod,
					status: r.statusCode,
					status_text: r.statusText,
					type: r.type,
					mime_type: r.mimeType,
					failed: r.failed || void 0,
					error: r.failureReasonText || void 0,
					request_headers: redactHeaders(r.requestHeaders),
					response_headers: redactHeaders(r.responseHeaders),
					request_body: r.requestData ? redactBody(r.requestData, headerValue(r.requestHeaders, "content-type")).slice(0, max) : void 0,
					size: r.size,
					timing_ms: t ? {
						total: ms(t.startTime, t.responseEnd),
						dns: ms(t.domainLookupStart, t.domainLookupEnd),
						connect: ms(t.connectStart, t.connectEnd),
						waiting: ms(t.requestStart, t.responseStart),
						download: ms(t.responseStart, t.responseEnd)
					} : void 0
				};
				if (q.body && r.finished) {
					const result = await r.requestContent().catch(() => null);
					if (result && typeof result.rawContent === "string") {
						item.body = result.rawBase64Encoded ? `(binary, ${result.rawContent.length} base64 characters)` : redactBody(result.rawContent, r.mimeType ?? "").slice(0, max);
						item.body_truncated = !result.rawBase64Encoded && result.rawContent.length > max;
					}
				}
				out.push(item);
			}
			return {
				total,
				returned: out.length,
				requests: out
			};
		};
		let initScript = null;
		let textPairs = null;
		const preference = async (name, value) => {
			const page = agentFor("Page");
			await command(page, "overrideUserPreference").invoke(value ? {
				name,
				value
			} : { name });
		};
		const overrides = async (o) => {
			const page = agentFor("Page");
			const network = agentFor("Network");
			const done = [];
			if (o.reduced_motion !== void 0) {
				const value = o.reduced_motion === "reduce" ? "Reduce" : o.reduced_motion ? "NoPreference" : null;
				await preference("PrefersReducedMotion", value);
				done.push("reduced motion");
			}
			if (o.contrast !== void 0) {
				const value = o.contrast === "more" ? "More" : o.contrast ? "NoPreference" : null;
				await preference("PrefersContrast", value);
				done.push("contrast");
			}
			const setting = async (name, value, label) => {
				if (value === void 0) return;
				await command(page, "overrideSetting").invoke(value === null ? { setting: name } : {
					setting: name,
					value
				});
				done.push(label);
			};
			await setting("ScriptEnabled", o.javascript, "JavaScript (applies after a reload)");
			await setting("ImagesEnabled", o.images, "images");
			if (o.cache !== void 0) {
				await command(network, "setResourceCachingDisabled").invoke({ disabled: o.cache === false });
				done.push("cache");
			}
			if (o.extra_headers !== void 0) {
				await command(network, "setExtraHTTPHeaders").invoke({ headers: o.extra_headers ?? {} });
				done.push("extra headers");
			}
			if (o.init_script !== void 0 || o.text_replace !== void 0) {
				if (o.init_script !== void 0) initScript = o.init_script;
				if (o.text_replace !== void 0) textPairs = o.text_replace?.length ? o.text_replace : null;
				const replace = textPairs ? textReplaceScript(textPairs) : "";
				const source = [initScript ?? "", replace].filter(Boolean).join("\n;\n");
				await command(page, "setBootstrapScript").invoke(source ? { source } : {});
				if (o.init_script !== void 0) done.push("init script (applies from the next load)");
				if (replace) await command(agentFor("Runtime"), "evaluate").invoke({ expression: replace });
				if (o.text_replace !== void 0) done.push("text replacement");
			}
			return done;
		};
		const timelineStart = async () => {
			const agent = agentFor("Timeline");
			timeline = [];
			await command(agent, "start").invoke({ maxCallStackDepth: 5 });
			return { recording: true };
		};
		const timelineStop = async () => {
			if (!timeline) throw new Error("the timeline is not recording; call performance with action start first");
			await command(agentFor("Timeline"), "stop").invoke({});
			await delay(200);
			const records = withoutScreenshots(timeline);
			timeline = null;
			return {
				summary: summarizeTimeline(records),
				data: JSON.stringify(records)
			};
		};
		const heapSnapshot = async (className) => {
			const result = await command(agentFor("Heap"), "snapshot").invoke({});
			return {
				summary: summarizeHeap(result.snapshotData, className),
				data: result.snapshotData
			};
		};
		const har = async (filter) => {
			const chosen = allResources().filter((r) => !filter || r.url.includes(filter));
			const archive = redactHar(await WI.HARBuilder.buildArchive(chosen));
			return {
				entries: chosen.length,
				har: JSON.stringify(archive, null, 1)
			};
		};
		const appearance = async ({ color_scheme, media }) => {
			const page = agentFor("Page");
			if (color_scheme !== void 0) {
				const value = color_scheme === "light" ? "Light" : color_scheme === "dark" ? "Dark" : null;
				if (typeof page.overrideUserPreference?.invoke === "function") {
					const name = InspectorBackend.Enum?.Page?.UserPreferenceName?.PrefersColorScheme ?? "PrefersColorScheme";
					await page.overrideUserPreference.invoke(value ? {
						name,
						value
					} : { name });
				} else if (typeof page.setForcedAppearance?.invoke === "function") await page.setForcedAppearance.invoke(value ? { appearance: value } : {});
				else throw new Error("this macOS cannot emulate the color scheme");
			}
			if (media !== void 0) {
				if (typeof page.setEmulatedMedia?.invoke !== "function") throw new Error("this macOS cannot emulate CSS media");
				await page.setEmulatedMedia.invoke({ media: media || "" });
			}
			return true;
		};
		const reset = async () => {
			await clearMocks();
			await appearance({
				color_scheme: null,
				media: null
			}).catch(() => {});
			if (timeline) await timelineStop().catch(() => {});
			for (const [key, value] of Object.entries({
				reduced_motion: null,
				contrast: null,
				javascript: null,
				images: null,
				cache: null,
				extra_headers: null,
				init_script: null,
				text_replace: null
			})) await overrides({ [key]: value }).catch(() => {});
			watched.clear();
			events.length = 0;
			consoleEntries.length = 0;
			droppedConsole = 0;
			return true;
		};
		const call = (c) => {
			switch (c.fn) {
				case "ready": return ready();
				case "command": return raw(c.args.method, c.args.params);
				case "add_mock": return addMock(c.args);
				case "remove_mock": return removeMock(c.args.id);
				case "list_mocks": return rules.map(describe);
				case "clear_mocks": return clearMocks();
				case "har": return har(c.args.filter);
				case "appearance": return appearance(c.args);
				case "overrides": return overrides(c.args);
				case "events": return readEvents(c.args.prefix, c.args.limit, c.args.clear);
				case "timeline_start": return timelineStart();
				case "timeline_stop": return timelineStop();
				case "heap_snapshot": return heapSnapshot(c.args.class_name);
				case "gc": return command(agentFor("Heap"), "gc").invoke({});
				case "responses": return responses(c.args);
				case "attach": return attach();
				case "console": return readConsole(c.args.clear);
				case "matched_styles": return matchedStyles(c.args);
				case "reset": return reset();
				default: throw new Error(`unknown call: ${JSON.stringify(c)}`);
			}
		};
		return { call };
	};
	window.__noctisDevtools ??= install();
})();
