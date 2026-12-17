// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Page-side helpers for agent tools, run in a WKContentWorld invisible to page scripts.
// Element refs (e1, e2, ...) live only in this world.
(() => {
  if (globalThis.__noctisAgent) return;
  const MAX_ELEMENTS = 600;
  const INTERACTIVE_ROLES = new Set([
    "button", "link", "checkbox", "radio", "switch", "tab", "menuitem", "menuitemcheckbox",
    "menuitemradio", "option", "combobox", "textbox", "file", "searchbox", "slider", "spinbutton", "treeitem",
  ]);
  // Refs are stable per element across snapshots.
  const refs = new Map();
  let refOf = new WeakMap();
  let lastRef = 0;
  const remember = (el) => {
    const known = refOf.get(el);
    if (known && refs.get(known)?.deref() === el) return known;
    const ref = "e" + ++lastRef;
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

  const visible = (el) => {
    const rect = el.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) return false;
    const style = getComputedStyle(el);
    return style.visibility !== "hidden" && style.display !== "none" && style.opacity !== "0";
  };
  const clean = (text, max = 80) => {
    const t = (text || "").replace(/\s+/g, " ").trim();
    return t.length > max ? t.slice(0, max - 1) + "…" : t;
  };
  // Fields whose values are never returned to the agent (passwords, card number/CVC/expiry, one-time codes),
  // identified by autocomplete and by name/id.
  const SECRET_AUTOCOMPLETE = new Set(["current-password", "new-password", "one-time-code", "cc-number", "cc-csc", "cc-exp", "cc-exp-month", "cc-exp-year"]);
  const SECRET_NAME = /card.?num|cc.?num|cvc|cvv|csc|security.?code|otp|one.?time|totp|passcode|verification.?code/i;
  const isSecretField = (el) => {
    if (!(el instanceof HTMLInputElement)) return false;
    if (el.type === "password") return true;
    const tokens = (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/);
    return tokens.some((t) => SECRET_AUTOCOMPLETE.has(t)) || SECRET_NAME.test(`${el.name} ${el.id}`);
  };
  // outerHTML with the value attribute of secret fields removed.
  const safeOuterHTML = (el) => {
    const inputs = (root) => (root instanceof HTMLInputElement ? [root] : Array.from(root.querySelectorAll("input")));
    const original = inputs(el);
    if (!original.some((i) => isSecretField(i) && i.hasAttribute("value"))) return el.outerHTML;
    const copy = el.cloneNode(true);
    const copied = inputs(copy);
    original.forEach((input, index) => {
      if (isSecretField(input) && copied[index]) copied[index].setAttribute("value", "(hidden)");
    });
    return copy.outerHTML;
  };

  const role = (el) => {
    const explicit = el.getAttribute("role");
    if (explicit) return explicit.split(" ")[0];
    const tag = el.tagName.toLowerCase();
    if (tag === "a" && el.hasAttribute("href")) return "link";
    if (tag === "button" || tag === "summary") return "button";
    if (tag === "select") return "combobox";
    if (tag === "textarea") return "textbox";
    if (tag === "input") {
      const type = (el.getAttribute("type") || "text").toLowerCase();
      if (type === "hidden") return null;
      if (["button", "submit", "reset", "image"].includes(type)) return "button";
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
    if (el.labels && el.labels.length) return clean(el.labels[0].innerText);
    const tag = el.tagName.toLowerCase();
    if (tag !== "input" && tag !== "textarea" && tag !== "select") {
      const text = clean(el.innerText);
      if (text) return text;
    }
    return clean(el.getAttribute("placeholder") || el.getAttribute("title") || el.getAttribute("alt") ||
      (tag === "input" && ["button", "submit", "reset"].includes(el.type) ? el.value : "") ||
      el.querySelector?.("img[alt]")?.getAttribute("alt") || "");
  };

  const snapshot = () => {
    forgetGone();
    const lines = [];
    let count = 0;
    let truncated = false;
    const walker = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_ELEMENT);
    for (let el = walker.currentNode; el; el = walker.nextNode()) {
      if (count >= MAX_ELEMENTS) { truncated = true; break; }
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
      const ref = remember(el);
      let line = `[${ref}] ${r} "${label(el)}"`;
      if (r === "link") {
        const href = el.getAttribute("href");
        if (href && !href.startsWith("javascript:")) line += ` -> ${clean(href, 120)}`;
      }
      if (r === "textbox" || r === "searchbox" || r === "combobox") {
        const value = tag === "select" ? el.selectedOptions[0]?.innerText : (el.value ?? el.innerText);
        if (value) line += isSecretField(el) ? ` (${el.type === "password" ? "password" : "secret"}, filled)` : ` value="${clean(value, 60)}"`;
        if (tag === "select") {
          line += " options=[" + Array.from(el.options).slice(0, 30).map((o) => JSON.stringify(clean(o.label, 30))).join(", ") + "]";
        }
      }
      if (r === "file" && el.files?.length) {
        line += ` files=[${Array.from(el.files).map((f) => JSON.stringify(clean(f.name, 40))).join(", ")}]`;
      }
      if ((r === "checkbox" || r === "radio" || r === "switch") && (el.checked || el.getAttribute("aria-checked") === "true")) {
        line += " checked";
      }
      if (el === document.activeElement) line += " focused";
      lines.push(line);
    }
    if (truncated) lines.push(`(only the first ${MAX_ELEMENTS} elements are listed)`);
    return { title: document.title, url: location.href, outline: lines.join("\n") };
  };

  const element = (ref) => {
    const el = refs.get(ref)?.deref();
    if (!el || !el.isConnected) throw new Error(`element ${ref} is no longer on the page; use the latest outline`);
    return el;
  };

  // Actions: dispatched as synthetic events, without moving the real cursor or using the screen.
  const pointer = (el, type, x, y) => {
    const init = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, button: 0, view: window };
    if (type.startsWith("pointer")) {
      return el.dispatchEvent(new PointerEvent(type, { ...init, pointerId: 1, pointerType: "mouse", isPrimary: true }));
    }
    return el.dispatchEvent(new MouseEvent(type, init));
  };
  const keyInit = (key) => {
    const codes = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, " ": 32 };
    const code = key.length === 1 ? (/[a-z]/i.test(key) ? "Key" + key.toUpperCase() : "") : key;
    const keyCode = codes[key] ?? (key.length === 1 ? key.toUpperCase().charCodeAt(0) : 0);
    return { key, code, keyCode, which: keyCode, bubbles: true, cancelable: true, composed: true };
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
  // Frameworks like React watch the value setter, so use the element type's native setter.
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype
      : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
    if (setter) setter.call(el, text); else el.value = text;
    el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText", data: text }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const submitFrom = (el) => {
    const form = el.form || el.closest?.("form");
    if (form) {
      if (form.requestSubmit) form.requestSubmit(); else form.submit();
      return "submitted the form";
    }
    return "pressed Enter";
  };

  const actions = {
    click(ref) {
      const el = element(ref);
      el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
      const rect = el.getBoundingClientRect();
      const x = rect.left + rect.width / 2;
      const y = rect.top + rect.height / 2;
      // Dispatch to the topmost element, as a real click on e.g. label text would.
      const top = document.elementFromPoint(x, y);
      const target = top && (el === top || el.contains(top)) ? top : el;
      pointer(target, "pointerdown", x, y);
      pointer(target, "mousedown", x, y);
      if (typeof target.focus === "function") target.focus({ preventScroll: true });
      pointer(target, "pointerup", x, y);
      pointer(target, "mouseup", x, y);
      pointer(target, "click", x, y);
      return { done: `clicked ${ref}` };
    },
    type(ref, text, submit) {
      const el = element(ref);
      el.scrollIntoView({ block: "center", behavior: "instant" });
      if (typeof el.focus === "function") el.focus({ preventScroll: true });
      setValue(el, text);
      if (!submit) return { done: `typed into ${ref}` };
      return { done: press(el, "Enter") ? submitFrom(el) : "pressed Enter (the page handled it)" };
    },
    pressKey(key) {
      const el = document.activeElement || document.body;
      const allowed = press(el, key);
      if (allowed && key === "Enter" && (el instanceof HTMLInputElement)) return { done: submitFrom(el) };
      return { done: `pressed ${key}` };
    },
    select(ref, value) {
      const el = element(ref);
      if (!(el instanceof HTMLSelectElement)) throw new Error(`${ref} is not a select element; click it instead`);
      const option = Array.from(el.options).find((o) => o.value === value)
        || Array.from(el.options).find((o) => o.label.trim() === value.trim());
      if (!option) throw new Error(`no option "${value}" in ${ref}`);
      setValue(el, option.value);
      return { done: `selected "${option.label.trim()}"` };
    },
    scroll(direction, ref) {
      if (ref) {
        element(ref).scrollIntoView({ block: "center", behavior: "instant" });
        return { done: `scrolled ${ref} into view` };
      }
      const amount = window.innerHeight * 0.8 * (direction === "up" ? -1 : 1);
      window.scrollBy({ top: amount, behavior: "instant" });
      return { done: `scrolled ${direction === "up" ? "up" : "down"}`, at_top: window.scrollY <= 0, at_bottom: window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2 };
    },
  };

  // Detects possibly irreversible actions, which the user is asked to confirm once with the reason shown:
  // buttons labelled purchase/delete etc., password or card input, and submitting forms containing them.
  const RISKY_WORDS = /(購入|注文|支払|決済|送金|振込|振り込|削除|退会|解約|申し込|申込|契約|purchase|buy|place order|checkout|pay|payment|delete|unsubscribe|close account|cancel subscription|transfer|send money)/i;
  const words = (el) => clean([el.innerText, isSecretField(el) ? "" : el.value, el.getAttribute?.("aria-label"), el.title].filter((t) => typeof t === "string" && t).join(" "), 40);
  const sensitiveForm = (form) => {
    if (!form) return null;
    if (form.querySelector('input[type="password"]')) return "パスワードを含むフォームの送信";
    if (form.querySelector('[autocomplete^="cc-"], input[name*="card" i], input[name*="cvc" i], input[name*="cvv" i]')) {
      return "カード情報を含むフォームの送信";
    }
    const button = form.querySelector('[type="submit"], button:not([type="button"])');
    if (button && RISKY_WORDS.test(words(button))) return `「${words(button)}」のフォームの送信（購入・削除などの取り消せない操作かもしれません）`;
    return null;
  };
  const risk = (tool, ref, submit) => {
    const el = tool === "press_key" ? document.activeElement : element(ref);
    if (!el || el === document.body) return { reason: null };
    if (tool === "type") {
      if (el instanceof HTMLInputElement && el.type === "password") return { reason: "パスワード欄への入力" };
      if ((el.getAttribute("autocomplete") || "").startsWith("cc-")) return { reason: "カード情報の入力" };
    }
    if (tool === "select_option" || ((tool === "type" || tool === "press_key") && !submit)) return { reason: null };
    const form = el.form || el.closest?.("form");
    if (tool === "click") {
      const clickable = el.closest?.('button, a, [role="button"], input[type="submit"], input[type="button"]') || el;
      const text = words(clickable);
      if (text && RISKY_WORDS.test(text)) return { reason: `「${text}」を押す（購入・削除などの取り消せない操作かもしれません）` };
      const submits = clickable.form && (clickable.type === "submit" || clickable.type === "image");
      return { reason: submits ? sensitiveForm(clickable.form) : null };
    }
    return { reason: sensitiveForm(form) };
  };

  const target = (ref, selector) => {
    if (ref) return element(ref);
    if (selector) {
      const el = document.querySelector(selector);
      if (!el) throw new Error(`no element matches ${selector}`);
      return el;
    }
    return null;
  };
  const slice = (text, offset, max) => {
    const start = Math.max(0, offset | 0);
    const part = text.slice(start, start + max);
    const result = { length: text.length, offset: start, content: part };
    if (start + part.length < text.length) result.next_offset = start + part.length;
    return result;
  };
  const doctype = () => {
    const d = document.doctype;
    return d ? `<!DOCTYPE ${d.name}${d.publicId ? ` PUBLIC "${d.publicId}"` : ""}${d.systemId ? ` "${d.systemId}"` : ""}>\n` : "";
  };
  const html = (ref, selector, offset, max) => {
    const el = target(ref, selector);
    const text = el ? safeOuterHTML(el) : doctype() + safeOuterHTML(document.documentElement);
    return { url: location.href, ...slice(text, offset, max) };
  };
  const cssPath = (el) => {
    const parts = [];
    for (let node = el; node && node.nodeType === 1 && parts.length < 8; node = node.parentElement) {
      let part = node.tagName.toLowerCase();
      if (node.id) { parts.unshift(`${part}#${CSS.escape(node.id)}`); break; }
      const parent = node.parentElement;
      if (parent) {
        const same = Array.from(parent.children).filter((c) => c.tagName === node.tagName);
        if (same.length > 1) part += `:nth-of-type(${same.indexOf(node) + 1})`;
      }
      parts.unshift(part);
    }
    return parts.join(" > ");
  };
  // Never return secret field values.
  const secret = (el, name) => name === "value" && isSecretField(el);
  const KEY_ATTRIBUTES = ["id", "class", "name", "type", "href", "src", "action", "method", "role", "aria-label", "placeholder", "value"];
  const brief = (el) => {
    const attributes = {};
    for (const name of KEY_ATTRIBUTES) {
      const value = name === "value" && "value" in el && typeof el.value === "string" ? el.value : el.getAttribute(name);
      if (value) attributes[name] = secret(el, name) ? "(hidden)" : clean(value, 120);
    }
    return { ref: remember(el), tag: el.tagName.toLowerCase(), attributes, text: clean(el.innerText || el.textContent, 100), visible: visible(el) };
  };
  const find = (selector, limit) => {
    const all = document.querySelectorAll(selector);
    const max = Math.min(Math.max(1, limit | 0 || 50), 200);
    return { total: all.length, matches: Array.from(all).slice(0, max).map(brief) };
  };
  const STYLES = ["display", "position", "visibility", "opacity", "z-index", "width", "height", "margin", "padding", "color", "background-color", "font-family", "font-size", "font-weight", "line-height", "overflow", "pointer-events", "cursor"];
  const inspect = (ref, selector, extra) => {
    const el = target(ref, selector);
    if (!el) throw new Error("give ref or selector");
    const attributes = {};
    for (const a of el.attributes) attributes[a.name] = secret(el, a.name) ? "(hidden)" : clean(a.value, 300);
    const rect = el.getBoundingClientRect();
    const computed = getComputedStyle(el);
    const styles = {};
    for (const name of STYLES.concat(Array.isArray(extra) ? extra.map(String) : [])) styles[name] = computed.getPropertyValue(name);
    const outer = safeOuterHTML(el);
    return {
      ref: remember(el),
      tag: el.tagName.toLowerCase(),
      path: cssPath(el),
      attributes,
      box: { x: Math.round(rect.x + scrollX), y: Math.round(rect.y + scrollY), width: Math.round(rect.width), height: Math.round(rect.height), in_viewport: rect.bottom > 0 && rect.top < innerHeight },
      styles,
      children: el.children.length,
      text: clean(el.innerText || el.textContent, 300),
      outer_html: outer.length > 2000 ? outer.slice(0, 2000) + "…" : outer,
    };
  };
  const network = (filter, type, limit) => {
    const entries = performance.getEntriesByType("navigation").concat(performance.getEntriesByType("resource"));
    let list = entries.map((e) => {
      const item = { url: e.name, type: e.initiatorType || e.entryType, start_ms: Math.round(e.startTime), duration_ms: Math.round(e.duration) };
      if (e.transferSize) item.transfer_bytes = e.transferSize;
      if (e.decodedBodySize) item.body_bytes = e.decodedBodySize;
      if (e.responseStatus) item.status = e.responseStatus;
      if (e.nextHopProtocol) item.protocol = e.nextHopProtocol;
      if (e.transferSize === 0 && e.decodedBodySize > 0) item.cached = true;
      return item;
    });
    if (filter) list = list.filter((i) => i.url.includes(filter));
    if (type) list = list.filter((i) => i.type === type);
    const max = Math.min(Math.max(1, limit | 0 || 100), 500);
    return { url: location.href, total: list.length, requests: list.slice(-max) };
  };

  // Waits until DOM changes stop for quietMs, or maxMs elapses.
  const settle = (quietMs = 150, maxMs = 2000) => new Promise((resolve) => {
    let timer;
    const finish = () => { observer.disconnect(); clearTimeout(timer); clearTimeout(limit); resolve(true); };
    const observer = new MutationObserver(() => { clearTimeout(timer); timer = setTimeout(finish, quietMs); });
    observer.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    timer = setTimeout(finish, quietMs);
    const limit = setTimeout(finish, maxMs);
  });

  // Fetch with the page's cookies and CORS rules; the body is returned only for text responses.
  const request = async (url, method, headers, body, max) => {
    const response = await fetch(new URL(url, location.href).href, {
      method, headers: headers || {}, body: body ?? undefined, credentials: "include", redirect: "follow",
    });
    const type = response.headers.get("content-type") || "";
    const textual = !type || /^(text\/|application\/(json|xml|javascript|x-www-form-urlencoded))|\+(json|xml)\b/i.test(type);
    const text = method === "HEAD" ? "" : textual ? await response.text() : `(binary response: ${type})`;
    return {
      status: response.status, status_text: response.statusText, url: response.url, redirected: response.redirected,
      content_type: type, body: text.slice(0, max), truncated: text.length > max,
    };
  };

  // Sets a file input as if the user picked files (`files`: array of { name, type, data: base64 }).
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
    el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return { done: `attached ${files.map((f) => f.name).join(", ")} to ${ref}` };
  };

  globalThis.__noctisAgent = {
    request,
    upload,
    snapshot,
    settle,
    element,
    actions,
    risk,
    html,
    find,
    inspect,
    network,
    text(max) {
      const text = (document.body?.innerText || "").replace(/\n{3,}/g, "\n\n").trim();
      return { title: document.title, url: location.href, text: text.slice(0, max), truncated: text.length > max };
    },
    selection() {
      return { text: String(window.getSelection() || "") };
    },
    waitText(text) {
      return { found: (document.body?.innerText || "").includes(text), loading: document.readyState !== "complete" };
    },
  };
})();
