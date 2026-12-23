// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A short sample of a page's text, enough to tell its language. Reads text nodes only, so it
// lays nothing out, and stops as soon as the sample is long enough.

const SKIPPED =
  "script, style, noscript, template, textarea, code, pre, kbd, samp, var, svg, math, " +
  '[translate="no"], .notranslate, [hidden], [aria-hidden="true"]';

export const textSample = (root: Node | null, limit: number): string => {
  if (!root) return "";
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (node: Text) =>
      !/\p{L}/u.test(node.data) || node.parentElement?.closest(SKIPPED)
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT,
  });
  let sample = "";
  while (sample.length < limit && walker.nextNode()) {
    sample += `${walker.currentNode.nodeValue?.trim().replace(/\s+/g, " ") ?? ""}\n`;
  }
  return sample.slice(0, limit);
};
