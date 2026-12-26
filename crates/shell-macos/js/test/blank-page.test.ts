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
  const show = (hidden: boolean) => {
    Object.defineProperty(document, "hidden", { configurable: true, value: hidden });
    document.dispatchEvent(new Event("visibilitychange"));
  };

  beforeEach(() => {
    vi.useFakeTimers();
    show(false);
    document.body.innerHTML = "<div id=root></div>";
    return () => vi.useRealTimers();
  });

  it("resolves to true when content is added", async () => {
    const waiting = filled(document);
    document.querySelector("#root")!.textContent = "Hello";
    await expect(waiting).resolves.toBe(true);
  });

  it("notices what changes no element", async () => {
    const waiting = filled(document);
    const style = vi
      .spyOn(window, "getComputedStyle")
      .mockReturnValue({ backgroundColor: "red", backgroundImage: "" } as CSSStyleDeclaration);
    await vi.advanceTimersByTimeAsync(300);
    style.mockRestore();
    await expect(waiting).resolves.toBe(true);
  });

  it("asks for a look at a page that stays blank", async () => {
    const waiting = filled(document);
    await vi.advanceTimersByTimeAsync(3000);
    await expect(waiting).resolves.toBe(false);
  });

  it("runs no timer while the page is hidden, and asks for a look once it is shown", async () => {
    show(true);
    const done = vi.fn<(result: boolean) => void>();
    const waiting = filled(document).then(done);
    expect(vi.getTimerCount()).toBe(0);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(done).not.toHaveBeenCalled();
    show(false);
    await waiting;
    expect(done).toHaveBeenCalledWith(false);
  });

  it("stops its timers when the page is hidden", () => {
    void filled(document);
    expect(vi.getTimerCount()).toBeGreaterThan(0);
    show(true);
    expect(vi.getTimerCount()).toBe(0);
  });
});
