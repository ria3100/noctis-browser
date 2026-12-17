// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Replace mode: collects text nodes to translate and installs `globalThis.noctisTranslation`,
// whose apply/restore Rust calls later. Evaluates to a Collected as JSON.
import type { Collected } from "../generated/Collected.ts";

interface State {
  nodes: Text[];
  originals: Map<Text, string>;
  apply(start: number, texts: string[]): void;
  restore(): void;
}

declare global {
  var noctisTranslation: State | undefined;
}

const collect = (): string => {
  const initial: State = {
    nodes: [],
    originals: new Map(),
    apply(start, texts) {
      texts.forEach((text, i) => {
        const node = this.nodes[start + i];
        if (!node || !node.isConnected) return;
        if (!this.originals.has(node)) this.originals.set(node, node.data);
        // Keep leading and trailing whitespace.
        const [, lead = "", trail = ""] = node.data.match(/^(\s*)[\s\S]*?(\s*)$/) ?? [];
        node.data = lead + text + trail;
      });
    },
    restore() {
      for (const [node, text] of this.originals) node.data = text;
      this.originals.clear();
      this.nodes = [];
    },
  };
  const state = (globalThis.noctisTranslation ??= initial);
  // Elements not translated (code, inputs, translate="no", etc.).
  const skip =
    "script, style, noscript, template, textarea, code, pre, kbd, samp, var, svg, math, " +
    '[translate="no"], .notranslate, [contenteditable]:not([contenteditable="false"])';
  const walker = document.createTreeWalker(
    document.body ?? document.documentElement,
    NodeFilter.SHOW_TEXT,
    {
      acceptNode: (node: Text) =>
        !/\p{L}/u.test(node.data) || state.originals.has(node) || node.parentElement?.closest(skip)
          ? NodeFilter.FILTER_REJECT
          : NodeFilter.FILTER_ACCEPT,
    },
  );
  state.nodes = [];
  const texts: string[] = [];
  // Paragraph index per text node: the nearest ancestor outside inline elements such as bold or links.
  const paragraphs: number[] = [];
  const blockIds = new Map<Element | null, number>();
  const blockOf = (node: Text): number => {
    let element = node.parentElement;
    while (
      element &&
      element.parentElement &&
      getComputedStyle(element).display.startsWith("inline")
    ) {
      element = element.parentElement;
    }
    if (!blockIds.has(element)) blockIds.set(element, blockIds.size);
    return blockIds.get(element) ?? 0;
  };
  while (walker.nextNode()) {
    const node = walker.currentNode as Text;
    state.nodes.push(node);
    texts.push(node.data.trim().replace(/\s+/g, " "));
    paragraphs.push(blockOf(node));
  }
  const collected: Collected = { texts, paragraphs };
  return JSON.stringify(collected);
};

export default collect();
