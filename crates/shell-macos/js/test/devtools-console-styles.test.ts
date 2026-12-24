// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import { consoleEntry, remoteText, sharedUntilFailed } from "../src/devtools/console.ts";
import { shortenStyles } from "../src/devtools/styles.ts";

const time = new Date("2026-12-24T00:00:00Z");

describe("consoleEntry", () => {
  it("joins the logged values and fills format specifiers", () => {
    const entry = consoleEntry(
      {
        source: "console-api",
        level: "log",
        text: "count %d of %s %c!",
        parameters: [
          { type: "string", value: "count %d of %s %c!" },
          { type: "number", value: 3.7, description: "3.7" },
          { type: "string", value: "items" },
          { type: "string", value: "color: red" },
          { type: "boolean", value: true, description: "true" },
        ],
      },
      time,
    );
    expect(entry).toEqual({
      level: "log",
      time: time.toISOString(),
      text: "count 3 of items ! true",
    });
  });

  it("names the level warn, keeps where it came from and adds the stack of errors", () => {
    expect(
      consoleEntry(
        { source: "network", level: "warning", text: "w", url: "https://a.test/x.js", line: 3 },
        time,
      ),
    ).toMatchObject({
      level: "warn",
      source: "network",
      location: "https://a.test/x.js:3",
    });
    const error = consoleEntry(
      {
        source: "javascript",
        level: "error",
        text: "TypeError: x",
        stackTrace: {
          callFrames: [
            { functionName: "f", url: "https://a.test/a.js", lineNumber: 1, columnNumber: 2 },
          ],
        },
      },
      time,
    );
    expect(error.text).toBe("TypeError: x\n    at f (https://a.test/a.js:1:2)");
  });

  it("shows objects by their preview", () => {
    expect(
      remoteText({
        type: "object",
        description: "Object",
        preview: { properties: [{ name: "a", value: "1" }], overflow: true },
      }),
    ).toBe("{a: 1, …}");
    expect(
      remoteText({
        type: "object",
        subtype: "array",
        preview: { properties: [{ name: "0", value: "x" }] },
      }),
    ).toBe("[x]");
    expect(remoteText({ type: "object", subtype: "null" })).toBe("null");
    expect(remoteText({ type: "undefined" })).toBe("undefined");
  });

  it("cuts very long messages", () => {
    const entry = consoleEntry({ level: "log", text: "x".repeat(5000) }, time);
    expect(entry.text.endsWith("… (cut)")).toBe(true);
    expect(entry.text.length).toBeLessThan(4100);
  });
});

const rule = (selector: string, properties: [string, string][], origin = "author") => ({
  rule: {
    selectorList: { selectors: [{ text: selector }], text: selector },
    origin,
    sourceURL: "https://a.test/a.css",
    sourceLine: 9,
    style: { cssProperties: properties.map(([name, value]) => ({ name, value })) },
  },
  matchingSelectors: [0],
});

describe("shortenStyles", () => {
  it("keeps only what is written when longhands are listed too", () => {
    const result = shortenStyles(
      {
        matchedCSSRules: [
          {
            rule: {
              selectorList: { selectors: [{ text: ".a" }], text: ".a" },
              origin: "author",
              style: {
                cssProperties: [
                  { name: "padding", value: "1px", text: "padding: 1px;" },
                  { name: "padding-top", value: "1px" },
                ],
              },
            },
            matchingSelectors: [0],
          },
        ],
      },
      {},
      new Set(),
      [],
      false,
    );
    expect(result.rules).toEqual([
      { selector: ".a", origin: "author", declarations: [{ name: "padding", value: "1px" }] },
    ]);
  });

  it("lists the winning rule first, after the inline style", () => {
    const result = shortenStyles(
      {
        matchedCSSRules: [
          rule("div", [["display", "block"]], "user-agent"),
          rule(".a", [["color", "red"]]),
        ],
      },
      { inlineStyle: { cssProperties: [{ name: "margin", value: "0" }] } },
      new Set(),
      [],
      false,
    );
    expect(result.rules).toEqual([
      {
        selector: "style attribute",
        origin: "inline",
        declarations: [{ name: "margin", value: "0" }],
      },
      {
        selector: ".a",
        origin: "author",
        source: "https://a.test/a.css:10",
        declarations: [{ name: "color", value: "red" }],
      },
      {
        selector: "div",
        origin: "user-agent",
        source: "https://a.test/a.css:10",
        declarations: [{ name: "display", value: "block" }],
      },
    ]);
  });

  it("keeps only inherited properties from ancestors and names them", () => {
    const result = shortenStyles(
      {
        inherited: [
          { matchedCSSRules: [rule("p", [["margin", "0"]])] },
          {
            matchedCSSRules: [
              rule("body", [
                ["color", "blue"],
                ["padding", "1px"],
                ["--x", "1"],
              ]),
            ],
          },
        ],
      },
      {},
      new Set(["color"]),
      ["p.intro", "body"],
      false,
    );
    expect(result.inherited).toEqual([
      {
        from: "body",
        rules: [
          {
            selector: "body",
            origin: "author",
            source: "https://a.test/a.css:10",
            declarations: [
              { name: "color", value: "blue" },
              { name: "--x", value: "1" },
            ],
          },
        ],
      },
    ]);
  });

  it("leaves out rules that test the value attribute when asked", () => {
    const matched = {
      matchedCSSRules: [
        rule('input[value^="a"]', [["color", "red"]]),
        rule("input", [["color", "black"]]),
      ],
      inherited: [{ matchedCSSRules: [rule('form:has(input[value$="z"])', [["color", "red"]])] }],
    };
    const hidden = shortenStyles(matched, {}, new Set(["color"]), ["form"], true);
    expect(hidden.rules).toEqual([expect.objectContaining({ selector: "input" })]);
    expect(hidden.inherited).toBeUndefined();
    expect(hidden.withheld_rules).toBe(2);
    const shown = shortenStyles(matched, {}, new Set(["color"]), ["form"], false);
    expect((shown.rules as unknown[]).length).toBe(2);
    expect(shown.withheld_rules).toBeUndefined();
  });
});

describe("sharedUntilFailed", () => {
  it("makes calls made while it runs wait for the same run", async () => {
    let runs = 0;
    let finish = () => {};
    const attach = sharedUntilFailed(async () => {
      runs += 1;
      await new Promise<void>((resolve) => {
        finish = resolve;
      });
      return runs;
    });
    let secondDone = false;
    const first = attach();
    const second = attach().then((value) => {
      secondDone = true;
      return value;
    });
    await Promise.resolve();
    expect(secondDone).toBe(false);
    finish();
    expect(await first).toBe(1);
    expect(await second).toBe(1);
    expect(await attach()).toBe(1);
    expect(runs).toBe(1);
  });

  it("runs again after a failure", async () => {
    let runs = 0;
    const attach = sharedUntilFailed(async () => {
      runs += 1;
      if (runs === 1) throw new Error("not ready");
      return runs;
    });
    await expect(attach()).rejects.toThrow("not ready");
    expect(await attach()).toBe(2);
    expect(await attach()).toBe(2);
  });
});
