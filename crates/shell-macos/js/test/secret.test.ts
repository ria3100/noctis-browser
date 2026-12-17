// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import { isSecretField, safeOuterHTML } from "../src/shared/secret.ts";

const parse = (html: string): Element => {
  document.body.innerHTML = html;
  const el = document.body.firstElementChild;
  if (!el) throw new Error("no element");
  return el;
};

describe("isSecretField", () => {
  it.each([
    '<input type="password">',
    '<input autocomplete="current-password">',
    '<input autocomplete="billing cc-number">',
    '<input autocomplete="one-time-code">',
    '<input name="cardNumber">',
    '<input id="cvv">',
    '<input name="security_code">',
    '<input name="otp">',
  ])("treats %s as secret", (html) => {
    expect(isSecretField(parse(html))).toBe(true);
  });

  it.each([
    '<input type="text" name="email">',
    '<input autocomplete="username">',
    '<input name="cardholder">',
    '<textarea name="cvv"></textarea>',
    "<div></div>",
  ])("treats %s as not secret", (html) => {
    expect(isSecretField(parse(html))).toBe(false);
  });
});

describe("safeOuterHTML", () => {
  it("hides the value attribute of secret fields", () => {
    const form = parse(
      '<form><input name="user" value="alice"><input type="password" value="hunter2"></form>',
    );
    const html = safeOuterHTML(form);
    expect(html).toContain('value="alice"');
    expect(html).toContain('value="(hidden)"');
    expect(html).not.toContain("hunter2");
  });

  it("hides the value of a secret field itself", () => {
    const html = safeOuterHTML(parse('<input name="cvc" value="123">'));
    expect(html).not.toContain("123");
  });

  it("leaves the page unchanged", () => {
    const input = parse('<input type="password" value="hunter2">');
    safeOuterHTML(input);
    expect(input.getAttribute("value")).toBe("hunter2");
  });

  it("returns outerHTML as is without secret values", () => {
    const form = parse('<form><input type="password"><input value="x"></form>');
    expect(safeOuterHTML(form)).toBe(form.outerHTML);
  });
});
