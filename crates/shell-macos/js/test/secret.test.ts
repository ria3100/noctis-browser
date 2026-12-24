// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import {
  checkSelector,
  isCredentialHeader,
  isSecretField,
  isSecretKey,
  nameWords,
  safeHtmlSource,
  safeOuterHTML,
  secretNameKind,
  testsValueAttribute,
} from "../src/shared/secret.ts";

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

describe("secret names", () => {
  it("splits names into words", () => {
    expect(nameWords("user[newPassword2]")).toEqual(["user", "new", "password", "2"]);
    expect(nameWords("API_KEY.value")).toEqual(["api", "key", "value"]);
  });

  it.each([
    "password",
    "user[password]",
    "password1",
    "passwd",
    "passphrase",
    "pwd",
    "pin",
    "cc-exp",
    "card_expiry",
    "expMonth",
    "exp-year",
    "cvv",
    "accessToken",
    "access_token",
    "apiKey",
    "x_api_key",
    "client_secret",
    "sessionId",
    "csrfToken",
    "credentials",
  ])("withholds %s", (name) => {
    expect({ name, secret: isSecretKey(name) }).toEqual({ name, secret: true });
  });

  it.each([
    "keyboard",
    "tokenize",
    "monkey",
    "passenger",
    "compass",
    "pinterest",
    "expires",
    "email",
    "q",
  ])("keeps %s", (name) => {
    expect({ name, secret: isSecretKey(name) }).toEqual({ name, secret: false });
  });

  it.each([
    "Authorization",
    "Proxy-Authorization",
    "Cookie",
    "Set-Cookie",
    "X-API-Key",
    "x-goog-api-key",
    "apikey",
    "X-CSRFToken",
    "X-XSRF-TOKEN",
    "X-Session-Id",
    "X-Amz-Signature",
    "X-Auth",
    "X-Client-Secret",
  ])("withholds the %s header", (name) => {
    expect({ name, secret: isCredentialHeader(name) }).toEqual({ name, secret: true });
  });

  it.each([
    "Content-Type",
    "Cache-Control",
    "Accept",
    "User-Agent",
    "ETag",
    "Keep-Alive",
    ":authority",
  ])("keeps the %s header", (name) => {
    expect({ name, secret: isCredentialHeader(name) }).toEqual({ name, secret: false });
  });
});

describe("secret fields", () => {
  it("keeps a password field secret after it is shown as text", () => {
    const input = parse('<input type="password" id="p">') as HTMLInputElement;
    expect(isSecretField(input)).toBe(true);
    input.type = "text";
    expect(isSecretField(input)).toBe(true);
  });

  it("marks PIN and expiry fields", () => {
    expect(isSecretField(parse('<input name="pin">'))).toBe(true);
    expect(isSecretField(parse('<input name="card[exp_month]">'))).toBe(true);
    expect(isSecretField(parse('<input name="search">'))).toBe(false);
  });
});

describe("safeHtmlSource", () => {
  it("hides secret values without running scripts", () => {
    const text =
      '<!DOCTYPE html><html><head><script>window.ran = true</script></head><body><form><input name="user" value="ann"><input type="password" value="hunter2"><img src="x" onerror="window.ran = true"></form></body></html>';
    const masked = safeHtmlSource(text);
    expect(masked).not.toContain("hunter2");
    expect(masked).toContain('value="ann"');
    expect(masked.startsWith("<!DOCTYPE html>")).toBe(true);
    expect((window as { ran?: boolean }).ran).toBeUndefined();
  });

  it("returns the text unchanged when there are no secret values", () => {
    const text = '<html>\n  <body><input name="q" value="x"></body>\n</html>';
    expect(safeHtmlSource(text)).toBe(text);
  });
});

describe("checkSelector", () => {
  it("refuses value tests where a secret field has a value", () => {
    document.body.innerHTML = '<input type="password" value="hunter2"><input name="q" value="x">';
    for (const selector of [
      '[value^="h"]',
      'input[type=password][value*="u"]',
      'form:has([value$="2"])',
      ':is([value="hunter2"])',
      '[\\76 alue^="h"]',
      '[va\\lue^="h"]',
      "[/**/value]",
      "[ VALUE ]",
    ]) {
      expect(() => checkSelector(selector)).toThrow("value attribute");
    }
    expect(() => checkSelector('input[name="q"]')).not.toThrow();
  });

  it("allows value tests where no secret field has a value", () => {
    document.body.innerHTML = '<input type="password"><input name="q" value="x">';
    expect(() => checkSelector('[value="x"]')).not.toThrow();
  });
});

describe("secret words written together", () => {
  it.each([
    "userpassword",
    "newpassword",
    "loginpass",
    "creditcardnumber",
    "securitycode",
    "otpcode",
    "smsotp",
    "txtcvv",
    "usertoken",
    "secretkey",
    "tokenvalue",
    "oldpwd",
  ])("withholds the key %s", (name) => {
    expect({ name, secret: isSecretKey(name) }).toEqual({ name, secret: true });
  });

  it.each([
    "creditcardnumber",
    "securitycode",
    "verificationcode",
    "onetimecode",
    "otpcode",
    "smsotp",
    "txtcvv",
    "oldpwd",
  ])("marks the field %s", (name) => {
    expect({ name, kind: secretNameKind(name) !== null }).toEqual({ name, kind: true });
  });

  it.each([
    "keyboard",
    "tokenize",
    "tokenizer",
    "monkey",
    "compass",
    "bypass",
    "passenger",
    "shipping",
    "spinner",
    "pinterest",
    "secretary",
    "footprint",
  ])("keeps %s", (name) => {
    expect({ name, secret: isSecretKey(name) }).toEqual({ name, secret: false });
  });
});

describe("checkSelector strings", () => {
  it("is not misled by comment markers or escapes inside strings", () => {
    document.body.innerHTML = '<input type="password" value="hunter2">';
    for (const selector of [
      'input:not([x="/*"])[value^="a"]:not([y="*/"])',
      "input:not([x='/*'])[value^='a']:not([y='*/'])",
      'input:not([x="/*"])[/**/value^="a"]',
      'input[x="\\"/*"][value^="a"]',
      'input[x="a\\\\"][value^="a"]',
      'input[x="\\22"][value^="a"]',
      'input\\"[value^="a"]',
    ]) {
      expect({ selector, refused: testsValueAttribute(selector) }).toEqual({
        selector,
        refused: true,
      });
    }
    expect(testsValueAttribute('input[x="/*"][name="q"]')).toBe(false);
  });
});
