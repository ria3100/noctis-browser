// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { beforeEach, describe, expect, it, vi } from "vitest";

import { filled, isBlank } from "../src/shared/blank-page.ts";

beforeEach(() => {
  document.documentElement.removeAttribute("style");
  document.body.removeAttribute("style");
  document.body.innerHTML = "";
  Element.prototype.checkVisibility = function checkVisibility() {
    return this.closest("[hidden]") === null;
  };
  Element.prototype.getBoundingClientRect = function getBoundingClientRect() {
    const side = this.hasAttribute("data-pixel") ? 1 : 100;
    return new DOMRect(0, 0, side, side);
  };
});

describe("isBlank", () => {
  it("is true for a page with nothing visible in it", () => {
    for (const html of [
      "",
      "<div id=root></div>",
      "<div>  \n </div><script>var a = 1;</script><style>p { color: red }</style>",
      "<noscript>Turn scripts on</noscript>",
      "<p hidden>later</p>",
      "<img data-pixel src=t.gif><iframe hidden></iframe>",
    ]) {
      document.body.innerHTML = html;
      expect({ html, blank: isBlank(document) }).toEqual({ html, blank: true });
    }
  });

  it("is false once something can be seen", () => {
    for (const html of [
      "text",
      "<div><p>text</p></div>",
      '<p style="opacity: 0">text</p>',
      "<img src=a.png>",
      "<input>",
      "<my-app></my-app>",
      '<div style="background-color: red"></div>',
      "<i></i>".repeat(201),
    ]) {
      document.body.innerHTML = html;
      expect({ html, blank: isBlank(document) }).toEqual({ html, blank: false });
    }
  });

  it("is false for a page with its own background", () => {
    document.documentElement.style.backgroundColor = "rgb(255, 255, 255)";
    expect(isBlank(document)).toBe(false);
  });
});

describe("filled", () => {
  it("resolves when content is added", async () => {
    document.body.innerHTML = "<div id=root></div>";
    const done = vi.fn<() => void>();
    const waiting = filled(document).then(done);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(done).not.toHaveBeenCalled();
    document.querySelector("#root")!.textContent = "Hello";
    await waiting;
    expect(done).toHaveBeenCalledOnce();
  });
});
