// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Actions are dispatched as synthetic events, without moving the real cursor or using the screen.
import type { ActionDone } from "../generated/ActionDone.ts";
import { element } from "./refs.ts";

type Scrolled = ActionDone & { at_top?: boolean; at_bottom?: boolean };

const pointer = (el: Element, type: string, x: number, y: number): boolean => {
  const init = {
    bubbles: true,
    cancelable: true,
    composed: true,
    clientX: x,
    clientY: y,
    button: 0,
    view: window,
  };
  if (type.startsWith("pointer")) {
    return el.dispatchEvent(
      new PointerEvent(type, { ...init, pointerId: 1, pointerType: "mouse", isPrimary: true }),
    );
  }
  return el.dispatchEvent(new MouseEvent(type, init));
};

const KEY_CODES: Record<string, number> = {
  Enter: 13,
  Escape: 27,
  Tab: 9,
  Backspace: 8,
  ArrowUp: 38,
  ArrowDown: 40,
  ArrowLeft: 37,
  ArrowRight: 39,
  " ": 32,
};

export const keyInit = (key: string): KeyboardEventInit & { keyCode: number; which: number } => {
  const code = key.length === 1 ? (/[a-z]/i.test(key) ? "Key" + key.toUpperCase() : "") : key;
  const keyCode = KEY_CODES[key] ?? (key.length === 1 ? key.toUpperCase().charCodeAt(0) : 0);
  return { key, code, keyCode, which: keyCode, bubbles: true, cancelable: true, composed: true };
};

const press = (el: Element, key: string): boolean => {
  const init = keyInit(key);
  const allowed = el.dispatchEvent(new KeyboardEvent("keydown", init));
  if (allowed && key.length === 1) el.dispatchEvent(new KeyboardEvent("keypress", init));
  if (allowed && key === "Enter") el.dispatchEvent(new KeyboardEvent("keypress", init));
  el.dispatchEvent(new KeyboardEvent("keyup", init));
  return allowed;
};

const setValue = (el: HTMLElement, text: string): void => {
  if (el.isContentEditable) {
    el.focus();
    document.execCommand("selectAll", false);
    document.execCommand("insertText", false, text);
    return;
  }
  // Frameworks like React watch the value setter, so use the element type's native setter.
  const proto =
    el instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : el instanceof HTMLSelectElement
        ? HTMLSelectElement.prototype
        : HTMLInputElement.prototype;
  // oxlint-disable-next-line typescript/unbound-method -- called below with the element as receiver
  const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
  if (setter) setter.call(el, text);
  else (el as HTMLInputElement).value = text;
  el.dispatchEvent(
    new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText", data: text }),
  );
  el.dispatchEvent(new Event("change", { bubbles: true }));
};

const submitFrom = (el: Element): string => {
  const form = (el as HTMLInputElement).form || el.closest?.("form");
  if (form) {
    if (form.requestSubmit) form.requestSubmit();
    else form.submit();
    return "submitted the form";
  }
  return "pressed Enter";
};

export const click = (ref: string): ActionDone => {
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
  if (typeof (target as HTMLElement).focus === "function") {
    (target as HTMLElement).focus({ preventScroll: true });
  }
  pointer(target, "pointerup", x, y);
  pointer(target, "mouseup", x, y);
  pointer(target, "click", x, y);
  return { done: `clicked ${ref}` };
};

export const type = (ref: string, text: string, submit: boolean): ActionDone => {
  const el = element(ref);
  el.scrollIntoView({ block: "center", behavior: "instant" });
  if (typeof el.focus === "function") el.focus({ preventScroll: true });
  setValue(el, text);
  if (!submit) return { done: `typed into ${ref}` };
  return { done: press(el, "Enter") ? submitFrom(el) : "pressed Enter (the page handled it)" };
};

export const pressKey = (key: string): ActionDone => {
  const el = document.activeElement || document.body;
  const allowed = press(el, key);
  if (allowed && key === "Enter" && el instanceof HTMLInputElement) {
    return { done: submitFrom(el) };
  }
  return { done: `pressed ${key}` };
};

export const select = (ref: string, value: string): ActionDone => {
  const el = element(ref);
  if (!(el instanceof HTMLSelectElement)) {
    throw new Error(`${ref} is not a select element; click it instead`);
  }
  const option =
    Array.from(el.options).find((o) => o.value === value) ||
    Array.from(el.options).find((o) => o.label.trim() === value.trim());
  if (!option) throw new Error(`no option "${value}" in ${ref}`);
  setValue(el, option.value);
  return { done: `selected "${option.label.trim()}"` };
};

export const scroll = (direction: string, ref: string | null): Scrolled => {
  if (ref) {
    element(ref).scrollIntoView({ block: "center", behavior: "instant" });
    return { done: `scrolled ${ref} into view` };
  }
  const amount = window.innerHeight * 0.8 * (direction === "up" ? -1 : 1);
  window.scrollBy({ top: amount, behavior: "instant" });
  return {
    done: `scrolled ${direction === "up" ? "up" : "down"}`,
    at_top: window.scrollY <= 0,
    at_bottom: window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2,
  };
};
