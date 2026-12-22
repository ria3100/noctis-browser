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
