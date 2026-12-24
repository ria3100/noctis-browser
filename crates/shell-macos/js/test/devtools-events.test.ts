// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import { BODY_WITHHELD, WITHHELD, eventParams } from "../src/devtools/events.ts";

describe("eventParams", () => {
  it("keeps only harmless header values of network events", () => {
    const params = {
      requestId: "1",
      request: {
        url: "https://example.com/api",
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Session": "abc", Authorization: "x" },
        postData: '{"note":"hi"}',
      },
    };
    expect(eventParams("Network.requestWillBeSent", params)).toEqual({
      requestId: "1",
      request: {
        url: "https://example.com/api",
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Session": WITHHELD,
          Authorization: WITHHELD,
        },
        postData: BODY_WITHHELD,
      },
    });
  });

  it("withholds response headers, timing headers, WebSocket frames and cookies", () => {
    expect(
      eventParams("Network.responseReceived", {
        response: {
          status: 200,
          headers: { "set-cookie": "a=1", "Cache-Control": "no-store" },
          requestHeaders: { Cookie: "a=1" },
        },
      }),
    ).toEqual({
      response: {
        status: 200,
        headers: { "set-cookie": WITHHELD, "Cache-Control": "no-store" },
        requestHeaders: { Cookie: WITHHELD },
      },
    });
    expect(
      eventParams("Network.webSocketFrameReceived", {
        response: { opcode: 1, payloadData: "token=1", payloadLength: 7 },
      }),
    ).toEqual({ response: { opcode: 1, payloadData: BODY_WITHHELD, payloadLength: 7 } });
    expect(
      eventParams("Network.loadingFinished", { metrics: { requestHeaders: { a: "b" } } }),
    ).toEqual({ metrics: { requestHeaders: { a: WITHHELD } } });
    expect(eventParams("Network.x", { cookies: [{ name: "a", value: "1" }] })).toEqual({
      cookies: WITHHELD,
    });
  });

  it("withholds stored values and attribute values but keeps names", () => {
    expect(
      eventParams("DOMStorage.domStorageItemUpdated", {
        storageId: { securityOrigin: "https://example.com", isLocalStorage: true },
        key: "session",
        oldValue: "a",
        newValue: "b",
      }),
    ).toEqual({
      storageId: { securityOrigin: "https://example.com", isLocalStorage: true },
      key: "session",
      oldValue: WITHHELD,
      newValue: WITHHELD,
    });
    expect(eventParams("DOM.attributeModified", { nodeId: 3, name: "value", value: "x" })).toEqual({
      nodeId: 3,
      name: "value",
      value: WITHHELD,
    });
    expect(
      eventParams("DOM.setChildNodes", {
        parentId: 1,
        nodes: [
          {
            nodeId: 2,
            nodeName: "INPUT",
            attributes: ["type", "hidden", "value", "csrf"],
            children: [{ nodeId: 4, nodeName: "#text", nodeValue: "secret" }],
          },
        ],
      }),
    ).toEqual({
      parentId: 1,
      nodes: [
        {
          nodeId: 2,
          nodeName: "INPUT",
          attributes: ["type", WITHHELD, "value", WITHHELD],
          children: [{ nodeId: 4, nodeName: "#text", nodeValue: WITHHELD }],
        },
      ],
    });
    expect(eventParams("DOM.characterDataModified", { nodeId: 4, characterData: "t" })).toEqual({
      nodeId: 4,
      characterData: WITHHELD,
    });
  });

  it("returns other domains' events as they are", () => {
    const params = { message: { text: "log", parameters: [{ type: "string", value: "v" }] } };
    expect(eventParams("Console.messageAdded", params)).toBe(params);
  });
});
