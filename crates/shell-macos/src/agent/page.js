// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// エージェントのツールがページの中で使う関数。ページから見えない WKContentWorld で動かす。
// 要素の ref（e1, e2, …）は、この world の中だけに覚える（ページのスクリプトからは見えない）。
(() => {
  if (globalThis.__noctisAgent) return;
  const MAX_ELEMENTS = 600;
  const INTERACTIVE_ROLES = new Set([
    "button", "link", "checkbox", "radio", "switch", "tab", "menuitem", "menuitemcheckbox",
    "menuitemradio", "option", "combobox", "textbox", "searchbox", "slider", "spinbutton", "treeitem",
  ]);
  let refs = new Map();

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
    refs = new Map();
    const lines = [];
    let count = 0;
    let lastRef = 0;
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
      const ref = "e" + ++lastRef;
      refs.set(ref, new WeakRef(el));
      let line = `[${ref}] ${r} "${label(el)}"`;
      if (r === "link") {
        const href = el.getAttribute("href");
        if (href && !href.startsWith("javascript:")) line += ` -> ${clean(href, 120)}`;
      }
      if (r === "textbox" || r === "searchbox" || r === "combobox") {
        const value = tag === "select" ? el.selectedOptions[0]?.innerText : (el.value ?? el.innerText);
        if (value) line += ` value="${clean(value, 60)}"`;
        if (tag === "select") {
          line += " options=[" + Array.from(el.options).slice(0, 30).map((o) => JSON.stringify(clean(o.label, 30))).join(", ") + "]";
        }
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
    if (!el || !el.isConnected) throw new Error(`element ${ref} is gone; take a new page_snapshot`);
    return el;
  };

  // ここから操作。ユーザーの入力ではなく、スクリプトから作ったイベントで行う（画面やカーソルは使わない）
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
    // React などは value のセッターを見張っているので、要素の型の元のセッターで入れる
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
      // 一番上にある要素に送る（ラベルの中の文字などを押したときと同じ）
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

  globalThis.__noctisAgent = {
    snapshot,
    element,
    actions,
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
