// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What devtools_events returns of an event's parameters. Values are withheld unless known to be
// harmless; names, URLs, ids and sizes stay.

export const WITHHELD = "(withheld)";
export const BODY_WITHHELD = "(withheld; read bodies with network_response)";

// Headers whose values say nothing about the user or the session.
const HARMLESS_HEADERS = new Set([
  "accept",
  "accept-encoding",
  "accept-language",
  "accept-ranges",
  "access-control-allow-methods",
  "age",
  "cache-control",
  "connection",
  "content-encoding",
  "content-language",
  "content-length",
  "content-type",
  "cross-origin-embedder-policy",
  "cross-origin-opener-policy",
  "cross-origin-resource-policy",
  "date",
  "expires",
  "keep-alive",
  "last-modified",
  "pragma",
  "referrer-policy",
  "sec-fetch-dest",
  "sec-fetch-mode",
  "sec-fetch-site",
  "strict-transport-security",
  "timing-allow-origin",
  "transfer-encoding",
  "vary",
  "x-content-type-options",
  "x-frame-options",
]);

// Network: header maps, bodies (requests, intercepted responses, WebSocket frames) and cookies.
const HEADER_FIELDS = new Set(["headers", "requestHeaders", "responseHeaders"]);
const BODY_FIELDS = new Set(["postData", "payloadData", "body", "content"]);
const COOKIE_FIELDS = new Set(["cookie", "cookies"]);
// DOM and storage: stored values, attribute values and text.
const VALUE_FIELDS = new Set(["value", "newValue", "oldValue", "nodeValue", "characterData"]);

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const harmlessHeaders = (headers: unknown): unknown => {
  if (!isObject(headers)) return WITHHELD;
  return Object.fromEntries(
    Object.entries(headers).map(([name, value]) => [
      name,
      HARMLESS_HEADERS.has(name.toLowerCase()) ? value : WITHHELD,
    ]),
  );
};

// `attributes` of a DOM node: names and values alternate.
const attributeNames = (attributes: unknown): unknown =>
  Array.isArray(attributes)
    ? attributes.map((item, index) => (index % 2 === 0 ? item : WITHHELD))
    : WITHHELD;

const withhold = (value: unknown, network: boolean): unknown => {
  if (Array.isArray(value)) return value.map((item) => withhold(item, network));
  if (!isObject(value)) return value;
  return Object.fromEntries(
    Object.entries(value).map(([key, inner]) => {
      if (COOKIE_FIELDS.has(key)) return [key, WITHHELD];
      if (HEADER_FIELDS.has(key)) return [key, harmlessHeaders(inner)];
      if (network && BODY_FIELDS.has(key)) return [key, BODY_WITHHELD];
      if (!network && VALUE_FIELDS.has(key)) return [key, WITHHELD];
      if (!network && key === "attributes") return [key, attributeNames(inner)];
      return [key, withhold(inner, network)];
    }),
  );
};

// Domains whose events carry page data: Network (headers, bodies, cookies) and DOM and storage
// (attribute values, text, stored values). Other domains' events are returned as they are.
const NETWORK_DOMAINS = new Set(["Network"]);
const VALUE_DOMAINS = new Set(["DOM", "DOMStorage", "IndexedDB", "Database"]);

export const eventParams = (method: string, params: unknown): unknown => {
  const [domain = ""] = method.split(".");
  if (NETWORK_DOMAINS.has(domain)) return withhold(params, true);
  if (VALUE_DOMAINS.has(domain)) return withhold(params, false);
  return params;
};
