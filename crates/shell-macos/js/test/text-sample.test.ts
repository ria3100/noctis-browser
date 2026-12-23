// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import { textSample } from "../src/shared/text-sample.ts";

describe("textSample", () => {
  it("joins the page's words and leaves out code, scripts and hidden parts", () => {
    document.body.innerHTML = `
      <h1>Hello   there</h1>
      <script>var x = 1;</script>
      <pre>let y = 2;</pre>
      <p hidden>secret</p>
      <p aria-hidden="true">decoration</p>
      <p translate="no">Brand</p>
      <p>12 345</p>
      <p>Good <b>morning</b></p>`;
    expect(textSample(document.body, 100)).toBe("Hello there\nGood\nmorning\n");
  });

  it("stops at the limit", () => {
    document.body.innerHTML = "<p>one</p><p>two</p><p>three</p>";
    expect(textSample(document.body, 6)).toBe("one\ntw");
  });

  it("is empty without a body", () => {
    expect(textSample(null, 100)).toBe("");
  });
});
