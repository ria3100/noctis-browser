// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { beforeEach, describe, expect, it } from "vitest";

import { maskSecrets, unmaskSecrets } from "../src/page/mask.ts";

beforeEach(() => {
  unmaskSecrets();
  document.body.innerHTML = "";
});

const field = (selector: string) => document.querySelector(selector) as HTMLInputElement;

describe("maskSecrets", () => {
  it("hides filled card and code fields and restores them as they were", () => {
    document.body.innerHTML =
      '<input autocomplete="cc-number" id="card" value="4242424242424242">' +
      '<input autocomplete="one-time-code" id="code" value="123456" style="color: red">' +
      '<input id="name" value="Ria">' +
      '<input autocomplete="cc-csc" id="empty">';
    expect(maskSecrets()).toBe(2);
    expect(field("#name").hasAttribute("style")).toBe(false);
    expect(field("#empty").hasAttribute("style")).toBe(false);
    expect(unmaskSecrets()).toBe(2);
    expect(field("#card").hasAttribute("style")).toBe(false);
    expect(field("#code").getAttribute("style")).toBe("color: red;");
  });

  it("finds fields in shadow roots", () => {
    document.body.innerHTML = "<div id='host'></div>";
    const root = (document.querySelector("#host") as HTMLElement).attachShadow({ mode: "open" });
    root.innerHTML = '<input autocomplete="cc-number" value="4242">';
    expect(maskSecrets()).toBe(1);
    expect(unmaskSecrets()).toBe(1);
  });
});
