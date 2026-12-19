// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Bilingual mode: collects paragraphs not yet translated and installs `globalThis.noctisBilingual`,
// whose apply adds translations below them and restore removes them all. Evaluates to a Collected
// as JSON.
import type { Collected } from "../generated/Collected.ts";

interface State {
  blocks: HTMLElement[];
  apply(start: number, texts: string[]): void;
  restore(): void;
}

declare global {
  var noctisBilingual: State | undefined;
}

const collect = (): string => {
  const initial: State = {
    blocks: [],
    apply(start, texts) {
      texts.forEach((text, i) => {
        const block = this.blocks[start + i];
        if (!block || !block.isConnected) return;
        const line = document.createElement("noctis-translation");
        line.setAttribute("translate", "no");
        line.style.cssText = "display:block;margin-top:0.3em;opacity:0.72;font-size:0.95em;";
        line.textContent = text;
        block.appendChild(line);
      });
    },
    restore() {
      document.querySelectorAll("noctis-translation").forEach((line) => line.remove());
      this.blocks = [];
    },
  };
  const state = (globalThis.noctisBilingual ??= initial);
  state.blocks = [];
  // Paragraph elements that contain no other paragraph.
  const selector =
    "p, li, h1, h2, h3, h4, h5, h6, blockquote, dt, dd, td, th, figcaption, summary, caption";
  const skip =
    "script, style, noscript, template, textarea, code, pre, svg, math, " +
    '[translate="no"], .notranslate, [contenteditable]:not([contenteditable="false"])';
  const texts: string[] = [];
  for (const block of (document.body ?? document.documentElement).querySelectorAll<HTMLElement>(
    selector,
  )) {
    if (
      block.closest(skip) ||
      block.querySelector(selector) ||
      block.querySelector(":scope > noctis-translation")
    ) {
      continue;
    }
    const text = block.innerText.trim().replace(/\s+/g, " ");
    if (!/\p{L}/u.test(text)) continue;
    state.blocks.push(block);
    texts.push(text);
  }
  const collected: Collected = { texts, paragraphs: texts.map((_, i) => i) };
  return JSON.stringify(collected);
};

export default collect();
