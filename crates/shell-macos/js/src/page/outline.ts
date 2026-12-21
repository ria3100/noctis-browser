// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The page outline: headings and interactive elements with refs.
import type { Snapshot } from "../generated/Snapshot.ts";
import { isSecretField } from "../shared/secret.ts";
import { clean } from "../shared/text.ts";
import { activeElement } from "./dom.ts";
import { forgetGone, remember } from "./refs.ts";

const MAX_ELEMENTS = 600;
/** Nested open shadow roots to look into. */
const MAX_SHADOW_DEPTH = 8;
const INTERACTIVE_ROLES = new Set([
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
  "treeitem",
]);

export const visible = (el: Element): boolean => {
  const rect = el.getBoundingClientRect();
  if (rect.width === 0 && rect.height === 0) return false;
  const style = getComputedStyle(el);
  return style.visibility !== "hidden" && style.display !== "none" && style.opacity !== "0";
};

export const role = (el: HTMLElement): string | null => {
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
    if (["button", "submit", "reset", "image"].includes(type)) return "button";
    if (type === "checkbox" || type === "radio") return type;
    if (type === "search") return "searchbox";
    if (type === "range") return "slider";
    if (type === "file") return "file";
    return "textbox";
  }
  if (el.isContentEditable && el.parentElement && !el.parentElement.isContentEditable) {
    return "textbox";
  }
  return null;
};

export const label = (el: HTMLElement): string => {
  const aria = el.getAttribute("aria-label");
  if (aria) return clean(aria);
  const by = el.getAttribute("aria-labelledby");
  if (by) {
    const root = el.getRootNode() as Document | ShadowRoot;
    const text = by
      .split(" ")
      .map((id) => root.getElementById?.(id)?.innerText || "")
      .join(" ");
    if (clean(text)) return clean(text);
  }
  const labels = (el as HTMLInputElement).labels;
  if (labels && labels.length) return clean(labels[0]?.innerText);
  const tag = el.tagName.toLowerCase();
  if (tag !== "input" && tag !== "textarea" && tag !== "select") {
    const text = clean(el.innerText);
    if (text) return text;
  }
  const input = el as HTMLInputElement;
  return clean(
    el.getAttribute("placeholder") ||
      el.getAttribute("title") ||
      el.getAttribute("alt") ||
      (tag === "input" && ["button", "submit", "reset"].includes(input.type) ? input.value : "") ||
      el.querySelector?.("img[alt]")?.getAttribute("alt") ||
      "",
  );
};

const DIALOG_ROLES = new Set(["dialog", "alertdialog"]);

/** States shown after an element, as the accessibility tree reports them. */
const states = (el: HTMLElement, r: string): string => {
  let text = "";
  const aria = (name: string) => el.getAttribute(`aria-${name}`);
  if (
    (r === "checkbox" ||
      r === "radio" ||
      r === "switch" ||
      r === "menuitemcheckbox" ||
      r === "menuitemradio") &&
    ((el as HTMLInputElement).checked || aria("checked") === "true")
  ) {
    text += " checked";
  }
  if (aria("checked") === "mixed" || (el as HTMLInputElement).indeterminate) text += " mixed";
  if (aria("pressed") === "true") text += " pressed";
  if (aria("selected") === "true" || (el instanceof HTMLOptionElement && el.selected)) {
    text += " selected";
  }
  const expanded = aria("expanded");
  if (
    expanded === "true" ||
    (el.localName === "summary" && el.parentElement?.hasAttribute("open"))
  ) {
    text += " expanded";
  } else if (expanded === "false" || el.localName === "summary") {
    text += " collapsed";
  }
  if ((el as HTMLInputElement).required || aria("required") === "true") text += " required";
  if (aria("invalid") === "true") text += " invalid";
  if ((el as HTMLButtonElement).disabled || aria("disabled") === "true") text += " disabled";
  return text;
};

const describe = (el: HTMLElement, r: string, tag: string): string => {
  const ref = remember(el);
  let line = `[${ref}] ${r} "${label(el)}"`;
  if (r === "link") {
    const href = el.getAttribute("href");
    if (href && !href.startsWith("javascript:")) line += ` -> ${clean(href, 120)}`;
  }
  if (r === "textbox" || r === "searchbox" || r === "combobox") {
    const select = el as HTMLSelectElement;
    const value =
      tag === "select"
        ? select.selectedOptions[0]?.innerText
        : ((el as HTMLInputElement).value ?? el.innerText);
    if (value) {
      line += isSecretField(el)
        ? ` (${el.type === "password" ? "password" : "secret"}, filled)`
        : ` value="${clean(value, 60)}"`;
    }
    if (tag === "select") {
      const options = Array.from(select.options)
        .slice(0, 30)
        .map((o) => JSON.stringify(clean(o.label, 30)));
      line += ` options=[${options.join(", ")}]`;
    }
  }
  const files = (el as HTMLInputElement).files;
  if (r === "file" && files?.length) {
    line += ` files=[${Array.from(files)
      .map((f) => JSON.stringify(clean(f.name, 40)))
      .join(", ")}]`;
  }
  line += states(el, r);
  if (el === activeElement()) line += " focused";
  return line;
};

export const snapshot = (): Snapshot => {
  forgetGone();
  const lines: string[] = [];
  let count = 0;
  let truncated = false;
  // Walks a document or shadow root, then the open shadow roots inside it in place.
  const walk = (root: Node, depth: number): void => {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (count >= MAX_ELEMENTS) {
        truncated = true;
        return;
      }
      const el = node as HTMLElement;
      const tag = el.tagName.toLowerCase();
      if (tag === "script" || tag === "style" || tag === "noscript" || tag === "template") continue;
      if (/^h[1-6]$/.test(tag)) {
        if (visible(el) && clean(el.innerText)) {
          lines.push("#".repeat(Number(tag[1])) + " " + clean(el.innerText, 120));
          count++;
        }
      } else {
        const r = role(el);
        const dialog =
          (r !== null && DIALOG_ROLES.has(r)) || (tag === "dialog" && el.hasAttribute("open"));
        if (dialog && visible(el)) {
          const modal = el.getAttribute("aria-modal") === "true" || el.matches(":modal");
          lines.push(`${modal ? "modal " : ""}dialog "${label(el) || clean(el.innerText, 60)}":`);
          count++;
        } else if (
          r &&
          INTERACTIVE_ROLES.has(r) &&
          visible(el) &&
          !el.closest("[aria-hidden=true]")
        ) {
          count++;
          lines.push(describe(el, r, tag));
        }
      }
      if (el.shadowRoot && depth < MAX_SHADOW_DEPTH) walk(el.shadowRoot, depth + 1);
    }
  };
  walk(document.body || document.documentElement, 0);
  if (truncated) lines.push(`(only the first ${MAX_ELEMENTS} elements are listed)`);
  return { title: document.title, url: location.href, outline: lines.join("\n") };
};
