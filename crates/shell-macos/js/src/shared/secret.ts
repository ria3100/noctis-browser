// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Secret fields and names: values that are never returned to the agent (passwords, card numbers,
// security codes and expiry dates, one-time codes) and the names that mark them in forms, bodies
// and headers. Names are compared by words, split at brackets, dots, underscores, hyphens, digits
// and case changes, so `user[password]`, `password1` and `accessToken` match while `keyboard`,
// `tokenize` and `monkey` do not.

export const WITHHELD = "(withheld)";
export const HIDDEN = "(hidden)";

export type SecretKind = "password" | "card" | "code";

const SECRET_AUTOCOMPLETE: Record<string, SecretKind> = {
  "current-password": "password",
  "new-password": "password",
  "one-time-code": "code",
  "cc-number": "card",
  "cc-csc": "card",
  "cc-exp": "card",
  "cc-exp-month": "card",
  "cc-exp-year": "card",
};

/** The words of a name: `user[newPassword2]` gives user, new, password, 2. */
export const nameWords = (name: string): string[] =>
  name
    .normalize("NFKC")
    .replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2")
    .replace(/(\p{Lu}+)(\p{Lu}\p{Ll})/gu, "$1 $2")
    .replace(/(\p{L})(\p{N})/gu, "$1 $2")
    .replace(/(\p{N})(\p{L})/gu, "$1 $2")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);

const FIELD_WORDS: Record<string, SecretKind> = {
  password: "password",
  passwd: "password",
  passphrase: "password",
  pwd: "password",
  pass: "password",
  pin: "password",
  pincode: "password",
  passcode: "code",
  otp: "code",
  totp: "code",
  cvc: "card",
  cvv: "card",
  csc: "card",
  cardnumber: "card",
  cardnum: "card",
  ccnumber: "card",
  ccnum: "card",
  ccexp: "card",
  cardexpiry: "card",
  expmonth: "card",
  expyear: "card",
};
// A first word, the words that make it a secret when they follow it, and the kind.
const FIELD_PAIRS: [string, string[], SecretKind][] = [
  ["card", ["number", "num", "no", "exp", "expiry", "expiration", "cvc", "cvv", "code"], "card"],
  ["cc", ["number", "num", "exp", "expiry", "expiration", "csc", "cvc", "cvv"], "card"],
  ["exp", ["month", "year", "date"], "card"],
  ["expiry", ["month", "year", "date"], "card"],
  ["expiration", ["month", "year", "date"], "card"],
  ["security", ["code"], "card"],
  ["one", ["time"], "code"],
  ["verification", ["code"], "code"],
];

// Secret words written together with others in one word (`userpassword`, `smsotp`, `txtcvv`).
const FIELD_PARTS: [RegExp, SecretKind][] = [
  [/passw(or)?d|passphrase|pwd|pass$/, "password"],
  [/card(num|no|exp)|creditcard|ccnum|ccexp|cvv|cvc|securitycode/, "card"],
  [/^otp|otp$|onetime|verificationcode|passcode/, "code"],
];
// Ordinary words that contain the parts above.
const ORDINARY_WORDS = new Set([
  "bypass",
  "compass",
  "encompass",
  "overpass",
  "underpass",
  "surpass",
  "trespass",
  "impass",
]);

const partKind = (word: string): SecretKind | null =>
  ORDINARY_WORDS.has(word) ? null : (FIELD_PARTS.find(([part]) => part.test(word))?.[1] ?? null);

/** The kind of secret a form field's name or id marks, if any. */
export const secretNameKind = (name: string): SecretKind | null => {
  const words = nameWords(name);
  // A field named just "card" holds the card number.
  if (words.length === 1 && words[0] === "card") return "card";
  for (const [index, word] of words.entries()) {
    const single = FIELD_WORDS[word];
    if (single) return single;
    const next = words[index + 1];
    const pair =
      next === undefined
        ? undefined
        : FIELD_PAIRS.find(([first, seconds]) => first === word && seconds.includes(next));
    if (pair) return pair[2];
  }
  for (const word of words) {
    const kind = partKind(word);
    if (kind) return kind;
  }
  return null;
};

// Body keys: the field names above plus tokens, keys and sessions.
const KEY_WORDS = new Set([
  "secret",
  "secrets",
  "token",
  "tokens",
  "credential",
  "credentials",
  "apikey",
  "apikeys",
  "accesstoken",
  "refreshtoken",
  "idtoken",
  "authtoken",
  "csrftoken",
  "xsrftoken",
  "sessionid",
  "sessiontoken",
  "clientsecret",
  "privatekey",
  "signature",
  "csrf",
  "xsrf",
  "authorization",
]);
const KEY_PAIRS: [string, string[]][] = [
  ["api", ["key", "keys"]],
  ["private", ["key"]],
  ["secret", ["key"]],
  ["access", ["key"]],
  ["signing", ["key"]],
  ["session", ["id", "key", "token"]],
  ["auth", ["code", "key"]],
];

/** Whether a JSON key or form field name holds a secret; its whole value is withheld. */
// Key words written together with others (`usertoken`, `secretkey`), and ordinary words with them.
const KEY_PARTS =
  /token|secret|apikey|accesskey|privatekey|sessionid|sessionkey|csrf|xsrf|credential/;
const ORDINARY_KEY = /tokeni[sz]|secretar/;

export const isSecretKey = (name: string): boolean => {
  if (secretNameKind(name)) return true;
  const words = nameWords(name);
  return words.some((word, index) => {
    if (KEY_WORDS.has(word)) return true;
    if (KEY_PARTS.test(word) && !ORDINARY_KEY.test(word)) return true;
    const next = words[index + 1];
    return (
      next !== undefined &&
      KEY_PAIRS.some(([first, seconds]) => first === word && seconds.includes(next))
    );
  });
};

// Header names: these words in a name, also run together with others (`x-csrftoken`, `apikey`).
const HEADER_WORD =
  /^(auth|csrf|xsrf|session|cookie|secret|signature|credential|token)|(token|key|secret|session|cookie|signature|credentials?|auth)$/;

/** Whether a request or response header may carry a credential. */
export const isCredentialHeader = (name: string): boolean =>
  nameWords(name).some((word) => word !== "authority" && HEADER_WORD.test(word));

// Inputs that have been password fields, so that a "show password" toggle does not reveal them.
// A field switched before the first agent call that has no other secret mark is not known.
const formerPasswords = new WeakSet<Element>();
let watched: Document | null = null;

const watch = (doc: Document): void => {
  if (watched === doc || typeof MutationObserver === "undefined" || !doc.documentElement) return;
  watched = doc;
  for (const input of doc.querySelectorAll("input")) {
    if (input.type === "password") formerPasswords.add(input);
  }
  new MutationObserver((records) => {
    for (const record of records) {
      if (record.oldValue?.toLowerCase() === "password") {
        formerPasswords.add(record.target as Element);
      }
    }
  }).observe(doc.documentElement, {
    attributes: true,
    attributeFilter: ["type"],
    attributeOldValue: true,
    subtree: true,
  });
};

/** Starts remembering the page's password fields, so that they stay secret if shown as text. */
export const watchPasswordFields = (): void => {
  if (typeof document !== "undefined") watch(document);
};

/** The kind of secret a form field holds, judged by its type, autocomplete and name. */
export const secretKind = (el: Element): SecretKind | null => {
  if (!(el instanceof HTMLInputElement)) return null;
  if (el.ownerDocument === document) watch(document);
  if (el.type === "password") {
    formerPasswords.add(el);
    return "password";
  }
  if (formerPasswords.has(el)) return "password";
  for (const token of (el.getAttribute("autocomplete") || "").toLowerCase().split(/\s+/)) {
    const kind = SECRET_AUTOCOMPLETE[token];
    if (kind) return kind;
  }
  return secretNameKind(el.name) ?? secretNameKind(el.id);
};

export const isSecretField = (el: Element): el is HTMLInputElement => secretKind(el) !== null;

/** outerHTML with the value attribute of secret fields replaced. */
export const safeOuterHTML = (el: Element): string => {
  const inputs = (root: Element): HTMLInputElement[] =>
    root instanceof HTMLInputElement ? [root] : Array.from(root.querySelectorAll("input"));
  const original = inputs(el);
  if (!original.some((i) => isSecretField(i) && i.hasAttribute("value"))) return el.outerHTML;
  const copy = el.cloneNode(true) as Element;
  const copied = inputs(copy);
  original.forEach((input, index) => {
    if (isSecretField(input)) copied[index]?.setAttribute("value", HIDDEN);
  });
  return copy.outerHTML;
};

const HTML_START =
  /^\s*(<!--[\s\S]*?-->\s*)*<(!doctype|html|head|body|form|input|div|span|meta|title|link|script|style|table|main|section|header|nav|p)[\s>/]/i;

/** Whether a text body is HTML, by its MIME type or how it starts. */
export const isHtml = (text: string, mimeType = ""): boolean =>
  /\bhtml\b/i.test(mimeType) || HTML_START.test(text.replace(/^\uFEFF/, ""));

/**
 * HTML text with the value attribute of secret fields replaced. DOMParser builds an inert
 * document: its scripts do not run and its images do not load. Text without such values comes
 * back unchanged.
 */
export const safeHtmlSource = (text: string): string => {
  if (!/<input/i.test(text) || typeof DOMParser === "undefined") return text;
  const doc = new DOMParser().parseFromString(text, "text/html");
  const secrets = Array.from(doc.querySelectorAll("input")).filter(
    (input) => input.hasAttribute("value") && isSecretField(input),
  );
  if (secrets.length === 0) return text;
  for (const input of secrets) input.setAttribute("value", HIDDEN);
  const d = doc.doctype;
  const doctype = d
    ? `<!DOCTYPE ${d.name}${d.publicId ? ` PUBLIC "${d.publicId}"` : ""}${d.systemId ? ` "${d.systemId}"` : ""}>\n`
    : "";
  return doctype + doc.documentElement.outerHTML;
};

/**
 * The selector as CSS reads it outside strings: comments removed and escapes (`\76 alue`, `\v`)
 * decoded, which could hide an attribute name. Strings are kept as written, so comment markers or
 * escapes inside them do not shift what counts as code. An escaped quote outside a string stays
 * a plain character.
 */
const decodeCss = (selector: string): string => {
  let out = "";
  let quote: string | null = null;
  let i = 0;
  while (i < selector.length) {
    const c = selector.charAt(i);
    if (quote) {
      if (c === "\\") {
        out += selector.slice(i, i + 2);
        i += 2;
        continue;
      }
      // A line break ends a string as well (CSS then rejects the selector).
      if (c === quote || c === "\n") quote = null;
      out += c;
      i += 1;
    } else if (c === '"' || c === "'") {
      quote = c;
      out += c;
      i += 1;
    } else if (selector.startsWith("/*", i)) {
      const end = selector.indexOf("*/", i + 2);
      i = end < 0 ? selector.length : end + 2;
    } else if (c === "\\") {
      const hex = /^[0-9a-f]{1,6}\s?/i.exec(selector.slice(i + 1, i + 8));
      if (hex) {
        const code = Number.parseInt(hex[0], 16);
        const decoded = String.fromCodePoint(Math.min(code, 0x10ffff) || 0xfffd);
        // A decoded quote is part of a name, not the start of a string.
        out += decoded === '"' || decoded === "'" ? "_" : decoded;
        i += 1 + hex[0].length;
      } else {
        const next = selector.charAt(i + 1);
        out += next === '"' || next === "'" ? "_" : next;
        i += 2;
      }
    } else {
      out += c;
      i += 1;
    }
  }
  return out;
};

/** Whether a selector tests the value attribute. */
export const testsValueAttribute = (selector: string): boolean =>
  /\[\s*(?:[\w*-]*\|)?value\s*(?:[~|^$*]?=|\])/i.test(decodeCss(selector));

/**
 * Refuses a selector that tests the value attribute on a page where a secret field has one: its
 * matches, their count or a `:has` around them would tell the value.
 */
export const checkSelector = (selector: string, root: ParentNode = document): void => {
  if (!testsValueAttribute(selector)) return;
  if (Array.from(root.querySelectorAll("input[value]")).some(isSecretField)) {
    throw new Error(
      "selectors that test the value attribute cannot be used on this page, which has password, card or one-time-code fields; select by other attributes",
    );
  }
};
