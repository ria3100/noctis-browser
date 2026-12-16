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

  globalThis.__noctisAgent = {
    snapshot,
    element,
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
