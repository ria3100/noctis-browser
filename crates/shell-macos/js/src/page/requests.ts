// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import type { ActionDone } from "../generated/ActionDone.ts";
import type { Rect } from "../generated/Rect.ts";
import type { UploadFile } from "../generated/UploadFile.ts";
import { redactBody } from "../devtools/analysis.ts";
import { element, target } from "./refs.ts";

/**
 * Fetch with the page's cookies and CORS rules; the body is returned only for text responses, with
 * secret values withheld as in network reads. Without `follow`, a redirect is not followed but
 * reported, since it may lead to another origin.
 */
export const request = async (
  url: string,
  method: string,
  headers: Partial<Record<string, string>>,
  body: string | null,
  max: number,
  follow: boolean,
) => {
  const response = await fetch(new URL(url, location.href).href, {
    method,
    headers: headers as Record<string, string>,
    body: body ?? undefined,
    credentials: "include",
    redirect: follow ? "follow" : "manual",
  });
  if (response.type === "opaqueredirect") return { redirect_blocked: true };
  const type = response.headers.get("content-type") || "";
  const textual =
    !type ||
    /^(text\/|application\/(json|xml|javascript|x-www-form-urlencoded))|\+(json|xml)\b/i.test(type);
  const text =
    method === "HEAD"
      ? ""
      : textual || /html/i.test(type)
        ? redactBody(await response.text(), type)
        : `(binary response: ${type})`;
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

const toFile = (file: UploadFile): File => {
  const bytes = Uint8Array.from(atob(file.data), (c) => c.charCodeAt(0));
  return new File([bytes], file.name, { type: file.type });
};

/** Scrolls the element into view and returns its rect in the viewport. */
export const rect = (ref: string | null, selector: string | null): Rect => {
  const el = target(ref, selector);
  if (!el) throw new Error("give ref or selector");
  el.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "instant" });
  const r = el.getBoundingClientRect();
  // Round outwards so borders on fractional pixels are not cut.
  const x = Math.max(Math.floor(r.left), 0);
  const y = Math.max(Math.floor(r.top), 0);
  const width = Math.min(Math.ceil(r.right), window.innerWidth) - x;
  const height = Math.min(Math.ceil(r.bottom), window.innerHeight) - y;
  if (width <= 0 || height <= 0) throw new Error("the element is not visible");
  return { x, y, width, height };
};

/** Drops a file onto an element, as dragging it from Finder would. */
export const drop = (ref: string, file: UploadFile): ActionDone => {
  const el = element(ref);
  if (el instanceof HTMLInputElement && el.type === "file") return upload(ref, [file]);
  el.scrollIntoView({ block: "center", behavior: "instant" });
  const r = el.getBoundingClientRect();
  const x = r.left + r.width / 2;
  const y = r.top + r.height / 2;
  const data = new DataTransfer();
  data.items.add(toFile(file));
  const send = (type: string) =>
    el.dispatchEvent(
      new DragEvent(type, {
        bubbles: true,
        cancelable: true,
        composed: true,
        clientX: x,
        clientY: y,
        dataTransfer: data,
      }),
    );
  send("dragenter");
  send("dragover");
  const accepted = !send("drop");
  return {
    done: accepted
      ? `dropped ${file.name} on ${ref}`
      : `dropped ${file.name} on ${ref} (the page did not handle the drop)`,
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
  for (const file of files) transfer.items.add(toFile(file));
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
