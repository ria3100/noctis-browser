// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Summaries of timeline records and heap snapshots, the text replacement script, and redaction of
// credentials and secret body fields for network reads.

const TOP = 10;
const HEAP_FIELDS = 4;
// Headers carrying credentials; network reads are not confirmed, so their values are withheld.
const CREDENTIAL_HEADERS = new Set([
  "authorization",
  "proxy-authorization",
  "cookie",
  "set-cookie",
  "x-api-key",
  "x-auth-token",
  "x-csrf-token",
  "x-xsrf-token",
]);
const WITHHELD = "(withheld)";
// Body fields (JSON keys, form names) whose values are withheld, such as a login form's password.
const SECRET_KEY =
  /pass(word|wd|code)?$|^pwd$|secret|token|otp|cvc|cvv|csc|card.?num|cc.?num|security.?code|api.?key|credential|session.?id/i;
const FORM_BODY = /^[^=&\s]+=[^&]*(&[^=&\s]+=[^&]*)*$/;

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
      CREDENTIAL_HEADERS.has(name.toLowerCase()) ? WITHHELD : value,
    ]),
  );

const redactValue = (value: unknown): unknown => {
  if (Array.isArray(value)) return value.map(redactValue);
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value).map(([key, inner]) => [
        key,
        SECRET_KEY.test(key) && (typeof inner === "string" || typeof inner === "number")
          ? WITHHELD
          : redactValue(inner),
      ]),
    );
  }
  return value;
};

// Withholds secret fields of a JSON or form-encoded body; other bodies are returned as is.
export const redactBody = (body: string): string => {
  const trimmed = body.trim();
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      return JSON.stringify(redactValue(JSON.parse(trimmed)));
    } catch {
      return body;
    }
  }
  if (!FORM_BODY.test(trimmed)) return body;
  const params = new URLSearchParams(trimmed);
  let changed = false;
  for (const key of new Set(params.keys())) {
    if (SECRET_KEY.test(key)) {
      params.set(key, WITHHELD);
      changed = true;
    }
  }
  return changed ? params.toString() : body;
};

interface HarHeader {
  name: string;
  value: string;
}
interface HarMessage {
  headers?: HarHeader[];
  cookies?: unknown[];
  postData?: { text?: string; params?: { name: string; value?: string }[] };
  content?: { text?: string; encoding?: string };
}

const redactHarMessage = (message: HarMessage | undefined): void => {
  if (!message) return;
  for (const header of message.headers ?? []) {
    if (CREDENTIAL_HEADERS.has(header.name.toLowerCase())) header.value = WITHHELD;
  }
  if (message.cookies) message.cookies = [];
  const post = message.postData;
  if (post?.text) post.text = redactBody(post.text);
  for (const param of post?.params ?? []) {
    if (SECRET_KEY.test(param.name)) param.value = WITHHELD;
  }
  const content = message.content;
  if (content?.text && content.encoding !== "base64") content.text = redactBody(content.text);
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
