// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import type { DownloadsItem } from "../generated/DownloadsItem.ts";

export interface DayGroup {
  day: string;
  items: DownloadsItem[];
}

/** Items whose name or source URL contains `query` (case-insensitive), grouped by consecutive day. */
export const groupByDay = (items: DownloadsItem[], query: string): DayGroup[] => {
  const needle = query.trim().toLowerCase();
  const groups: DayGroup[] = [];
  for (const item of items) {
    if (
      needle &&
      !item.name.toLowerCase().includes(needle) &&
      !item.url.toLowerCase().includes(needle)
    ) {
      continue;
    }
    const last = groups.at(-1);
    if (last?.day === item.day) {
      last.items.push(item);
    } else {
      groups.push({ day: item.day, items: [item] });
    }
  }
  return groups;
};
