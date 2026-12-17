// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { beforeEach, describe, expect, it } from "vitest";

import { remember } from "../src/page/refs.ts";
import { risk } from "../src/page/risk.ts";

const ref = (selector: string): string => {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`missing ${selector}`);
  return remember(el);
};

beforeEach(() => {
  document.body.innerHTML = "";
});

describe("risk", () => {
  it("asks before typing into a password field", () => {
    document.body.innerHTML = '<input type="password" id="p">';
    expect(risk("type", ref("#p"), false).reason).toBe("パスワード欄への入力");
  });

  it("asks before typing card details", () => {
    document.body.innerHTML = '<input autocomplete="cc-number" id="c">';
    expect(risk("type", ref("#c"), false).reason).toBe("カード情報の入力");
  });

  it("allows typing into an ordinary field without submitting", () => {
    document.body.innerHTML = '<form><input type="password"><input id="q"></form>';
    expect(risk("type", ref("#q"), false).reason).toBeNull();
  });

  it.each(["購入する", "注文を確定", "Delete account", "Place order", "退会"])(
    "asks before clicking %s",
    (label) => {
      document.body.innerHTML = `<button id="b">${label}</button>`;
      expect(risk("click", ref("#b"), false).reason).toContain(label);
    },
  );

  it("allows clicking an ordinary button", () => {
    document.body.innerHTML = '<button id="b">次へ</button>';
    expect(risk("click", ref("#b"), false).reason).toBeNull();
  });

  it("uses the button around a clicked child", () => {
    document.body.innerHTML = '<button><span id="s">Buy now</span></button>';
    expect(risk("click", ref("#s"), false).reason).toContain("Buy now");
  });

  it("asks before submitting a form with a password", () => {
    document.body.innerHTML =
      '<form><input id="u"><input type="password"><button type="submit" id="go">Sign in</button></form>';
    expect(risk("click", ref("#go"), false).reason).toBe("パスワードを含むフォームの送信");
    expect(risk("type", ref("#u"), true).reason).toBe("パスワードを含むフォームの送信");
  });

  it("asks before submitting a form with card fields", () => {
    document.body.innerHTML =
      '<form><input name="cardnumber"><button id="go">Continue</button></form>';
    expect(risk("click", ref("#go"), false).reason).toBe("カード情報を含むフォームの送信");
  });

  it("asks before submitting a form whose submit button is risky", () => {
    document.body.innerHTML = '<form><input id="q"><button>支払う</button></form>';
    expect(risk("type", ref("#q"), true).reason).toContain("支払う");
  });

  it("never asks for select_option", () => {
    document.body.innerHTML = '<form><input type="password"><select id="s"></select></form>';
    expect(risk("select_option", ref("#s"), false).reason).toBeNull();
  });

  it("throws for a ref that is gone (the caller then runs the action, which reports it)", () => {
    expect(() => risk("click", "e999999", false)).toThrow("no longer on the page");
  });
});
