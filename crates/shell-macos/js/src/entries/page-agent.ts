// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Agent page helpers, run in the "noctis-agent" content world (invisible to page scripts).
// Rust prepends this script to every call; the first run installs `__noctisAgent`, later runs
// keep that instance so element refs survive.
import type { PageCall } from "../generated/PageCall.ts";
import { click, pressKey, scroll, select, type } from "../page/actions.ts";
import { find, html, inspect, network } from "../page/inspect.ts";
import { snapshot } from "../page/outline.ts";
import { request, settle, upload } from "../page/requests.ts";
import { risk } from "../page/risk.ts";

type Name = PageCall["fn"];
type Args<F extends Name> = Extract<PageCall, { fn: F }> extends { args: infer A } ? A : undefined;
type Handlers = { [F in Name]: (args: Args<F>) => unknown };

const handlers: Handlers = {
  snapshot,
  settle: () => settle(),
  text: ({ max }) => {
    const text = (document.body?.innerText || "").replace(/\n{3,}/g, "\n\n").trim();
    return {
      title: document.title,
      url: location.href,
      text: text.slice(0, max),
      truncated: text.length > max,
    };
  },
  selection: () => ({ text: String(window.getSelection() || "") }),
  wait_text: ({ text }) => ({
    found: (document.body?.innerText || "").includes(text),
    loading: document.readyState !== "complete",
  }),
  risk: (a) => risk(a.tool, a.ref, a.submit),
  click: (a) => click(a.ref),
  type: (a) => type(a.ref, a.text, a.submit),
  press_key: (a) => pressKey(a.key),
  select: (a) => select(a.ref, a.value),
  scroll: (a) => scroll(a.direction, a.ref),
  html: (a) => html(a.ref, a.selector, a.offset, a.max),
  find: (a) => find(a.selector, a.limit),
  inspect: (a) => inspect(a.ref, a.selector, a.styles),
  network: (a) => network(a.filter, a.type, a.limit),
  request: (a) => request(a.url, a.method, a.headers, a.body, a.max),
  upload: (a) => upload(a.ref, a.files),
};

const call = (c: PageCall): unknown => {
  const handler = handlers[c.fn] as (args: unknown) => unknown;
  return handler("args" in c ? c.args : undefined);
};

declare global {
  var __noctisAgent: { call: typeof call } | undefined;
}

globalThis.__noctisAgent ??= { call };
