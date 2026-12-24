// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Durable descriptions of elements, so recorded flows can find them again on a later visit.
import type { Locator } from "../generated/Locator.ts";
import { checkSelector } from "../shared/secret.ts";
import { clean } from "../shared/text.ts";
import { label, role, visible } from "./outline.ts";
import { element, remember } from "./refs.ts";

const MAX_DEPTH = 8;

const unique = (selector: string): boolean => {
  try {
    return document.querySelectorAll(selector).length === 1;
  } catch {
    return false;
  }
};

/** A CSS path: the nearest id, then tag:nth-of-type steps. */
export const cssPath = (el: Element): string => {
  if (el.id && unique(`#${CSS.escape(el.id)}`)) return `#${CSS.escape(el.id)}`;
  const steps: string[] = [];
  let node: Element | null = el;
  for (let depth = 0; node && node !== document.documentElement && depth < MAX_DEPTH; depth++) {
    if (node.id && unique(`#${CSS.escape(node.id)}`)) {
      steps.unshift(`#${CSS.escape(node.id)}`);
      break;
    }
    const tag = node.tagName.toLowerCase();
    const parent: Element | null = node.parentElement;
    const same = parent
      ? Array.from(parent.children).filter((c) => c.tagName === node?.tagName)
      : [];
    steps.unshift(same.length > 1 ? `${tag}:nth-of-type(${same.indexOf(node) + 1})` : tag);
    node = parent;
  }
  return steps.join(" > ");
};

export const locate = (ref: string): Locator => {
  const el = element(ref);
  return {
    role: role(el),
    name: label(el) || null,
    selector: cssPath(el),
    text: clean(el.innerText, 60) || null,
  };
};

const candidates = (): HTMLElement[] =>
  Array.from(document.querySelectorAll<HTMLElement>("body *")).filter(visible);

/** A ref for the element the locator describes; role and name first, then the CSS path, then text. */
export const resolve = (locator: Locator): string => {
  if (locator.selector) checkSelector(locator.selector);
  if (locator.role) {
    const name = locator.name ?? "";
    const matches = candidates().filter((el) => role(el) === locator.role && label(el) === name);
    const [first] = matches;
    if (first && (matches.length === 1 || !locator.selector)) return remember(first);
    if (matches.length > 1 && locator.selector) {
      const exact = matches.find((el) => el.matches(locator.selector ?? ""));
      if (exact) return remember(exact);
      return remember(matches[0] as HTMLElement);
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
  throw new Error(
    `could not find the element (${locator.role ?? "element"} "${locator.name ?? locator.text ?? ""}")`,
  );
};
