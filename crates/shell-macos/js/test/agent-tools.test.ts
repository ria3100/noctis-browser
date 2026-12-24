// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  replaceText,
  summarizeHeap,
  summarizeTimeline,
  textReplaceScript,
  withoutScreenshots,
} from "../src/devtools/analysis.ts";
import {
  click,
  drag,
  focused,
  hover,
  parseModifiers,
  point,
  pressKey,
  type as typeInto,
  underPointer,
} from "../src/page/actions.ts";
import { containsComposed } from "../src/page/dom.ts";
import { cssPath, locate, resolve } from "../src/page/locator.ts";
import { snapshot as outline } from "../src/page/outline.ts";
import { remember } from "../src/page/refs.ts";
import { urlMatches, waitFor } from "../src/page/wait.ts";

const ref = (selector: string): string => {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`missing ${selector}`);
  return remember(el);
};

const record = (selector: string, types: string[]): string[] => {
  const seen: string[] = [];
  const el = document.querySelector(selector);
  for (const type of types) {
    el?.addEventListener(type, (e) => {
      const mouse = e as MouseEvent;
      seen.push(
        `${type}:${mouse.button ?? ""}:${mouse.detail ?? ""}${mouse.metaKey ? ":meta" : ""}`,
      );
    });
  }
  return seen;
};

// happy-dom has no layout; give every element a box so visibility checks pass.
const box = { x: 10, y: 10, left: 10, top: 10, right: 60, bottom: 30, width: 50, height: 20 };

beforeEach(() => {
  document.body.innerHTML = "";
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
    ...box,
    toJSON: () => box,
  });
});

describe("pointer actions", () => {
  it("double-clicks with modifiers", () => {
    document.body.innerHTML = '<button id="b">Go</button>';
    const seen = record("#b", ["click", "dblclick"]);
    const done = click(ref("#b"), null, null, "left", 2, "cmd");
    expect(done.done).toContain("double-clicked");
    expect(seen).toEqual(["click:0:1:meta", "click:0:2:meta", "dblclick:0:2:meta"]);
  });

  it("right-clicks with a context menu event", () => {
    document.body.innerHTML = '<div id="d">Item</div>';
    const seen = record("#d", ["click", "contextmenu", "mousedown"]);
    click(ref("#d"), null, null, "right", 1, "");
    expect(seen).toEqual(["mousedown:2:1", "contextmenu:2:1"]);
  });

  it("rejects unknown buttons and modifiers", () => {
    document.body.innerHTML = '<button id="b">Go</button>';
    expect(() => click(ref("#b"), null, null, "fourth", 1, "")).toThrow("unknown button");
    expect(() => parseModifiers("cmd+hyper")).toThrow("unknown modifier");
  });

  it("sends enter and leave events when hovering", () => {
    document.body.innerHTML = '<nav id="n"><a id="a" href="#">Menu</a></nav><p id="p">x</p>';
    const seen = record("#n", ["mouseenter", "mouseleave"]);
    hover(ref("#a"), null, null);
    hover(ref("#p"), null, null);
    expect(seen.map((s) => s.split(":")[0])).toEqual(["mouseenter", "mouseleave"]);
  });

  it("drags with pointer events from the start to the end element", () => {
    document.body.innerHTML = '<div id="s">A</div><div id="t">B</div>';
    const down = record("#s", ["mousedown"]);
    const up = record("#t", ["mouseup"]);
    const done = drag(ref("#s"), null, null, ref("#t"), null, null, "");
    expect(down).toHaveLength(1);
    expect(up).toHaveLength(1);
    expect(done.done).toMatch(/^dragged e\d+ to e\d+$/);
  });

  it("presses keys with modifiers", () => {
    document.body.innerHTML = '<input id="i">';
    document.querySelector<HTMLInputElement>("#i")?.focus();
    const keys: string[] = [];
    document.addEventListener("keydown", (e) => keys.push(`${e.key}${e.metaKey ? "+meta" : ""}`));
    expect(pressKey("a", "cmd").done).toBe("pressed cmd+a");
    expect(keys).toEqual(["a+meta"]);
  });
});

describe("outline", () => {
  it("lists states, dialogs and elements in open shadow roots", () => {
    document.body.innerHTML = `
      <button disabled>Off</button>
      <button aria-expanded="true" aria-pressed="true">Menu</button>
      <input type="checkbox" checked required aria-label="Agree">
      <dialog open aria-label="Notice"><button>OK</button></dialog>
      <div id="host"></div>`;
    const host = document.getElementById("host");
    host
      ?.attachShadow({ mode: "open" })
      .append(Object.assign(document.createElement("button"), { textContent: "Inside" }));
    const lines = outline().outline;
    expect(lines).toMatch(/button "Off" disabled/);
    expect(lines).toMatch(/button "Menu" pressed expanded/);
    expect(lines).toMatch(/checkbox "Agree" checked required/);
    expect(lines).toMatch(/dialog "Notice":\n\[e\d+\] button "OK"/);
    expect(lines).toMatch(/button "Inside"/);
  });

  it("checks containment across shadow roots", () => {
    document.body.innerHTML = `<div id="host"></div>`;
    const host = document.getElementById("host") as HTMLElement;
    const inner = document.createElement("span");
    host.attachShadow({ mode: "open" }).append(inner);
    expect(containsComposed(host, inner)).toBe(true);
    expect(containsComposed(inner, host)).toBe(false);
  });
});

describe("wait_for", () => {
  it("matches URLs by text or regular expression", () => {
    expect(urlMatches("/done", "https://x.test/done?a=1")).toBe(true);
    expect(urlMatches("/\\/done$/", "https://x.test/done?a=1")).toBe(false);
    expect(urlMatches("/DONE/i", "https://x.test/done")).toBe(true);
  });

  it("checks text and disabled state", () => {
    document.body.innerHTML = '<p>Saved</p><button disabled id="b">Next</button>';
    const base = { selector: null, role: null, name: null, url: null };
    expect(waitFor({ ...base, text: "Saved", state: "" }).matched).toBe(true);
    expect(waitFor({ ...base, text: "Saved", state: "hidden" }).matched).toBe(false);
    expect(waitFor({ ...base, text: "Error", state: "hidden" }).matched).toBe(true);
  });
});

describe("locators", () => {
  it("finds an element again by role and name after the page changes", () => {
    document.body.innerHTML = '<form><input id="q" aria-label="Search"><button>Go</button></form>';
    const locator = locate(ref("button"));
    expect(locator.role).toBe("button");
    expect(locator.name).toBe("Go");
    document.body.innerHTML =
      '<div><form><input aria-label="Search"><button>Go</button></form></div>';
    const found = resolve(locator);
    expect(found).toMatch(/^e\d+$/);
  });

  it("builds CSS paths from the nearest id", () => {
    document.body.innerHTML = '<main id="m"><p>a</p><p><b id="x">b</b></p></main>';
    expect(cssPath(document.querySelector("#x") as Element)).toBe("#x");
    expect(cssPath(document.querySelectorAll("p")[1] as Element)).toBe("#m > p:nth-of-type(2)");
  });
});

describe("analysis", () => {
  it("summarizes heap snapshots by class", () => {
    const snapshot = JSON.stringify({
      nodes: [1, 10, 0, 0, 2, 30, 1, 0, 3, 5, 0, 0],
      nodeClassNames: ["Object", "Array"],
    });
    const summary = summarizeHeap(snapshot, null);
    expect(summary.objects).toBe(3);
    expect(summary.total_bytes).toBe(45);
    expect(summary.classes[0]).toEqual({ class: "Array", count: 1, bytes: 30 });
    expect(summarizeHeap(snapshot, "obj").classes).toEqual([
      { class: "Object", count: 2, bytes: 15 },
    ]);
  });

  it("summarizes timeline records including children", () => {
    const summary = summarizeTimeline([
      {
        type: "Layout",
        startTime: 1,
        endTime: 1.01,
        children: [{ type: "Paint", startTime: 1, endTime: 1.002 }],
      },
    ]);
    expect(summary.records).toBe(2);
    expect(summary.by_type[0]).toMatchObject({ type: "Layout", count: 1, total_ms: 10 });
  });

  it("refuses to type into elements that are not text fields", () => {
    document.body.innerHTML =
      '<button id="b">Search</button><input id="f" type="file"><input id="t"><div id="e" contenteditable="true"></div>';
    expect(() => typeInto(ref("#b"), "x", false)).toThrow(
      /is a button \("Search"\), not a text field; take a new page_snapshot/,
    );
    expect(() => typeInto(ref("#f"), "x", false)).toThrow(
      /is an input type="file", not a text field; use upload_file/,
    );
    expect(typeInto(ref("#t"), "hello", false).done).toContain("typed into");
    expect((document.querySelector("#t") as HTMLInputElement).value).toBe("hello");
  });

  it("drops screenshot records at every depth", () => {
    const records = withoutScreenshots([
      { type: "Screenshot" },
      { type: "RenderingFrame", children: [{ type: "Screenshot" }, { type: "Paint" }] },
    ]);
    expect(records).toEqual([{ type: "RenderingFrame", children: [{ type: "Paint" }] }]);
  });

  it("replaces text with plain patterns and regular expressions", () => {
    document.body.innerHTML = "<p>Hello Alice, a.b</p><script>Alice</script>";
    replaceText([
      ["Alice", "Bob"],
      ["/a\\.b/", "x"],
    ]);
    expect(document.querySelector("p")?.textContent).toBe("Hello Bob, x");
    expect(document.querySelector("script")?.textContent).toBe("Alice");
    expect(textReplaceScript([["a", "b"]])).toContain('[["a","b"]]');
  });
});

describe("focused", () => {
  it("is true only while focus stays in the field", () => {
    document.body.innerHTML = '<input id="a"><input id="b">';
    const a = ref("#a");
    (document.querySelector("#a") as HTMLInputElement).focus();
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    expect(focused(a)).toBe(true);
    (document.querySelector("#b") as HTMLInputElement).focus();
    expect(focused(a)).toBe(false);
    vi.restoreAllMocks();
  });
});

describe("underPointer", () => {
  const setup = (): { button: string; moves: number } => {
    document.body.innerHTML =
      '<button id="go"><span id="label">Go</span></button><div id="over">ad</div>';
    const button = ref("#go");
    vi.spyOn(Document.prototype, "elementFromPoint").mockReturnValue(document.querySelector("#go"));
    const { moves } = point(button, null, null);
    return { button, moves };
  };
  const hovering = (...selectors: string[]) => {
    const original = document.querySelectorAll.bind(document);
    vi.spyOn(document, "querySelectorAll").mockImplementation(((query: string) =>
      query === ":hover"
        ? selectors.map((s) => document.querySelector(s))
        : original(query)) as typeof document.querySelectorAll);
  };
  const realMove = () => {
    const move = new MouseEvent("mousemove");
    Object.defineProperty(move, "isTrusted", { value: true });
    window.dispatchEvent(move);
  };

  afterEach(() => vi.restoreAllMocks());

  it("accepts a button that shifts on hover, since positions are not measured again", () => {
    const { button, moves } = setup();
    realMove();
    // The button moved up 2px: nothing is at the old center any more.
    vi.spyOn(Document.prototype, "elementFromPoint").mockReturnValue(null);
    hovering("html", "body", "#go");
    expect(underPointer(button, null, 10, 10, moves)).toEqual({ moved: true, same: true });
  });

  it("accepts a button that grows on hover, hovering its label", () => {
    const { button, moves } = setup();
    realMove();
    hovering("html", "body", "#go", "#label");
    expect(underPointer(button, null, 10, 10, moves)).toEqual({ moved: true, same: true });
  });

  it("refuses when another element slides under the pointer", () => {
    const { button, moves } = setup();
    realMove();
    hovering("html", "body", "#over");
    expect(underPointer(button, null, 10, 10, moves).same).toBe(false);
  });

  it("checks the topmost element at the point until a real move arrives", () => {
    const { button, moves } = setup();
    expect(underPointer(button, null, 10, 10, moves)).toEqual({ moved: false, same: true });
    vi.spyOn(Document.prototype, "elementFromPoint").mockReturnValue(
      document.querySelector("#over"),
    );
    expect(underPointer(button, null, 10, 10, moves).same).toBe(false);
  });
});
