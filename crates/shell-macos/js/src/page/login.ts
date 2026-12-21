// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

const USER_TYPES = new Set(["text", "email", "tel", ""]);

const visible = (el: HTMLElement): boolean => {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
};

const usable = (el: HTMLInputElement): boolean => !el.disabled && !el.readOnly && visible(el);

const passwordField = (): HTMLInputElement | undefined => {
  const focused = document.activeElement;
  if (focused instanceof HTMLInputElement && focused.type === "password" && usable(focused)) {
    return focused;
  }
  return [...document.querySelectorAll<HTMLInputElement>("input[type=password]")].find(usable);
};

/** The field marked as the user name, otherwise the last text-like field before the password. */
const userField = (password: HTMLInputElement): HTMLInputElement | undefined => {
  const scope = password.form ?? document;
  const inputs = [...scope.querySelectorAll<HTMLInputElement>("input")].filter(
    (el) => USER_TYPES.has(el.getAttribute("type") ?? "") && usable(el),
  );
  const marked = inputs.find((el) => /\b(username|email)\b/.test(el.autocomplete));
  if (marked) return marked;
  const before = inputs.filter(
    (el) => el.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING,
  );
  return before.at(-1);
};

/** Sets the value the way typing does, so frameworks that track the value see the change. */
const setValue = (el: HTMLInputElement, value: string): void => {
  // oxlint-disable-next-line typescript/unbound-method -- called below with the element as receiver
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  el.focus();
  if (setter) setter.call(el, value);
  else el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertReplacementText" }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
};

export const fillLogin = (userName: string, password: string): boolean => {
  const passwordInput = passwordField();
  if (!passwordInput) return false;
  const userInput = userName ? userField(passwordInput) : undefined;
  if (userInput) setValue(userInput, userName);
  setValue(passwordInput, password);
  return true;
};
