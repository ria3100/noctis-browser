// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Tab index arithmetic for keyboard tab switching.

/// ⌘9 always selects the last tab, regardless of the tab count.
const LAST_TAB_NUMBER: usize = 9;

/// Zero-based index selected by ⌘`number` among `count` tabs, or `None` if out of range.
#[must_use]
pub fn index_for_number(number: usize, count: usize) -> Option<usize> {
    let index = if number == LAST_TAB_NUMBER {
        count.checked_sub(1)?
    } else {
        number.checked_sub(1)?
    };
    (index < count).then_some(index)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbor {
    Next,
    Previous,
}

/// Index of the tab next to `current`, wrapping around at either end.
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
