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
    expect(risk("type", ref("#p"), null, null, false).reason).toEqual({ kind: "password_input" });
  });

  it("asks before typing card details", () => {
    document.body.innerHTML = '<input autocomplete="cc-number" id="c">';
    expect(risk("type", ref("#c"), null, null, false).reason).toEqual({ kind: "card_input" });
  });

  it("asks before typing into card fields named without autocomplete", () => {
    document.body.innerHTML = '<input name="cardnumber" id="n"><input name="cvc" id="v">';
    expect(risk("type", ref("#n"), null, null, false).reason).toEqual({ kind: "card_input" });
    expect(risk("type", ref("#v"), null, null, false).reason).toEqual({ kind: "card_input" });
  });

  it("allows typing into an ordinary field without submitting", () => {
    document.body.innerHTML = '<form><input type="password"><input id="q"></form>';
    expect(risk("type", ref("#q"), null, null, false).reason).toBeNull();
  });

  it.each(["購入する", "注文を確定", "Delete account", "Place order", "退会"])(
    "asks before clicking %s",
    (label) => {
      document.body.innerHTML = `<button id="b">${label}</button>`;
      expect(risk("click", ref("#b"), null, null, false).reason).toEqual({
        kind: "risky_button",
        label,
      });
    },
  );

  it.each([
    "Jetzt kaufen",
    "Konto löschen",
    "Commander",
    "Supprimer le compte",
    "Finalizar compra",
    "Darse de baja",
    "Acquista ora",
    "Excluir conta",
    "Annuler l’abonnement",
    "Kaufen",
    "立即购买",
    "刪除帳號",
    "결제하기",
    "회원 탈퇴",
  ])("asks before clicking %s in other languages", (label) => {
    document.body.innerHTML = `<button id="b">${label}</button>`;
    expect(risk("click", ref("#b"), null, null, false).reason).toEqual({
      kind: "risky_button",
      label,
    });
  });

  it.each([
    "Weiter",
    "Weiter einkaufen",
    "Suivant",
    "Recommander",
    "Siguiente",
    "Seguir comprando",
    "Avanti",
    "Ordina per prezzo",
    "Cancella filtri",
    "下一步",
    "注销",
    "다음",
  ])("allows clicking %s", (label) => {
    document.body.innerHTML = `<button id="b">${label}</button>`;
    expect(risk("click", ref("#b"), null, null, false).reason).toBeNull();
  });

  it("asks before clicking into a frame, whose content is not checked", () => {
    document.body.innerHTML = '<iframe id="f"></iframe>';
    expect(risk("click", ref("#f"), null, null, false).reason).toEqual({ kind: "frame" });
  });

  it("asks before pressing Enter in a focused frame, but not other keys", () => {
    document.body.innerHTML = '<iframe id="f"></iframe>';
    document.querySelector<HTMLIFrameElement>("#f")?.focus();
    expect(risk("press_key", null, null, null, true).reason).toEqual({ kind: "frame" });
    expect(risk("press_key", null, null, null, false).reason).toBeNull();
  });

  it("allows clicking an ordinary button", () => {
    document.body.innerHTML = '<button id="b">次へ</button>';
    expect(risk("click", ref("#b"), null, null, false).reason).toBeNull();
  });

  it("uses the button around a clicked child", () => {
    document.body.innerHTML = '<button><span id="s">Buy now</span></button>';
    expect(risk("click", ref("#s"), null, null, false).reason).toEqual({
      kind: "risky_button",
      label: "Buy now",
    });
  });

  it("checks the whole text of a button, not just the label it shows", () => {
    document.body.innerHTML =
      '<button id="b">Continue with 1 item in your cart and pay $12.99</button>' +
      '<a id="a" aria-label="Delete account">Open the settings for this profile and more</a>';
    expect(risk("click", ref("#b"), null, null, false).reason).toEqual({
      kind: "risky_button",
      label: "Continue with 1 item in your cart and p…",
    });
    expect(risk("click", ref("#a"), null, null, false).reason?.kind).toBe("risky_button");
  });

  it("asks before submitting a form with a password", () => {
    document.body.innerHTML =
      '<form><input id="u"><input type="password"><button type="submit" id="go">Sign in</button></form>';
    expect(risk("click", ref("#go"), null, null, false).reason).toEqual({ kind: "password_form" });
    expect(risk("type", ref("#u"), null, null, true).reason).toEqual({ kind: "password_form" });
  });

  it("asks before submitting a form with card fields", () => {
    document.body.innerHTML =
      '<form><input name="cardnumber"><button id="go">Continue</button></form>';
    expect(risk("click", ref("#go"), null, null, false).reason).toEqual({ kind: "card_form" });
  });

  it("asks before submitting a form whose submit button is risky", () => {
    document.body.innerHTML = '<form><input id="q"><button>支払う</button></form>';
    expect(risk("type", ref("#q"), null, null, true).reason).toEqual({
      kind: "risky_form",
      label: "支払う",
    });
  });

  it("never asks for select_option", () => {
    document.body.innerHTML = '<form><input type="password"><select id="s"></select></form>';
    expect(risk("select_option", ref("#s"), null, null, false).reason).toBeNull();
  });

  it("throws for a ref that is gone (the caller then runs the action, which reports it)", () => {
    expect(() => risk("click", "e999999", null, null, false)).toThrow("no longer on the page");
  });
});
