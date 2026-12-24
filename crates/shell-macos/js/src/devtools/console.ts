// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Console messages from Web Inspector protocol events, as console_logs returns them.

/** The parts of a protocol `Runtime.RemoteObject` used here. */
export interface RemoteObject {
  type?: string;
  subtype?: string;
  className?: string;
  value?: unknown;
  description?: string;
  preview?: {
    overflow?: boolean;
    properties?: { name: string; type?: string; subtype?: string; value?: string }[];
  };
}

interface CallFrame {
  functionName?: string;
  url?: string;
  lineNumber?: number;
  columnNumber?: number;
}

/** The parts of a protocol `Console.ConsoleMessage` used here. */
export interface ConsoleMessage {
  source?: string;
  level?: string;
  text?: string;
  type?: string;
  url?: string;
  line?: number;
  column?: number;
  parameters?: RemoteObject[];
  stackTrace?: CallFrame[] | { callFrames?: CallFrame[] };
  timestamp?: number;
}

export interface ConsoleEntry {
  level: string;
  /** ISO time the message was kept. */
  time: string;
  text: string;
  source?: string;
  location?: string;
  repeated?: number;
  /** Set on the entries that mark a new page. */
  navigated_to?: string;
}

const MAX_TEXT = 4000;
const MAX_STACK_FRAMES = 5;

const LEVELS: Record<string, string> = { warning: "warn" };

const previewText = (object: RemoteObject): string => {
  const properties = object.preview?.properties ?? [];
  const more = object.preview?.overflow ? ", …" : "";
  if (object.subtype === "array") {
    return `[${properties.map((p) => p.value ?? p.subtype ?? p.type ?? "").join(", ")}${more}]`;
  }
  const fields = properties
    .map((p) => `${p.name}: ${p.value ?? p.subtype ?? p.type ?? ""}`)
    .join(", ");
  const name =
    object.description && object.description !== "Object" ? `${object.description} ` : "";
  return `${name}{${fields}${more}}`;
};

const stringValue = (object: RemoteObject): string =>
  typeof object.value === "string" ? object.value : "";

/** One logged value as text, like the console shows it collapsed. */
export const remoteText = (object: RemoteObject): string => {
  if (object.type === "string") return stringValue(object);
  if (object.type === "undefined") return "undefined";
  if (object.type !== "object") {
    return object.description ?? String(object.value);
  }
  if (object.subtype === "null") return "null";
  if (object.preview && object.subtype !== "error") return previewText(object);
  return object.description ?? object.className ?? "Object";
};

/** Fills `%s`, `%d`, `%i`, `%f`, `%o` and `%O` with the following values; `%c` styles are dropped. */
const formatted = (values: RemoteObject[]): string[] => {
  const [first, ...rest] = values;
  if (!first || first.type !== "string") return values.map(remoteText);
  const template = stringValue(first);
  if (!/%[sdifoOc]/.test(template)) return values.map(remoteText);
  const queue = [...rest];
  const text = template.replace(/%([sdifoOc%])/g, (match, kind: string) => {
    if (kind === "%") return "%";
    const next = queue.shift();
    if (!next) return match;
    if (kind === "c") return "";
    if (kind === "d" || kind === "i") return String(Math.trunc(Number(next.value)));
    if (kind === "f") return String(Number(next.value));
    return remoteText(next);
  });
  return [text, ...queue.map(remoteText)];
};

const frames = (trace: ConsoleMessage["stackTrace"]): CallFrame[] =>
  (Array.isArray(trace) ? trace : (trace?.callFrames ?? [])).filter((f) => f.url);

const at = (url: string | undefined, line?: number, column?: number): string | undefined =>
  url ? `${url}${line ? `:${line}` : ""}${line && column ? `:${column}` : ""}` : undefined;

/** A protocol console message as an entry. */
export const consoleEntry = (message: ConsoleMessage, time: Date): ConsoleEntry => {
  const values = message.parameters ?? [];
  let text =
    message.source === "console-api" && values.length
      ? formatted(values).join(" ")
      : (message.text ?? "");
  const level = message.level ?? "log";
  if (level === "error") {
    const stack = frames(message.stackTrace)
      .slice(0, MAX_STACK_FRAMES)
      .map(
        (f) =>
          `    at ${f.functionName || "(anonymous)"} (${at(f.url, f.lineNumber, f.columnNumber)})`,
      );
    if (stack.length) text += `\n${stack.join("\n")}`;
  }
  const entry: ConsoleEntry = {
    level: LEVELS[level] ?? level,
    time: time.toISOString(),
    text: text.length > MAX_TEXT ? `${text.slice(0, MAX_TEXT)}… (cut)` : text,
  };
  if (message.source && message.source !== "console-api") entry.source = message.source;
  const location = at(message.url, message.line, message.column);
  if (location) entry.location = location;
  return entry;
};

/**
 * Runs `run` once; calls made meanwhile or later share its promise, so they wait until it is done.
 * After a failure the next call runs it again.
 */
export const sharedUntilFailed = <T>(run: () => Promise<T>): (() => Promise<T>) => {
  let running: Promise<T> | null = null;
  return () => {
    running ??= run().catch((error: unknown) => {
      running = null;
      throw error;
    });
    return running;
  };
};
