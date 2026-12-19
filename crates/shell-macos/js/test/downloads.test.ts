// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import { describe, expect, it } from "vitest";

import type { DownloadsItem } from "../src/generated/DownloadsItem.ts";
import { groupByDay } from "../src/shared/downloads.ts";

const item = (id: number, name: string, day: string, url = ""): DownloadsItem => ({
  id,
  name,
  url,
  status: "",
  day,
  icon: "",
  progress: null,
  running: false,
  paused: false,
  retryable: false,
  available: true,
});

describe("groupByDay", () => {
  const items = [
    item(3, "report.pdf", "Today", "https://example.com/report.pdf"),
    item(2, "photo.jpg", "Today"),
    item(1, "notes.txt", "Yesterday", "https://notes.example.org/a"),
  ];

  it("groups consecutive items by day", () => {
    const groups = groupByDay(items, "");
    expect(groups.map((g) => [g.day, g.items.map((i) => i.id)])).toEqual([
      ["Today", [3, 2]],
      ["Yesterday", [1]],
    ]);
  });

  it("filters by name or source URL, ignoring case", () => {
    expect(groupByDay(items, "PHOTO").flatMap((g) => g.items.map((i) => i.id))).toEqual([2]);
    expect(groupByDay(items, " notes.example ").flatMap((g) => g.items.map((i) => i.id))).toEqual([
      1,
    ]);
    expect(groupByDay(items, "missing")).toEqual([]);
  });
});
