// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Starts capturing console output in the page world into `window.__noctisConsole`, keeping the
// latest 500 entries without changing the page's console behavior. Evaluates to whether capturing
// started now (false when it was already running).

interface Entry {
  level: string;
  time: string;
  text: string;
}

declare global {
  interface Window {
    __noctisConsole?: Entry[];
  }
}

const LEVELS = ["log", "info", "warn", "error", "debug"] as const;

const start = (): boolean => {
  if (window.__noctisConsole) return false;
  const buffer: Entry[] = [];
  const format = (value: unknown): string => {
    try {
      // Skip stacks without locations (lines that are just "@").
      if (value instanceof Error) {
        return String(value) + (/\d/.test(value.stack || "") ? "\n" + value.stack : "");
      }
      if (typeof value === "object" && value !== null) return JSON.stringify(value).slice(0, 2000);
      return String(value);
    } catch {
      return String(value);
    }
  };
  const push = (level: string, values: ArrayLike<unknown>) => {
    buffer.push({
      level,
      time: new Date().toISOString(),
      text: Array.from(values).map(format).join(" ").slice(0, 4000),
    });
    if (buffer.length > 500) buffer.shift();
  };
  for (const level of LEVELS) {
    const original = console[level];
    console[level] = function (this: Console, ...values: unknown[]) {
      push(level, values);
      return original.apply(this, values);
    };
  }
  addEventListener(
    "error",
    (event) => {
      if (event.target && event.target !== window) {
        const el = event.target as HTMLElement & { src?: string; href?: string };
        push("error", [`Failed to load <${el.tagName?.toLowerCase()}> ${el.src || el.href || ""}`]);
      } else {
        const where = event.filename ? ` (${event.filename}:${event.lineno}:${event.colno})` : "";
        push("error", [`Uncaught ${event.message}${where}`]);
      }
    },
    true,
  );
  addEventListener("unhandledrejection", (event) =>
    push("error", ["Unhandled promise rejection: " + format(event.reason)]),
  );
  Object.defineProperty(window, "__noctisConsole", { value: buffer, enumerable: false });
  return true;
};

export default start();
