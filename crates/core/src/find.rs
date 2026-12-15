// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページ内検索で選んでいる一致の番号。

/// 探す向き
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

/// `count` 件中の `index` 件目（1 から）を選んでいるときに、`direction` へ 1 つ進めた番号。
/// 端まで来たら反対の端に戻る。`count` が 0 なら 1 件として扱う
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
