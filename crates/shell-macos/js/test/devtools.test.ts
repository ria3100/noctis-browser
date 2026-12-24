// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import { redactBody, redactHar, redactHeaders } from "../src/devtools/analysis.ts";

describe("redactHeaders", () => {
  it("withholds credential headers in any case", () => {
    expect(
      redactHeaders({ Authorization: "Bearer x", Cookie: "a=1", "Content-Type": "text/html" }),
    ).toEqual({ Authorization: "(withheld)", Cookie: "(withheld)", "Content-Type": "text/html" });
  });

  it("keeps a missing header list missing", () => {
    expect(redactHeaders(undefined)).toBeUndefined();
  });
});

describe("redactHar", () => {
  it("withholds credential headers and cookies of requests and responses", () => {
    const archive = {
      log: {
        entries: [
          {
            request: {
              headers: [
                { name: "authorization", value: "Bearer x" },
                { name: "Accept", value: "*/*" },
              ],
              cookies: [{ name: "a", value: "1" }],
            },
            response: { headers: [{ name: "Set-Cookie", value: "b=2" }], cookies: [{}] },
          },
        ],
      },
    };
    expect(redactHar(archive).log.entries[0]).toEqual({
      request: {
        headers: [
          { name: "authorization", value: "(withheld)" },
          { name: "Accept", value: "*/*" },
        ],
        cookies: [],
      },
      response: { headers: [{ name: "Set-Cookie", value: "(withheld)" }], cookies: [] },
    });
  });
});

describe("redactBody", () => {
  it("withholds secret JSON fields at any depth", () => {
    expect(
      JSON.parse(redactBody('{"user":"a","password":"p","data":{"access_token":"t","n":1}}')),
    ).toEqual({ user: "a", password: "(withheld)", data: { access_token: "(withheld)", n: 1 } });
  });

  it("withholds secret form fields", () => {
    expect(redactBody("email=a%40b.c&pass=secret")).toBe("email=a%40b.c&pass=%28withheld%29");
  });

  it("leaves other bodies alone", () => {
    expect(redactBody("<p>password</p>")).toBe("<p>password</p>");
    expect(redactBody("q=books&page=2")).toBe("q=books&page=2");
  });
});

describe("redactBody formats", () => {
  it("withholds whole objects and arrays under secret keys, by words", () => {
    const body = JSON.stringify({
      user: { password: "p", password1: "q" },
      tokens: ["a", "b"],
      credentials: { id: 1, key: "k" },
      accessToken: "t",
      keyboard: "qwerty",
      tokenize: true,
      monkey: "m",
    });
    expect(JSON.parse(redactBody(body))).toEqual({
      user: { password: "(withheld)", password1: "(withheld)" },
      tokens: "(withheld)",
      credentials: "(withheld)",
      accessToken: "(withheld)",
      keyboard: "qwerty",
      tokenize: true,
      monkey: "m",
    });
  });

  it("returns JSON without secrets exactly as it came", () => {
    const body = '{\n  "q": "books",\n  "page": 2\n}';
    expect(redactBody(body, "application/json")).toBe(body);
  });

  it("reads JSON behind a script guard", () => {
    const body = ')]}\'\n{"session_id":"s","ok":true}';
    expect(redactBody(body)).toBe(')]}\'\n{"session_id":"(withheld)","ok":true}');
    expect(redactBody('while(1);{"token":"t"}')).toBe('while(1);{"token":"(withheld)"}');
  });

  it("withholds form fields by words", () => {
    expect(
      redactBody("user%5Bpassword%5D=p&keyboard=us", "application/x-www-form-urlencoded"),
    ).toBe("user%5Bpassword%5D=%28withheld%29&keyboard=us");
  });

  it("withholds secret parts of multipart bodies only", () => {
    const body = [
      "--b",
      'Content-Disposition: form-data; name="email"',
      "",
      "a@b.c",
      "--b",
      'Content-Disposition: form-data; name="password"',
      "",
      "hunter2",
      "--b",
      'Content-Disposition: form-data; name="meta"',
      "Content-Type: application/json",
      "",
      '{"api_key":"k"}',
      "--b--",
      "",
    ].join("\r\n");
    const redacted = redactBody(body, "multipart/form-data; boundary=b");
    expect(redacted).toContain("a@b.c");
    expect(redacted).not.toContain("hunter2");
    expect(redacted).toContain('{"api_key":"(withheld)"}');
    const plain = body.replace('name="password"', 'name="note"').replace('"api_key":"k"', '"a":1');
    expect(redactBody(plain, "multipart/form-data; boundary=b")).toBe(plain);
  });

  it("hides secret input values in HTML", () => {
    const html = '<form><input type="password" value="hunter2"><input name="q" value="x"></form>';
    const redacted = redactBody(html, "text/html");
    expect(redacted).not.toContain("hunter2");
    expect(redacted).toContain('value="x"');
  });

  it("withholds unparsed text only when it names secret fields", () => {
    expect(redactBody("password: hunter2\nuser: ann", "text/plain")).toContain("(withheld)");
    expect(redactBody("plain words", "text/plain")).toBe("plain words");
    expect(redactBody("const token = read();", "application/javascript")).toBe(
      "const token = read();",
    );
  });
});

describe("redactHeaders words", () => {
  it("withholds headers by words and keeps development headers", () => {
    expect(
      redactHeaders({
        "X-CSRFToken": "c",
        "x-goog-api-key": "k",
        "X-Amz-Security-Token": "t",
        "Content-Type": "application/json",
        "Cache-Control": "no-cache",
      }),
    ).toEqual({
      "X-CSRFToken": "(withheld)",
      "x-goog-api-key": "(withheld)",
      "X-Amz-Security-Token": "(withheld)",
      "Content-Type": "application/json",
      "Cache-Control": "no-cache",
    });
  });
});
