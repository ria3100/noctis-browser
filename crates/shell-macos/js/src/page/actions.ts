// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Synthetic-event actions, used where the app cannot send native events, and the points and
// focus the app needs to send them.
import type { ActionDone } from "../generated/ActionDone.ts";
import type { DragPoints } from "../generated/DragPoints.ts";
import type { PagePoint } from "../generated/PagePoint.ts";
import type { UnderPointer } from "../generated/UnderPointer.ts";
import { activeElement, containsComposed, elementAt } from "./dom.ts";
import { element, remember } from "./refs.ts";

type Scrolled = ActionDone & { at_top?: boolean; at_bottom?: boolean };

interface Modifiers {
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

export const parseModifiers = (text: string): Modifiers => {
  const keys = new Set(
    text
      .toLowerCase()
      .split("+")
      .map((k) => k.trim())
      .filter(Boolean),
  );
  for (const key of keys) {
    if (!["cmd", "meta", "command", "ctrl", "control", "alt", "option", "shift"].includes(key)) {
      throw new Error(`unknown modifier ${key}; use cmd, ctrl, alt or shift`);
    }
  }
  return {
    metaKey: keys.has("cmd") || keys.has("meta") || keys.has("command"),
    ctrlKey: keys.has("ctrl") || keys.has("control"),
    altKey: keys.has("alt") || keys.has("option"),
    shiftKey: keys.has("shift"),
  };
};

const NO_MODIFIERS = parseModifiers("");

interface PointerOptions {
  button?: number;
  /** Bit mask of pressed buttons. */
  buttons?: number;
  detail?: number;
  modifiers?: Modifiers;
  related?: Element | null;
}

const pointer = (
  el: Element,
  type: string,
  x: number,
  y: number,
  options: PointerOptions = {},
): boolean => {
  const init = {
    bubbles: !type.endsWith("enter") && !type.endsWith("leave"),
    cancelable: true,
    composed: true,
    clientX: x,
    clientY: y,
    screenX: x + window.screenX,
    screenY: y + window.screenY,
    button: options.button ?? 0,
    buttons: options.buttons ?? 0,
    detail: options.detail ?? 0,
    relatedTarget: options.related ?? null,
    view: window,
    ...(options.modifiers ?? NO_MODIFIERS),
  };
  if (type.startsWith("pointer")) {
    return el.dispatchEvent(
      new PointerEvent(type, { ...init, pointerId: 1, pointerType: "mouse", isPrimary: true }),
    );
  }
  return el.dispatchEvent(new MouseEvent(type, init));
};

/** The element under a ref or point, and the point to use. */
export const resolvePoint = (
  ref: string | null,
  x: number | null,
  y: number | null,
): { el: Element; x: number; y: number; label: string } => {
  if (ref) {
    const el = element(ref);
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    // The topmost element at the point, as a real click on e.g. label text would hit.
    const top = elementAt(cx, cy);
    return { el: top && containsComposed(el, top) ? top : el, x: cx, y: cy, label: ref };
  }
  if (x === null || y === null) throw new Error("give ref, or both x and y");
  const el = elementAt(x, y);
  if (!el) throw new Error(`nothing at (${x}, ${y}); the point must be inside the viewport`);
  return { el, x, y, label: `(${Math.round(x)}, ${Math.round(y)})` };
};

/** Input types whose native click opens a picker or panel on screen. */
const PICKER_INPUTS = new Set(["file", "color", "date", "datetime-local", "month", "week", "time"]);

const opensPicker = (el: Element): boolean => {
  const control = el instanceof HTMLLabelElement ? el.control : el;
  return (
    el.closest("select, option") !== null ||
    control instanceof HTMLSelectElement ||
    (control instanceof HTMLInputElement && PICKER_INPUTS.has(control.type))
  );
};

const inViewport = (x: number, y: number): boolean =>
  x >= 0 && y >= 0 && x < window.innerWidth && y < window.innerHeight;

/** Whether a native event at the point reaches `el` (not an overlay or another element). */
const reaches = (el: Element, x: number, y: number): boolean => {
  if (!inViewport(x, y)) return false;
  const top = elementAt(x, y);
  return top !== null && (containsComposed(el, top) || containsComposed(top, el));
};

let trustedMoves = 0;
if (typeof window !== "undefined") {
  window.addEventListener(
    "mousemove",
    (e) => {
      if (e.isTrusted) trustedMoves++;
    },
    { capture: true, passive: true },
  );
}

const pagePoint = (at: { el: Element; x: number; y: number; label: string }): PagePoint => ({
  x: at.x,
  y: at.y,
  label: at.label,
  viewport: window.innerWidth,
  native: !opensPicker(at.el) && reaches(at.el, at.x, at.y),
  target: remember(at.el),
  moves: trustedMoves,
});

export const point = (ref: string | null, x: number | null, y: number | null): PagePoint =>
  pagePoint(resolvePoint(ref, x, y));

/** The deepest element in the hover state, in shadow roots too. */
const deepestHovered = (): Element | null => {
  let root: Document | ShadowRoot = document;
  let found: Element | null = null;
  for (;;) {
    const hovered: NodeListOf<Element> = root.querySelectorAll(":hover");
    const last: Element | undefined = hovered[hovered.length - 1];
    if (!last) return found;
    found = last;
    if (!last.shadowRoot) return found;
    root = last.shadowRoot;
  }
};

/**
 * Whether the pointer is over `container` (or the ref's element) or something inside it: the
 * element the page hovered for a real move that arrived since `moves`, or else the topmost
 * element at the point. Nothing is scrolled or measured again.
 */
export const underPointer = (
  ref: string | null,
  container: string | null,
  x: number,
  y: number,
  moves: number,
): UnderPointer => {
  const name = container ?? ref;
  if (!name) throw new Error("give ref or container");
  const moved = trustedMoves !== moves;
  const hit = moved ? deepestHovered() : elementAt(x, y);
  return { moved, same: hit !== null && containsComposed(element(name), hit) };
};

const html5Source = (el: Element): boolean => {
  const source = el.closest('[draggable="true"]') ?? el;
  return (
    (source as HTMLElement).draggable ||
    source instanceof HTMLImageElement ||
    (source instanceof HTMLAnchorElement && source.href !== "")
  );
};

export const dragPoints = (
  ref: string | null,
  x: number | null,
  y: number | null,
  toRef: string | null,
  toX: number | null,
  toY: number | null,
): DragPoints => {
  let from = resolvePoint(ref, x, y);
  const to = resolvePoint(toRef, toX, toY);
  if (ref) {
    // Resolving the end may have scrolled; measure the start again.
    const rect = element(ref).getBoundingClientRect();
    from = { ...from, x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
  }
  const start = pagePoint(from);
  // HTML drag and drop would start a drag session that follows the real pointer.
  return { from: { ...start, native: start.native && !html5Source(from.el) }, to: pagePoint(to) };
};

let hovered: Element | null = null;

/** Moves the pointer onto `el`, sending leave events to the previous element. */
const moveTo = (el: Element, x: number, y: number, options: PointerOptions = {}): void => {
  if (hovered !== el) {
    const previous = hovered?.isConnected ? hovered : null;
    if (previous) {
      pointer(previous, "pointerout", x, y, { ...options, related: el });
      pointer(previous, "mouseout", x, y, { ...options, related: el });
      for (let node: Element | null = previous; node && !node.contains(el);) {
        pointer(node, "pointerleave", x, y, { ...options, related: el });
        pointer(node, "mouseleave", x, y, { ...options, related: el });
        node = node.parentElement;
      }
    }
    pointer(el, "pointerover", x, y, { ...options, related: previous });
    pointer(el, "mouseover", x, y, { ...options, related: previous });
    const entered: Element[] = [];
    for (let node: Element | null = el; node && !node.contains(previous);) {
      entered.unshift(node);
      node = node.parentElement;
    }
    for (const node of entered) {
      pointer(node, "pointerenter", x, y, { ...options, related: previous });
      pointer(node, "mouseenter", x, y, { ...options, related: previous });
    }
    hovered = el;
  }
  pointer(el, "pointermove", x, y, options);
  pointer(el, "mousemove", x, y, options);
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

const press = (el: Element, key: string, modifiers: Modifiers = NO_MODIFIERS): boolean => {
  const init = { ...keyInit(key), ...modifiers };
  const allowed = el.dispatchEvent(new KeyboardEvent("keydown", init));
  const plain = !modifiers.metaKey && !modifiers.ctrlKey;
  if (allowed && plain && key.length === 1) el.dispatchEvent(new KeyboardEvent("keypress", init));
  if (allowed && plain && key === "Enter") el.dispatchEvent(new KeyboardEvent("keypress", init));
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

const BUTTONS: Record<string, number> = { left: 0, middle: 1, right: 2 };

export const click = (
  ref: string | null,
  x: number | null,
  y: number | null,
  buttonName: string,
  count: number,
  modifierText: string,
): ActionDone => {
  const button = BUTTONS[buttonName || "left"];
  if (button === undefined)
    throw new Error(`unknown button ${buttonName}; use left, right or middle`);
  const modifiers = parseModifiers(modifierText);
  const clicks = Math.min(Math.max(Math.round(count) || 1, 1), 3);
  const at = resolvePoint(ref, x, y);
  const { el } = at;
  moveTo(el, at.x, at.y, { modifiers });
  const pressed = 1 << [0, 2, 1][button]!;
  for (let detail = 1; detail <= clicks; detail++) {
    const down = { button, buttons: pressed, detail, modifiers };
    const up = { button, buttons: 0, detail, modifiers };
    pointer(el, "pointerdown", at.x, at.y, down);
    pointer(el, "mousedown", at.x, at.y, down);
    if (detail === 1 && button === 0 && typeof (el as HTMLElement).focus === "function") {
      (el as HTMLElement).focus({ preventScroll: true });
    }
    pointer(el, "pointerup", at.x, at.y, up);
    pointer(el, "mouseup", at.x, at.y, up);
    if (button === 0) pointer(el, "click", at.x, at.y, up);
    else if (button === 1) pointer(el, "auxclick", at.x, at.y, up);
    if (button === 0 && detail === 2) pointer(el, "dblclick", at.x, at.y, up);
  }
  if (button === 2) pointer(el, "contextmenu", at.x, at.y, { button, detail: 1, modifiers });
  if (button === 0 && clicks === 3) {
    const selection = window.getSelection();
    selection?.selectAllChildren(el.closest("p, li, td, th, div") ?? el);
  }
  const kind = clicks === 2 ? "double-clicked" : clicks === 3 ? "triple-clicked" : "clicked";
  const which = button === 2 ? "right-" : button === 1 ? "middle-" : "";
  return { done: `${which}${kind} ${at.label}` };
};

export const hover = (ref: string | null, x: number | null, y: number | null): ActionDone => {
  const at = resolvePoint(ref, x, y);
  moveTo(at.el, at.x, at.y);
  return { done: `moved the pointer over ${at.label}` };
};

const DRAG_STEPS = 8;

export const drag = (
  ref: string | null,
  x: number | null,
  y: number | null,
  toRef: string | null,
  toX: number | null,
  toY: number | null,
  modifierText: string,
): ActionDone => {
  const modifiers = parseModifiers(modifierText);
  const from = resolvePoint(ref, x, y);
  // Resolve the end after scrolling to the start, so its point is in the same viewport.
  const to = resolvePoint(toRef, toX, toY);
  const source = from.el.closest('[draggable="true"]') ?? from.el;
  const html5 = html5Source(from.el);
  moveTo(from.el, from.x, from.y, { modifiers });
  const down = { button: 0, buttons: 1, detail: 1, modifiers };
  pointer(from.el, "pointerdown", from.x, from.y, down);
  pointer(from.el, "mousedown", from.x, from.y, down);
  if (html5) {
    const data = new DataTransfer();
    const dragEvent = (el: Element, type: string, px: number, py: number) =>
      el.dispatchEvent(
        new DragEvent(type, {
          bubbles: true,
          cancelable: true,
          composed: true,
          clientX: px,
          clientY: py,
          dataTransfer: data,
          ...modifiers,
        }),
      );
    if (!dragEvent(source, "dragstart", from.x, from.y)) {
      pointer(from.el, "mouseup", from.x, from.y, { modifiers });
      return { done: "the page cancelled the drag" };
    }
    let over: Element | null = null;
    for (let i = 1; i <= DRAG_STEPS; i++) {
      const px = from.x + ((to.x - from.x) * i) / DRAG_STEPS;
      const py = from.y + ((to.y - from.y) * i) / DRAG_STEPS;
      const el = elementAt(px, py) ?? to.el;
      dragEvent(source, "drag", px, py);
      if (el !== over) {
        if (over) dragEvent(over, "dragleave", px, py);
        dragEvent(el, "dragenter", px, py);
        over = el;
      }
      dragEvent(el, "dragover", px, py);
    }
    const dropped = !dragEvent(to.el, "drop", to.x, to.y);
    dragEvent(source, "dragend", to.x, to.y);
    return {
      done: `dragged ${from.label} to ${to.label}${dropped ? "" : " (the page did not accept the drop)"}`,
    };
  }
  for (let i = 1; i <= DRAG_STEPS; i++) {
    const px = from.x + ((to.x - from.x) * i) / DRAG_STEPS;
    const py = from.y + ((to.y - from.y) * i) / DRAG_STEPS;
    const el = elementAt(px, py) ?? to.el;
    moveTo(el, px, py, { buttons: 1, modifiers });
  }
  const up = { button: 0, buttons: 0, detail: 1, modifiers };
  pointer(to.el, "pointerup", to.x, to.y, up);
  pointer(to.el, "mouseup", to.x, to.y, up);
  return { done: `dragged ${from.label} to ${to.label}` };
};

const NON_TEXT_INPUTS = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "hidden",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

const acceptsText = (el: HTMLElement): boolean =>
  el.isContentEditable ||
  el instanceof HTMLTextAreaElement ||
  (el instanceof HTMLInputElement && !NON_TEXT_INPUTS.has(el.type));

const describeElement = (el: HTMLElement): string => {
  const kind = el instanceof HTMLInputElement ? `input type="${el.type}"` : el.localName;
  const label = (el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 40);
  const article = /^[aeiou]/.test(kind) ? "an" : "a";
  return label ? `${article} ${kind} ("${label}")` : `${article} ${kind}`;
};

const textField = (ref: string): HTMLElement => {
  const el = element(ref);
  if (!acceptsText(el)) {
    const hint =
      el instanceof HTMLInputElement && el.type === "file"
        ? "use upload_file or upload_image"
        : el instanceof HTMLSelectElement
          ? "use select_option"
          : "take a new page_snapshot and use the ref of a text field";
    throw new Error(`${ref} is ${describeElement(el)}, not a text field; ${hint}`);
  }
  return el;
};

/** Focuses a text field for native typing; whether focus is in it. */
export const focusText = (ref: string): boolean => {
  const el = textField(ref);
  el.scrollIntoView({ block: "center", behavior: "instant" });
  el.focus({ preventScroll: true });
  return containsComposed(el, activeElement());
};

/** Whether focus is still in the field and not in a frame inside it. */
export const focused = (ref: string): boolean => {
  const el = element(ref);
  const active = activeElement();
  return (
    document.hasFocus() &&
    containsComposed(el, active) &&
    !["iframe", "frame"].includes(active?.localName ?? "")
  );
};

const normalize = (text: string): string => text.replace(/\s+/g, " ").trim();

/** Whether the field holds exactly `text` (contenteditable: ignoring whitespace differences). */
export const typed = (ref: string, text: string): boolean => {
  const el = element(ref);
  if (el.isContentEditable) return normalize(el.innerText) === normalize(text);
  return (el as HTMLInputElement).value === text;
};

export const type = (ref: string, text: string, submit: boolean): ActionDone => {
  const el = textField(ref);
  el.scrollIntoView({ block: "center", behavior: "instant" });
  if (typeof el.focus === "function") el.focus({ preventScroll: true });
  setValue(el, text);
  if (!submit) return { done: `typed into ${ref}` };
  return { done: press(el, "Enter") ? submitFrom(el) : "pressed Enter (the page handled it)" };
};

export const pressKey = (key: string, modifierText: string): ActionDone => {
  const modifiers = parseModifiers(modifierText);
  const el = activeElement() || document.body;
  const allowed = press(el, key, modifiers);
  if (allowed && key === "Enter" && el instanceof HTMLInputElement && !modifierText.trim()) {
    return { done: submitFrom(el) };
  }
  const held = modifierText ? `${modifierText}+` : "";
  return { done: `pressed ${held}${key}` };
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
