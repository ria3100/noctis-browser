// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The downloads page (noctis://downloads). The app sends the whole state with
// `__noctisDownloads.render` on every change; actions go back through `noctisDownloads`.
import type { DownloadsItem } from "../generated/DownloadsItem.ts";
import type { DownloadsMessage } from "../generated/DownloadsMessage.ts";
import type { DownloadsPage } from "../generated/DownloadsPage.ts";
import type { DownloadsStrings } from "../generated/DownloadsStrings.ts";
import { groupByDay } from "../shared/downloads.ts";
import { post } from "../shared/messages.ts";

declare global {
  interface Window {
    __noctisDownloads?: { render(page: DownloadsPage): void };
  }
}

const send = (message: DownloadsMessage) => post("noctisDownloads", JSON.stringify(message));

const element = <K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text?: string,
): HTMLElementTagNameMap[K] => {
  const node = document.createElement(tag);
  node.className = className;
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
};

const required = <T extends Element>(selector: string, type: new () => T): T => {
  const node = document.querySelector(selector);
  if (!(node instanceof type)) {
    throw new TypeError(`missing ${selector}`);
  }
  return node;
};

const title = required("#title", HTMLHeadingElement);
const search = required("#search", HTMLInputElement);
const clear = required("#clear", HTMLButtonElement);
const list = required("#list", HTMLElement);

let current: DownloadsPage | null = null;

const actionButton = (label: string, className: string, message: DownloadsMessage) => {
  const button = element("button", className, label);
  button.type = "button";
  button.addEventListener("click", () => send(message));
  return button;
};

const removeButton = (strings: DownloadsStrings, id: number) => {
  const button = actionButton("", "remove", { action: "remove", id });
  button.title = strings.remove;
  button.setAttribute("aria-label", strings.remove);
  return button;
};

const row = (item: DownloadsItem, strings: DownloadsStrings) => {
  const active = item.running || item.paused;
  const node = element("li", item.available || active ? "item" : "item unavailable");
  const icon = element("img", "icon");
  icon.src = item.icon;
  icon.alt = "";
  node.append(icon);

  const body = element("div", "body");
  const name = element("a", "name", item.name);
  name.href = "#";
  if (item.available) {
    name.addEventListener("click", (event) => {
      event.preventDefault();
      send({ action: "open", id: item.id });
    });
  } else {
    name.removeAttribute("href");
  }
  body.append(name);
  if (item.url) {
    const source = element("a", "source", item.url);
    source.href = "#";
    source.title = item.url;
    source.addEventListener("click", (event) => {
      event.preventDefault();
      send({ action: "openSource", id: item.id });
    });
    body.append(source);
  }
  if (typeof item.progress === "number") {
    const bar = element("progress", "bar");
    bar.max = 1;
    bar.value = item.progress;
    body.append(bar);
  } else if (item.running) {
    body.append(element("progress", "bar"));
  }
  body.append(element("div", "status", item.status));
  const actions = element("div", "actions");
  if (item.running) {
    actions.append(actionButton(strings.pause, "link", { action: "pause", id: item.id }));
    actions.append(actionButton(strings.cancel, "link", { action: "cancel", id: item.id }));
  } else if (item.paused) {
    actions.append(actionButton(strings.resume, "link", { action: "resume", id: item.id }));
    actions.append(actionButton(strings.cancel, "link", { action: "cancel", id: item.id }));
  } else if (item.retryable) {
    actions.append(actionButton(strings.retry, "link", { action: "retry", id: item.id }));
  } else if (item.available) {
    actions.append(actionButton(strings.showInFinder, "link", { action: "reveal", id: item.id }));
  }
  if (actions.childElementCount > 0) {
    body.append(actions);
  }
  node.append(body);
  if (!item.running) {
    node.append(removeButton(strings, item.id));
  }
  return node;
};

const draw = () => {
  if (!current) {
    return;
  }
  const { strings, items } = current;
  document.title = strings.title;
  title.textContent = strings.title;
  search.placeholder = strings.search;
  search.setAttribute("aria-label", strings.search);
  clear.textContent = strings.clearAll;
  clear.hidden = !items.some((item) => !item.running);

  const groups = groupByDay(items, search.value);
  const nodes: Node[] = [];
  if (groups.length === 0) {
    nodes.push(element("p", "empty", items.length === 0 ? strings.empty : strings.noMatch));
  }
  for (const group of groups) {
    const section = element("section", "day");
    section.append(element("h2", "day-title", group.day));
    const rows = element("ul", "rows");
    for (const item of group.items) {
      rows.append(row(item, strings));
    }
    section.append(rows);
    nodes.push(section);
  }
  list.replaceChildren(...nodes);
};

search.addEventListener("input", draw);
clear.addEventListener("click", () => send({ action: "clear" }));

window.__noctisDownloads = {
  render(page) {
    current = page;
    draw();
  },
};
send({ action: "ready" });
