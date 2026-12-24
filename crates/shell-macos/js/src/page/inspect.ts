// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Web Inspector-like reads: HTML, element search and details, and resource timing.
import { checkSelector, isSecretField, safeOuterHTML } from "../shared/secret.ts";
import { clean } from "../shared/text.ts";
import { visible } from "./outline.ts";
import { remember, target } from "./refs.ts";

interface Slice {
  length: number;
  offset: number;
  content: string;
  next_offset?: number;
}

const slice = (text: string, offset: number, max: number): Slice => {
  const start = Math.max(0, offset | 0);
  const part = text.slice(start, start + max);
  const result: Slice = { length: text.length, offset: start, content: part };
  if (start + part.length < text.length) result.next_offset = start + part.length;
  return result;
};

const doctype = (): string => {
  const d = document.doctype;
  if (!d) return "";
  const pub = d.publicId ? ` PUBLIC "${d.publicId}"` : "";
  const sys = d.systemId ? ` "${d.systemId}"` : "";
  return `<!DOCTYPE ${d.name}${pub}${sys}>\n`;
};

export const html = (ref: string | null, selector: string | null, offset: number, max: number) => {
  const el = target(ref, selector);
  const text = el ? safeOuterHTML(el) : doctype() + safeOuterHTML(document.documentElement);
  return { url: location.href, ...slice(text, offset, max) };
};

const cssPath = (el: Element): string => {
  const parts: string[] = [];
  for (
    let node: Element | null = el;
    node && node.nodeType === 1 && parts.length < 8;
    node = node.parentElement
  ) {
    let part = node.tagName.toLowerCase();
    if (node.id) {
      parts.unshift(`${part}#${CSS.escape(node.id)}`);
      break;
    }
    const parent = node.parentElement;
    if (parent) {
      const tagName = node.tagName;
      const same = Array.from(parent.children).filter((c) => c.tagName === tagName);
      if (same.length > 1) part += `:nth-of-type(${same.indexOf(node) + 1})`;
    }
    parts.unshift(part);
  }
  return parts.join(" > ");
};

/** A selector matching only `el`, from the document root; null inside a shadow root. */
const rootPath = (el: Element): string | null => {
  if (el.getRootNode() !== document) return null;
  const parts: string[] = [];
  for (let node: Element | null = el; node; node = node.parentElement) {
    const parent = node.parentElement;
    if (!parent) {
      parts.unshift(":root");
      break;
    }
    parts.unshift(`:nth-child(${Array.prototype.indexOf.call(parent.children, node) + 1})`);
  }
  return parts.join(" > ");
};

const label = (el: Element): string => {
  const id = el.id ? `#${el.id}` : "";
  const classes = Array.from(el.classList)
    .slice(0, 3)
    .map((c) => `.${c}`)
    .join("");
  return clean(`${el.tagName.toLowerCase()}${id}${classes}`, 80);
};

const ancestors = (el: Element): string[] => {
  const list: string[] = [];
  for (let node = el.parentElement; node; node = node.parentElement) list.push(label(node));
  return list;
};

const secret = (el: Element, name: string): boolean => name === "value" && isSecretField(el);

const KEY_ATTRIBUTES = [
  "id",
  "class",
  "name",
  "type",
  "href",
  "src",
  "action",
  "method",
  "role",
  "aria-label",
  "placeholder",
  "value",
];

const brief = (el: Element) => {
  const attributes: Record<string, string> = {};
  for (const name of KEY_ATTRIBUTES) {
    const own = (el as HTMLInputElement).value;
    const value =
      name === "value" && "value" in el && typeof own === "string" ? own : el.getAttribute(name);
    if (value) attributes[name] = secret(el, name) ? "(hidden)" : clean(value, 120);
  }
  return {
    ref: remember(el),
    tag: el.tagName.toLowerCase(),
    attributes,
    text: clean((el as HTMLElement).innerText || el.textContent, 100),
    visible: visible(el),
  };
};

export const find = (selector: string, limit: number) => {
  checkSelector(selector);
  const all = document.querySelectorAll(selector);
  const max = Math.min(Math.max(1, limit | 0 || 50), 200);
  return { total: all.length, matches: Array.from(all).slice(0, max).map(brief) };
};

const STYLES = [
  "display",
  "position",
  "visibility",
  "opacity",
  "z-index",
  "width",
  "height",
  "margin",
  "padding",
  "color",
  "background-color",
  "font-family",
  "font-size",
  "font-weight",
  "line-height",
  "overflow",
  "pointer-events",
  "cursor",
];

export const inspect = (ref: string | null, selector: string | null, extra: string[]) => {
  const el = target(ref, selector);
  if (!el) throw new Error("give ref or selector");
  const attributes: Record<string, string> = {};
  for (const a of el.attributes) {
    attributes[a.name] = secret(el, a.name) ? "(hidden)" : clean(a.value, 300);
  }
  const rect = el.getBoundingClientRect();
  const computed = getComputedStyle(el);
  const styles: Record<string, string> = {};
  for (const name of STYLES.concat(extra)) styles[name] = computed.getPropertyValue(name);
  const outer = safeOuterHTML(el);
  return {
    ref: remember(el),
    tag: el.tagName.toLowerCase(),
    path: cssPath(el),
    attributes,
    box: {
      x: Math.round(rect.x + scrollX),
      y: Math.round(rect.y + scrollY),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
      in_viewport: rect.bottom > 0 && rect.top < innerHeight,
    },
    styles,
    children: el.children.length,
    text: clean(el.innerText || el.textContent, 300),
    outer_html: outer.length > 2000 ? outer.slice(0, 2000) + "…" : outer,
    // For the matched styles, which Rust reads through the inspector and removes from the result.
    __style: {
      path: rootPath(el),
      ancestors: ancestors(el),
      hide_value_rules: Array.from(document.querySelectorAll("input[value]")).some(isSecretField),
    },
  };
};

interface RequestEntry {
  url: string;
  type: string;
  start_ms: number;
  duration_ms: number;
  transfer_bytes?: number;
  body_bytes?: number;
  status?: number;
  protocol?: string;
  cached?: boolean;
}

export const network = (filter: string | null, kind: string | null, limit: number) => {
  const entries = [
    ...performance.getEntriesByType("navigation"),
    ...performance.getEntriesByType("resource"),
  ] as PerformanceResourceTiming[];
  let list = entries.map((e) => {
    const item: RequestEntry = {
      url: e.name,
      type: e.initiatorType || e.entryType,
      start_ms: Math.round(e.startTime),
      duration_ms: Math.round(e.duration),
    };
    if (e.transferSize) item.transfer_bytes = e.transferSize;
    if (e.decodedBodySize) item.body_bytes = e.decodedBodySize;
    if (e.responseStatus) item.status = e.responseStatus;
    if (e.nextHopProtocol) item.protocol = e.nextHopProtocol;
    if (e.transferSize === 0 && e.decodedBodySize > 0) item.cached = true;
    return item;
  });
  if (filter) list = list.filter((i) => i.url.includes(filter));
  if (kind) list = list.filter((i) => i.type === kind);
  const max = Math.min(Math.max(1, limit | 0 || 100), 500);
  return { url: location.href, total: list.length, requests: list.slice(-max) };
};

const round = (n: number | undefined): number | undefined =>
  typeof n === "number" && n > 0 ? Math.round(n) : undefined;

/** Load and paint timings of the page, in milliseconds from navigation start. */
export const metrics = () => {
  const [nav] = performance.getEntriesByType("navigation") as PerformanceNavigationTiming[];
  const paint = Object.fromEntries(
    performance.getEntriesByType("paint").map((e) => [e.name, Math.round(e.startTime)]),
  );
  const lcp = performance.getEntriesByType("largest-contentful-paint").at(-1);
  const resources = performance.getEntriesByType("resource") as PerformanceResourceTiming[];
  return {
    url: location.href,
    navigation: nav
      ? {
          type: nav.type,
          dns: round(nav.domainLookupEnd - nav.domainLookupStart),
          connect: round(nav.connectEnd - nav.connectStart),
          time_to_first_byte: round(nav.responseStart),
          response: round(nav.responseEnd - nav.responseStart),
          dom_interactive: round(nav.domInteractive),
          dom_content_loaded: round(nav.domContentLoadedEventEnd),
          load: round(nav.loadEventEnd),
          transfer_bytes: nav.transferSize || undefined,
        }
      : undefined,
    first_paint: paint["first-paint"],
    first_contentful_paint: paint["first-contentful-paint"],
    largest_contentful_paint: lcp ? Math.round(lcp.startTime) : undefined,
    resources: resources.length,
    resource_transfer_bytes: resources.reduce((sum, r) => sum + (r.transferSize || 0), 0),
    dom_nodes: document.getElementsByTagName("*").length,
  };
};
