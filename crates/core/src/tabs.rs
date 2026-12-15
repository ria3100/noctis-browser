// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブの並びの中の位置の計算（キーボードでのタブの切り替え）。

/// ⌘9 は、タブの数によらず最後のタブを選ぶ（Safari と同じ）
const LAST_TAB_NUMBER: usize = 9;

/// ⌘1〜⌘9 の `number` で選ぶタブの位置（0 から）。`count` 個のタブにその位置がなければ None
#[must_use]
pub fn index_for_number(number: usize, count: usize) -> Option<usize> {
    let index = if number == LAST_TAB_NUMBER {
        count.checked_sub(1)?
    } else {
        number.checked_sub(1)?
    };
    (index < count).then_some(index)
}

/// 次のタブか前のタブか
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbor {
    Next,
    Previous,
}

/// `count` 個のタブで `current` 番目（0 から）の隣のタブの位置。端からは反対の端に回る
#[must_use]
pub fn neighbor_index(current: usize, count: usize, neighbor: Neighbor) -> Option<usize> {
    if current >= count {
        return None;
    }
    Some(match neighbor {
        Neighbor::Next => (current + 1) % count,
        Neighbor::Previous => current.checked_sub(1).unwrap_or(count - 1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_selects_tab() {
        assert_eq!(index_for_number(1, 3), Some(0));
        assert_eq!(index_for_number(3, 3), Some(2));
        assert_eq!(index_for_number(4, 3), None);
        assert_eq!(index_for_number(0, 3), None);
    }

    #[test]
    fn nine_selects_last_tab() {
        assert_eq!(index_for_number(9, 3), Some(2));
        assert_eq!(index_for_number(9, 12), Some(11));
        assert_eq!(index_for_number(9, 0), None);
    }

    #[test]
    fn neighbors_wrap_around() {
        assert_eq!(neighbor_index(0, 3, Neighbor::Next), Some(1));
        assert_eq!(neighbor_index(2, 3, Neighbor::Next), Some(0));
        assert_eq!(neighbor_index(0, 3, Neighbor::Previous), Some(2));
        assert_eq!(neighbor_index(0, 1, Neighbor::Next), Some(0));
        assert_eq!(neighbor_index(0, 0, Neighbor::Next), None);
    }
}
