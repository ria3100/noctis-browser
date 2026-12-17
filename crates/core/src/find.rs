// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Selected match index for find-in-page.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

/// Index after moving one step in `direction` from match `index` (1-based) of `count`.
/// Wraps around at either end; a `count` of 0 is treated as 1.
#[must_use]
pub fn next_match_index(index: usize, count: usize, direction: Direction) -> usize {
    let count = count.max(1);
    match direction {
        Direction::Forward if index >= count => 1,
        Direction::Forward => index + 1,
        Direction::Backward if index <= 1 => count,
        Direction::Backward => index - 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_and_wraps() {
        assert_eq!(next_match_index(1, 3, Direction::Forward), 2);
        assert_eq!(next_match_index(3, 3, Direction::Forward), 1);
        assert_eq!(next_match_index(2, 3, Direction::Backward), 1);
        assert_eq!(next_match_index(1, 3, Direction::Backward), 3);
    }

    #[test]
    fn treats_unknown_count_as_one() {
        assert_eq!(next_match_index(1, 0, Direction::Forward), 1);
        assert_eq!(next_match_index(0, 0, Direction::Backward), 1);
    }
}
