// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import type { ActionDone } from "../generated/ActionDone.ts";
import type { UploadFile } from "../generated/UploadFile.ts";
import { element } from "./refs.ts";

/** Fetch with the page's cookies and CORS rules; the body is returned only for text responses. */
export const request = async (
  url: string,
  method: string,
  headers: Partial<Record<string, string>>,
  body: string | null,
  max: number,
) => {
  const response = await fetch(new URL(url, location.href).href, {
    method,
    headers: headers as Record<string, string>,
    body: body ?? undefined,
    credentials: "include",
    redirect: "follow",
  });
  const type = response.headers.get("content-type") || "";
  const textual =
    !type ||
    /^(text\/|application\/(json|xml|javascript|x-www-form-urlencoded))|\+(json|xml)\b/i.test(type);
  const text =
    method === "HEAD" ? "" : textual ? await response.text() : `(binary response: ${type})`;
  return {
    status: response.status,
    status_text: response.statusText,
    url: response.url,
    redirected: response.redirected,
    content_type: type,
    body: text.slice(0, max),
    truncated: text.length > max,
  };
};

/** Sets a file input as if the user picked the files. */
export const upload = (ref: string, files: UploadFile[]): ActionDone => {
  const el = element(ref);
  if (!(el instanceof HTMLInputElement) || el.type !== "file") {
    throw new Error(`${ref} is not a file input`);
  }
  if (files.length > 1 && !el.multiple) throw new Error(`${ref} accepts only one file`);
  const transfer = new DataTransfer();
  for (const file of files) {
    const bytes = Uint8Array.from(atob(file.data), (c) => c.charCodeAt(0));
    transfer.items.add(new File([bytes], file.name, { type: file.type }));
  }
  el.files = transfer.files;
  el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
  return { done: `attached ${files.map((f) => f.name).join(", ")} to ${ref}` };
};

/** Resolves once DOM changes stop for `quietMs`, or after `maxMs`. */
export const settle = (quietMs = 150, maxMs = 2000): Promise<boolean> =>
  new Promise((resolve) => {
    let timer: ReturnType<typeof setTimeout>;
    const finish = () => {
      observer.disconnect();
      clearTimeout(timer);
      clearTimeout(limit);
      resolve(true);
    };
    const observer = new MutationObserver(() => {
      clearTimeout(timer);
      timer = setTimeout(finish, quietMs);
    });
    observer.observe(document, {
      subtree: true,
      childList: true,
      attributes: true,
      characterData: true,
    });
    timer = setTimeout(finish, quietMs);
    const limit = setTimeout(finish, maxMs);
  });
