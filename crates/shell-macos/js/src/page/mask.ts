// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { isSecretField } from "../shared/secret.ts";

const PROPERTY = "-webkit-text-security";

/** Hidden text shows again by itself after this long, in case the capture never ends. */
const MASK_TIMEOUT_MS = 15_000;

interface Masked {
  el: HTMLInputElement;
  value: string;
  priority: string;
  hadStyle: boolean;
}

const masked: Masked[] = [];
let restoreTimer: ReturnType<typeof setTimeout> | undefined;

/** Filled secret fields other than passwords (which show dots already), in shadow roots too. */
const secretFields = (root: Document | ShadowRoot, found: HTMLInputElement[]): void => {
  for (const el of root.querySelectorAll("*")) {
    if (el instanceof HTMLInputElement && el.type !== "password" && el.value && isSecretField(el)) {
      found.push(el);
    }
    if (el.shadowRoot) secretFields(el.shadowRoot, found);
  }
};

/** Shows the text of the fields hidden by `maskSecrets` again, as it was. */
export const unmaskSecrets = (): number => {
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
export const maskSecrets = (): number => {
  unmaskSecrets();
  const found: HTMLInputElement[] = [];
  secretFields(document, found);
  for (const el of found) {
    masked.push({
      el,
      value: el.style.getPropertyValue(PROPERTY),
      priority: el.style.getPropertyPriority(PROPERTY),
      hadStyle: el.hasAttribute("style"),
    });
    el.style.setProperty(PROPERTY, "disc", "important");
  }
  if (found.length > 0) restoreTimer = setTimeout(unmaskSecrets, MASK_TIMEOUT_MS);
  return found.length;
};
