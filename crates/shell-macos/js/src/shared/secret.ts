// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Fields whose values are never returned to the agent (passwords, card number/CVC/expiry,
// one-time codes), identified by autocomplete and by name/id.
const SECRET_AUTOCOMPLETE = new Set([
  "current-password",
  "new-password",
  "one-time-code",
  "cc-number",
  "cc-csc",
  "cc-exp",
  "cc-exp-month",
  "cc-exp-year",
]);
const SECRET_NAME =
  /card.?num|cc.?num|cvc|cvv|csc|security.?code|otp|one.?time|totp|passcode|verification.?code/i;

export const isSecretField = (el: Element): el is HTMLInputElement => {
  if (!(el instanceof HTMLInputElement)) return false;
  if (el.type === "password") return true;
  const tokens = (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/);
  return tokens.some((t) => SECRET_AUTOCOMPLETE.has(t)) || SECRET_NAME.test(`${el.name} ${el.id}`);
};

/** outerHTML with the value attribute of secret fields replaced. */
export const safeOuterHTML = (el: Element): string => {
  const inputs = (root: Element): HTMLInputElement[] =>
    root instanceof HTMLInputElement ? [root] : Array.from(root.querySelectorAll("input"));
  const original = inputs(el);
  if (!original.some((i) => isSecretField(i) && i.hasAttribute("value"))) return el.outerHTML;
  const copy = el.cloneNode(true) as Element;
  const copied = inputs(copy);
  original.forEach((input, index) => {
    if (isSecretField(input)) copied[index]?.setAttribute("value", "(hidden)");
  });
  return copy.outerHTML;
};
