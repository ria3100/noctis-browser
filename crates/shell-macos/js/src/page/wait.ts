// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import type { WaitCondition } from "../generated/WaitCondition.ts";
import type { WaitState } from "../generated/WaitState.ts";
import { checkSelector } from "../shared/secret.ts";
import { clean } from "../shared/text.ts";
import { label, role, visible } from "./outline.ts";

const CANDIDATES =
  'a, button, input, select, textarea, summary, details, [role], [contenteditable=""], [contenteditable="true"], [tabindex], h1, h2, h3, h4, h5, h6, img, dialog';

const enabled = (el: Element): boolean =>
  !(el as HTMLButtonElement).disabled &&
  el.getAttribute("aria-disabled") !== "true" &&
  !el.closest("fieldset:disabled");

/** Whether `url` (part of the URL, or /regex/) matches the current page. */
export const urlMatches = (pattern: string, href: string): boolean => {
  const regex = /^\/(.+)\/([a-z]*)$/.exec(pattern);
  if (regex) {
    try {
      return new RegExp(regex[1] ?? "", regex[2]).test(href);
    } catch (e) {
      throw new Error(`url is not a valid regular expression: ${(e as Error).message}`, {
        cause: e,
      });
    }
  }
  return href.includes(pattern);
};

const elements = (c: WaitCondition): Element[] => {
  let list: Element[] = [];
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
    const pool = c.selector ? list : Array.from(document.querySelectorAll(CANDIDATES));
    list = pool.filter((el) => {
      const html = el as HTMLElement;
      const tag = el.tagName.toLowerCase();
      const own = role(html) ?? (/^h[1-6]$/.test(tag) ? "heading" : tag === "img" ? "img" : null);
      return own === wanted && (!name || label(html).toLowerCase().includes(name));
    });
  }
  return list;
};

export const waitFor = (c: WaitCondition): WaitState => {
  const want = c.state || "visible";
  if (!["visible", "hidden", "enabled"].includes(want)) {
    throw new Error(`unknown state ${want}; use visible, hidden or enabled`);
  }
  const checks: boolean[] = [];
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
