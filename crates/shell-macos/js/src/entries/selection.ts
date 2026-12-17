// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Evaluates to the selected text and its rect as JSON, or null when nothing is selected.
import type { Selection as SelectionInfo } from "../generated/Selection.ts";

const selection = (): string | null => {
  const s = window.getSelection();
  if (!s || s.isCollapsed || s.rangeCount === 0) return null;
  const r = s.getRangeAt(0).getBoundingClientRect();
  const info: SelectionInfo = { text: String(s), x: r.left, y: r.top, w: r.width, h: r.height };
  return JSON.stringify(info);
};

export default selection();
