// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Geometry the app uses to place a frame's points in the top-level viewport.
import type { FrameBox } from "../generated/FrameBox.ts";
import type { FrameBoxes } from "../generated/FrameBoxes.ts";
import type { FrameSize } from "../generated/FrameSize.ts";

export const frameSize = (): FrameSize => ({
  width: window.innerWidth,
  height: window.innerHeight,
  url: location.href,
});

const frameOwners = (root: Document | ShadowRoot, found: Element[]): Element[] => {
  for (const el of root.querySelectorAll("*")) {
    if (el instanceof HTMLIFrameElement || el instanceof HTMLFrameElement) found.push(el);
    if (el.shadowRoot) frameOwners(el.shadowRoot, found);
  }
  return found;
};

/** The content boxes of the frame elements in this document, in viewport CSS pixels. */
export const frameBoxes = (): FrameBoxes => ({
  viewport: window.innerWidth,
  frames: frameOwners(document, []).map((el): FrameBox => {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    const left = el.clientLeft + parseFloat(style.paddingLeft);
    const top = el.clientTop + parseFloat(style.paddingTop);
    return {
      x: rect.left + left,
      y: rect.top + top,
      width: el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
      height: el.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom),
      src: (el as HTMLIFrameElement).src || "",
    };
  }),
});
