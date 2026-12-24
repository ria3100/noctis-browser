// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Summaries of timeline records and heap snapshots, the text replacement script, and redaction of
// credentials and secret body fields for network reads (and the fetch tool).

import {
  WITHHELD,
  isCredentialHeader,
  isHtml,
  isSecretKey,
  safeHtmlSource,
} from "../shared/secret.ts";

const TOP = 10;
const HEAP_FIELDS = 4;
interface TimelineRecord {
  type?: string;
  startTime?: number;
  endTime?: number;
  data?: Record<string, unknown>;
  children?: TimelineRecord[];
}

const flatten = (records: TimelineRecord[], into: TimelineRecord[] = []): TimelineRecord[] => {
  for (const record of records) {
    into.push(record);
    if (record.children?.length) flatten(record.children, into);
  }
  return into;
};

const duration = (r: TimelineRecord): number =>
  typeof r.startTime === "number" && typeof r.endTime === "number"
    ? Math.max(r.endTime - r.startTime, 0) * 1000
    : 0;

/** Time per record type and the longest records, in milliseconds. */
export const summarizeTimeline = (records: unknown[]) => {
  const all = flatten(records as TimelineRecord[]);
  const types = new Map<string, { count: number; ms: number }>();
  for (const record of all) {
    const type = record.type ?? "Unknown";
    const entry = types.get(type) ?? { count: 0, ms: 0 };
    entry.count += 1;
    entry.ms += duration(record);
    types.set(type, entry);
  }
  const starts = all.map((r) => r.startTime).filter((t): t is number => typeof t === "number");
  const ends = all.map((r) => r.endTime).filter((t): t is number => typeof t === "number");
  const span = starts.length && ends.length ? (Math.max(...ends) - Math.min(...starts)) * 1000 : 0;
  return {
    records: all.length,
    span_ms: Math.round(span),
    by_type: [...types.entries()]
      .map(([type, e]) => ({ type, count: e.count, total_ms: Math.round(e.ms * 10) / 10 }))
      .toSorted((a, b) => b.total_ms - a.total_ms),
    longest: all
      .toSorted((a, b) => duration(b) - duration(a))
      .slice(0, TOP)
      .map((r) => ({
        type: r.type,
        ms: Math.round(duration(r) * 10) / 10,
        data: JSON.stringify(r.data ?? {}).slice(0, 200),
      })),
  };
};

/** Object count and size per class; `className` limits it to classes containing that text. */
export const summarizeHeap = (snapshot: string, className: string | null) => {
  const json = JSON.parse(snapshot) as { nodes: number[]; nodeClassNames: string[] };
  const classes = new Map<string, { count: number; size: number }>();
  let total = 0;
  for (let i = 0; i + HEAP_FIELDS <= json.nodes.length; i += HEAP_FIELDS) {
    const size = json.nodes[i + 1] ?? 0;
    const name = json.nodeClassNames[json.nodes[i + 2] ?? 0] ?? "?";
    total += size;
    const entry = classes.get(name) ?? { count: 0, size: 0 };
    entry.count += 1;
    entry.size += size;
    classes.set(name, entry);
  }
  const filter = className?.toLowerCase();
  const list = [...classes.entries()]
    .filter(([name]) => !filter || name.toLowerCase().includes(filter))
    .map(([name, e]) => ({ class: name, count: e.count, bytes: e.size }))
    .toSorted((a, b) => b.bytes - a.bytes);
  return {
    objects: json.nodes.length / HEAP_FIELDS,
    total_bytes: total,
    classes: list.slice(0, filter ? 50 : 30),
  };
};

/** Replaces text in the page now and as it changes. Patterns are text or /regex/flags. */
export const replaceText = (list: [string, string][]): void => {
  const rules = list.map(([pattern, replacement]) => {
    const regex = /^\/(.+)\/([a-z]*)$/.exec(pattern);
    const flags = regex ? (regex[2]?.includes("g") ? regex[2] : `${regex[2] ?? ""}g`) : "g";
    const source = regex ? (regex[1] ?? "") : pattern.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return { regex: new RegExp(source, flags), replacement };
  });
  const apply = (node: Node) => {
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
      const parent = text.parentElement?.tagName;
      if (parent === "SCRIPT" || parent === "STYLE") continue;
      let value = text.nodeValue ?? "";
      for (const rule of rules) value = value.replace(rule.regex, rule.replacement);
      if (value !== text.nodeValue) text.nodeValue = value;
    }
  };
  const start = () => {
    apply(document.documentElement);
    new MutationObserver((changes) => {
      for (const change of changes) {
        if (change.type === "characterData") apply(change.target.parentNode ?? change.target);
        for (const added of change.addedNodes) apply(added);
      }
    }).observe(document.documentElement, { subtree: true, childList: true, characterData: true });
  };
  if (document.documentElement) start();
  else document.addEventListener("DOMContentLoaded", start, { once: true });
};

/** replaceText as a script to run in the page. */
export const textReplaceScript = (pairs: [string, string][]): string =>
  `(${replaceText.toString()})(${JSON.stringify(pairs)});`;

// Screenshot records carry whole images; leave them out at every depth.
export const withoutScreenshots = (records: unknown[]): unknown[] =>
  records
    .filter((r) => (r as { type?: unknown }).type !== "Screenshot")
    .map((r) => {
      const children = (r as { children?: unknown }).children;
      return Array.isArray(children)
        ? { ...(r as object), children: withoutScreenshots(children) }
        : r;
    });

export const redactHeaders = (
  headers: Record<string, string> | undefined,
): Record<string, string> | undefined =>
  headers &&
  Object.fromEntries(
    Object.entries(headers).map(([name, value]) => [
      name,
      isCredentialHeader(name) ? WITHHELD : value,
    ]),
  );

/** A header's value by case-insensitive name. */
export const headerValue = (headers: Record<string, string> | undefined, name: string): string =>
  Object.entries(headers ?? {}).find(([key]) => key.toLowerCase() === name)?.[1] ?? "";

/** The value with everything under a secret key withheld, or the same value if nothing is. */
const redactValue = (value: unknown): unknown => {
  if (Array.isArray(value)) {
    const items = value.map(redactValue);
    return items.some((item, index) => item !== value[index]) ? items : value;
  }
  if (value && typeof value === "object") {
    let changed = false;
    const entries = Object.entries(value).map(([key, inner]) => {
      const redacted =
        isSecretKey(key) && inner !== null && inner !== "" ? WITHHELD : redactValue(inner);
      if (redacted !== inner) changed = true;
      return [key, redacted];
    });
    return changed ? Object.fromEntries(entries) : value;
  }
  return value;
};

// Prefixes that keep a JSON response from running as a script.
const JSON_GUARD = /^\s*(\)\]\}'?,?|while\s*\(\s*1\s*\)\s*;|for\s*\(\s*;\s*;\s*\)\s*;)\s*/;
const FORM_BODY = /^[^=&\s]+=[^&]*(&[^=&\s]+=[^&]*)*$/;
// A secret-like name used as a key in text that could not be parsed.
const SECRET_MENTION =
  /(pass(word|wd|phrase|code)?|pwd|secret|token|api.?key|session.?id|csrf|xsrf|credential|cvc|cvv|card.?number|otp)["'\]]?\s*[:=]/i;
// Code and style sheets: their text names variables, not submitted values.
const CODE_TYPE = /javascript|ecmascript|css|wasm/i;

const unparsed = (body: string, type: string): string =>
  !CODE_TYPE.test(type) && SECRET_MENTION.test(body)
    ? `${WITHHELD} the body could not be parsed and names secret-like fields`
    : body;

const redactJson = (body: string): string | null => {
  const guard = JSON_GUARD.exec(body)?.[0] ?? "";
  const rest = body.slice(guard.length).trim();
  if (!rest.startsWith("{") && !rest.startsWith("[")) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(rest);
  } catch {
    return null;
  }
  const redacted = redactValue(parsed);
  return redacted === parsed ? body : guard + JSON.stringify(redacted);
};

const redactForm = (body: string): string => {
  const params = new URLSearchParams(body.trim());
  let changed = false;
  for (const key of new Set(params.keys())) {
    if (isSecretKey(key)) {
      params.set(key, WITHHELD);
      changed = true;
    }
  }
  return changed ? params.toString() : body;
};

// Parts of a multipart body; a part's name comes from its Content-Disposition.
const redactMultipart = (body: string, boundary: string): string | null => {
  const delimiter = `--${boundary}`;
  if (!body.includes(delimiter)) return null;
  const parts = body.split(delimiter);
  let changed = false;
  const redacted = parts.map((part, index) => {
    if (index === 0 || part.startsWith("--")) return part;
    const split = part.search(/\r?\n\r?\n/);
    if (split < 0) return part;
    const head = part.slice(0, split);
    const separator = /\r?\n\r?\n/.exec(part.slice(split))?.[0] ?? "\n\n";
    const content = part.slice(split + separator.length);
    const name = /\bname="([^"]*)"/i.exec(head)?.[1] ?? "";
    const type = /^content-type:\s*(.+)$/im.exec(head)?.[1] ?? "";
    const ending = /\r?\n$/.exec(content)?.[0] ?? "";
    const value = content.slice(0, content.length - ending.length);
    const next = isSecretKey(name) && value !== "" ? WITHHELD : redactBody(value, type);
    if (next === value) return part;
    changed = true;
    return head + separator + next + ending;
  });
  return changed ? redacted.join(delimiter) : body;
};

/**
 * A request or response body with secret values withheld: secret fields of JSON, form and
 * multipart bodies, and secret input values in HTML. A body with nothing to withhold comes back
 * unchanged, as does a body that cannot be parsed unless it names secret-like fields.
 */
export const redactBody = (body: string, contentType = ""): string => {
  const type = contentType.toLowerCase();
  const boundary =
    /boundary="?([^";]+)"?/i.exec(contentType)?.[1] ??
    /^--([^\r\n]{1,200})\r?\n[Cc]ontent-[Dd]isposition/.exec(body)?.[1] ??
    null;
  if (boundary) {
    const multipart = redactMultipart(body, boundary);
    if (multipart !== null) return multipart;
  }
  if (isHtml(body, type)) return safeHtmlSource(body);
  const json = redactJson(body);
  if (json !== null) return json;
  if (/x-www-form-urlencoded/.test(type) || FORM_BODY.test(body.trim())) return redactForm(body);
  return unparsed(body, type);
};

interface HarHeader {
  name: string;
  value: string;
}
interface HarMessage {
  headers?: HarHeader[];
  cookies?: unknown[];
  postData?: { text?: string; mimeType?: string; params?: { name: string; value?: string }[] };
  content?: { text?: string; mimeType?: string; encoding?: string };
}

const redactHarMessage = (message: HarMessage | undefined): void => {
  if (!message) return;
  for (const header of message.headers ?? []) {
    if (isCredentialHeader(header.name)) header.value = WITHHELD;
  }
  if (message.cookies) message.cookies = [];
  const post = message.postData;
  if (post?.text) post.text = redactBody(post.text, post.mimeType);
  for (const param of post?.params ?? []) {
    if (isSecretKey(param.name)) param.value = WITHHELD;
  }
  const content = message.content;
  if (content?.text && content.encoding !== "base64") {
    content.text = redactBody(content.text, content.mimeType);
  }
};

// Withholds credential headers and cookies in a HAR archive, in place.
export const redactHar = <T>(archive: T): T => {
  const entries = (archive as { log?: { entries?: unknown[] } }).log?.entries ?? [];
  for (const entry of entries as { request?: HarMessage; response?: HarMessage }[]) {
    redactHarMessage(entry.request);
    redactHarMessage(entry.response);
  }
  return archive;
};
