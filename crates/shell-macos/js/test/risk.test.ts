// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { beforeEach, describe, expect, it, vi } from "vitest";

import { remember } from "../src/page/refs.ts";
import { isRisky, risk } from "../src/page/risk.ts";

const ref = (selector: string): string => {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`missing ${selector}`);
  return remember(el);
};

beforeEach(() => {
  document.body.innerHTML = "";
});

describe("risk", () => {
  it.each([
    ['<button id="b"><img alt="Delete"></button>', "image alt"],
    [
      '<span id="n">Delete account</span><button id="b" aria-labelledby="n">×</button>',
      "aria-labelledby",
    ],
    ['<label for="b">Place order</label><input type="submit" id="b" value="→">', "label element"],
    ['<input type="image" id="b" alt="Buy now" src="x.png">', "image input"],
    ['<button id="b"><svg><title>Delete</title></svg></button>', "icon title"],
  ])("reads the name of %s (%s)", (html) => {
    document.body.innerHTML = html;
    expect(risk("click", ref("#b"), null, null, false).reason?.kind).toBe("risky_button");
  });

  it("reads text slotted into a control's shadow tree", () => {
    document.body.innerHTML = '<x-button id="b">Delete account</x-button>';
    const host = document.querySelector("#b") as HTMLElement;
    host.attachShadow({ mode: "open" }).innerHTML = '<button id="inner"><slot></slot></button>';
    const inner = host.shadowRoot?.querySelector("button") as HTMLElement;
    expect(risk("click", remember(inner), null, null, false).reason?.kind).toBe("risky_button");
  });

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

  it("asks before Enter in a focused frame when a form is named activeElement", () => {
    document.body.innerHTML = '<form name="activeElement"></form><iframe id="f"></iframe>';
    document.querySelector<HTMLIFrameElement>("#f")?.focus();
    // WebKit returns named forms in place of built-in document members.
    Object.defineProperty(document, "activeElement", {
      configurable: true,
      value: document.querySelector("form"),
    });
    try {
      expect(risk("press_key", null, null, null, true).reason).toEqual({ kind: "frame" });
    } finally {
      Reflect.deleteProperty(document, "activeElement");
    }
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

  it("sees a form's fields when a control is named after a built-in member", () => {
    for (const name of ["elements", "querySelectorAll", "closest", "tagName"]) {
      document.body.innerHTML = `<form><input name="${name}" id="u"><input type="password"><button type="submit" id="go">Sign in</button></form>`;
      // WebKit returns named controls in place of built-in form members.
      const form = document.querySelector("form") as HTMLFormElement;
      Object.defineProperty(form, name, { value: document.querySelector("#u") });
      expect(risk("click", ref("#go"), null, null, false).reason).toEqual({
        kind: "password_form",
      });
      expect(risk("type", ref("#u"), null, null, true).reason).toEqual({
        kind: "password_form",
      });
    }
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

const focus = (selector: string): void => {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`missing ${selector}`);
  el.focus();
};

describe("risk of key presses", () => {
  it("asks before Enter or Space on a focused risky button outside a form", () => {
    document.body.innerHTML = '<button id="d">Delete account</button>';
    focus("#d");
    for (const key of ["Enter", " "]) {
      expect(risk("press_key", null, null, null, false, key).reason).toEqual({
        kind: "risky_button",
        label: "Delete account",
      });
    }
  });

  it("judges the focused submit button, not the form's first one", () => {
    document.body.innerHTML =
      '<form><input id="q"><button id="save">Save</button><button id="buy">Buy now</button></form>';
    focus("#buy");
    expect(risk("press_key", null, null, null, false, "Enter").reason).toEqual({
      kind: "risky_button",
      label: "Buy now",
    });
    focus("#q");
    expect(risk("press_key", null, null, null, false, "Enter").reason).toBeNull();
  });

  it("does not ask for Space in a text field or Enter in a text area", () => {
    document.body.innerHTML =
      '<form><input type="password"><input id="q"><textarea id="t"></textarea><button>Buy</button></form>';
    focus("#q");
    expect(risk("press_key", null, null, null, false, " ").reason).toBeNull();
    focus("#t");
    expect(risk("press_key", null, null, null, false, "Enter").reason).toBeNull();
    expect(risk("press_key", null, null, null, false, "Tab").reason).toBeNull();
  });

  it("treats other names and characters of Enter and Space alike", () => {
    document.body.innerHTML = '<button id="d">Delete account</button>';
    focus("#d");
    for (const key of ["\r", "\n", "Return", "enter", "NumpadEnter", "Spacebar", "space"]) {
      expect({ key, reason: risk("press_key", null, null, null, false, key).reason }).toEqual({
        key,
        reason: { kind: "risky_button", label: "Delete account" },
      });
    }
    expect(risk("press_key", null, null, null, false, "Escape").reason).toBeNull();
  });

  it("judges a line break typed into a one-line field like Enter", () => {
    document.body.innerHTML =
      '<form><input id="q"><textarea id="t"></textarea><button>Buy now</button></form>';
    expect(risk("type", ref("#q"), null, null, false, "Enter").reason).toEqual({
      kind: "risky_form",
      label: "Buy now",
    });
    expect(risk("type", ref("#t"), null, null, false, "Enter").reason).toBeNull();
    expect(risk("type", ref("#q"), null, null, false).reason).toBeNull();
  });

  it("returns the focused element as the target", () => {
    document.body.innerHTML = '<button id="d">Next</button>';
    focus("#d");
    const result = risk("press_key", null, null, null, false, "Enter");
    expect(result.reason).toBeNull();
    expect(result.target).toBe(ref("#d"));
  });
});

describe("risk of clicks", () => {
  it("judges the element a click on a wrapper's ref reaches", () => {
    document.body.innerHTML = '<div id="w"><button id="b" aria-label="Delete">🗑</button></div>';
    const button = document.querySelector("#b");
    const spy = vi.spyOn(Document.prototype, "elementFromPoint").mockReturnValue(button);
    try {
      const result = risk("click", ref("#w"), null, null, false);
      expect(result.reason).toEqual({ kind: "risky_button", label: "🗑 Delete" });
      expect(result.target).toBe(ref("#b"));
    } finally {
      spy.mockRestore();
    }
  });

  it("judges a wrapper around a submit button of a password form", () => {
    document.body.innerHTML =
      '<form><input type="password"><div id="w"><button id="b">Continue</button></div></form>';
    const button = document.querySelector("#b");
    const spy = vi.spyOn(Document.prototype, "elementFromPoint").mockReturnValue(button);
    try {
      expect(risk("click", ref("#w"), null, null, false).reason).toEqual({ kind: "password_form" });
    } finally {
      spy.mockRestore();
    }
  });
});

describe("isRisky", () => {
  it("finds purchase, deletion and cancellation labels", () => {
    for (const label of [
      "Place your order",
      "Check out",
      "Subscribe",
      "Donate",
      "Withdraw",
      "Remove",
      "Deactivate account",
      "Cancel membership",
      "Erase",
      "Empty trash",
      "Mitgliedschaft kündigen",
      "Vider la corbeille",
      "Vaciar papelera",
      "Svuota cestino",
      "Esvaziar lixeira",
      "ゴミ箱を空にする",
      "清空回收站",
      "清空垃圾桶",
      "휴지통 비우기",
    ]) {
      expect({ label, risky: isRisky(label) }).toEqual({ label, risky: true });
    }
  });

  it("normalizes soft hyphens, zero-width characters, width and spacing", () => {
    for (const label of ["De\u00ADlete", "Pur\u200Bchase", "ＤＥＬＥＴＥ", "Place  your\norder"]) {
      expect({ label, risky: isRisky(label) }).toEqual({ label, risky: true });
    }
  });

  it("leaves common harmless labels alone", () => {
    for (const label of [
      "Remove filter",
      "Add to order",
      "Order by",
      "Check out our blog",
      "Eraser",
      "Sort",
      "Next",
      "Save",
    ]) {
      expect({ label, risky: isRisky(label) }).toEqual({ label, risky: false });
    }
  });
});
