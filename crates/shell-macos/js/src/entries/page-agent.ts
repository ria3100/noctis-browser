// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Agent page helpers, run in the "noctis-agent" content world (invisible to page scripts).
// Rust prepends this script to every call; the first run installs `__noctisAgent`, later runs
// keep that instance so element refs survive.
import type { PageCall } from "../generated/PageCall.ts";
import {
  click,
  drag,
  dragPoints,
  focusText,
  focused,
  hover,
  point,
  pressKey,
  scroll,
  select,
  type,
  typed,
  underPointer,
} from "../page/actions.ts";
import { frameBoxes, frameSize } from "../page/frames.ts";
import { find, html, inspect, metrics, network } from "../page/inspect.ts";
import { locate, resolve } from "../page/locator.ts";
import { maskSecrets, unmaskSecrets } from "../page/mask.ts";
import { snapshot } from "../page/outline.ts";
import { drop, rect, request, settle, upload } from "../page/requests.ts";
import { risk } from "../page/risk.ts";
import { safeHtmlSource, watchPasswordFields } from "../shared/secret.ts";
import { waitFor } from "../page/wait.ts";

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
  wait_for: waitFor,
  risk: (a) => risk(a.tool, a.ref, a.x, a.y, a.submit, a.key),
  click: (a) => click(a.ref, a.x, a.y, a.button, a.count, a.modifiers),
  hover: (a) => hover(a.ref, a.x, a.y),
  drag: (a) => drag(a.ref, a.x, a.y, a.to_ref, a.to_x, a.to_y, a.modifiers),
  point: (a) => point(a.ref, a.x, a.y),
  drag_points: (a) => dragPoints(a.ref, a.x, a.y, a.to_ref, a.to_x, a.to_y),
  focus_text: (a) => focusText(a.ref),
  typed: (a) => typed(a.ref, a.text),
  frame_size: () => frameSize(),
  frame_boxes: () => frameBoxes(),
  rect: (a) => rect(a.ref, a.selector),
  drop: (a) => drop(a.ref, a.file),
  metrics: () => metrics(),
  mask_secrets: () => maskSecrets(),
  unmask_secrets: () => unmaskSecrets(),
  locate: (a) => locate(a.ref),
  resolve: (a) => resolve(a.locator),
  type: (a) => type(a.ref, a.text, a.submit),
  focused: (a) => focused(a.ref),
  under_pointer: (a) => underPointer(a.ref, a.container, a.x, a.y, a.moves),
  press_key: (a) => pressKey(a.key, a.modifiers),
  select: (a) => select(a.ref, a.value),
  scroll: (a) => scroll(a.direction, a.ref),
  html: (a) => html(a.ref, a.selector, a.offset, a.max),
  find: (a) => find(a.selector, a.limit),
  safe_source: (a) => safeHtmlSource(a.text),
  inspect: (a) => inspect(a.ref, a.selector, a.styles),
  network: (a) => network(a.filter, a.type, a.limit),
  request: (a) => request(a.url, a.method, a.headers, a.body, a.max, a.follow),
  upload: (a) => upload(a.ref, a.files),
};

const call = (c: PageCall): unknown => {
  watchPasswordFields();
  const handler = handlers[c.fn] as (args: unknown) => unknown;
  return handler("args" in c ? c.args : undefined);
};

declare global {
  var __noctisAgent: { call: typeof call } | undefined;
}

globalThis.__noctisAgent ??= { call };
