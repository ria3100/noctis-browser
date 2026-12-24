// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// DOM helpers that see into open shadow roots, and built-in members read through their
// prototypes: a form's controls and a document's named elements shadow members of the same name
// on the instance (`<input name="elements">`, `<form name="activeElement">`), in every world.

const getter = (proto: object, name: string): ((target: object) => unknown) => {
  for (let p: object | null = proto; p; p = Object.getPrototypeOf(p)) {
    const owner = p;
    if (Object.getOwnPropertyDescriptor(owner, name)?.get) {
      return (target) => Reflect.get(owner, name, target);
    }
  }
  throw new Error(`no built-in ${name}`);
};

const formControlsOf = getter(HTMLFormElement.prototype, "elements");
const activeElementOf = getter(Document.prototype, "activeElement");
const bodyOf = getter(Document.prototype, "body");
const tagNameOf = getter(Element.prototype, "tagName");
const innerTextOf = getter(HTMLElement.prototype, "innerText");
const titleOf = getter(HTMLElement.prototype, "title");
const isContentEditableOf = getter(HTMLElement.prototype, "isContentEditable");

export const formControls = (form: HTMLFormElement): Element[] =>
  Array.from(formControlsOf(form) as HTMLFormControlsCollection);
export const documentBody = (): HTMLElement | null => bodyOf(document) as HTMLElement | null;
export const tagName = (el: Element): string => tagNameOf(el) as string;
export const innerText = (el: HTMLElement): string => innerTextOf(el) as string;
export const title = (el: HTMLElement): string => titleOf(el) as string;
export const isContentEditable = (el: HTMLElement): boolean => isContentEditableOf(el) === true;
export const closestTo = (el: Element, selector: string): Element | null =>
  Element.prototype.closest.call(el, selector);
export const matchesSelector = (el: Element, selector: string): boolean =>
  Element.prototype.matches.call(el, selector);
export const descendants = (el: Element, selector: string): Element[] =>
  Array.from(Element.prototype.querySelectorAll.call(el, selector));
export const attribute = (el: Element, name: string): string | null =>
  Element.prototype.getAttribute.call(el, name);

/** The innermost element at a viewport point, descending into open shadow roots. */
export const elementAt = (x: number, y: number): Element | null => {
  let el = Document.prototype.elementFromPoint.call(document, x, y);
  while (el?.shadowRoot) {
    const inner = el.shadowRoot.elementFromPoint(x, y);
    if (!inner || inner === el) break;
    el = inner;
  }
  return el;
};

/** Whether `node` is `root` or inside it, crossing shadow root boundaries. */
export const containsComposed = (root: Node, node: Node | null): boolean => {
  for (let n = node; n; n = n.parentNode ?? (n instanceof ShadowRoot ? n.host : null)) {
    if (n === root) return true;
  }
  return false;
};

/** The focused element, descending into open shadow roots. */
export const activeElement = (): Element | null => {
  let el = activeElementOf(document) as Element | null;
  while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
  return el;
};
