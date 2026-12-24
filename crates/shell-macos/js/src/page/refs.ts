// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { checkSelector } from "../shared/secret.ts";

// Element refs (e1, e2, ...) are stable per element across snapshots and exist only in the
// agent content world.
const refs = new Map<string, WeakRef<Element>>();
const refOf = new WeakMap<Element, string>();
let lastRef = 0;

export const remember = (el: Element): string => {
  const known = refOf.get(el);
  if (known && refs.get(known)?.deref() === el) return known;
  const ref = `e${++lastRef}`;
  refs.set(ref, new WeakRef(el));
  refOf.set(el, ref);
  return ref;
};

export const forgetGone = (): void => {
  for (const [ref, weak] of refs) {
    const el = weak.deref();
    if (!el || !el.isConnected) refs.delete(ref);
  }
};

export const element = (ref: string): HTMLElement => {
  const el = refs.get(ref)?.deref();
  if (!el || !el.isConnected) {
    throw new Error(`element ${ref} is no longer on the page; use the latest outline`);
  }
  return el as HTMLElement;
};

/** The element given by `ref` or `selector`, or null when neither is given. */
export const target = (ref: string | null, selector: string | null): HTMLElement | null => {
  if (ref) return element(ref);
  if (selector) {
    checkSelector(selector);
    const el = document.querySelector(selector);
    if (!el) throw new Error(`no element matches ${selector}`);
    return el as HTMLElement;
  }
  return null;
};
