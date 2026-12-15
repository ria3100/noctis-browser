// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページの拡大・縮小の段階。

/// ⌘+ / ⌘- で切り替える倍率（Safari とほぼ同じ段階）
pub const LEVELS: [f64; 13] = [
    0.5, 0.63, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0,
];

/// 倍率を比べるときの誤差（WebKit から返る倍率は段階の値ちょうどとは限らない）
const TOLERANCE: f64 = 0.001;

/// 拡大か縮小か
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    In,
    Out,
}

/// 今の倍率 `current` から 1 段階 `step` した倍率。それ以上拡大（縮小）できなければ None
#[must_use]
pub fn next_level(current: f64, step: Step) -> Option<f64> {
    match step {
        Step::In => LEVELS.iter().copied().find(|z| *z > current + TOLERANCE),
        Step::Out => LEVELS
            .iter()
            .rev()
            .copied()
            .find(|z| *z < current - TOLERANCE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_through_levels() {
        assert_eq!(next_level(1.0, Step::In), Some(1.15));
        assert_eq!(next_level(1.0, Step::Out), Some(0.85));
        // 段階の間の倍率からは、近い側の段階へ
        assert_eq!(next_level(1.1, Step::In), Some(1.15));
        assert_eq!(next_level(1.1, Step::Out), Some(1.0));
    }

    #[test]
    fn stops_at_ends() {
        assert_eq!(next_level(4.0, Step::In), None);
        assert_eq!(next_level(0.5, Step::Out), None);
    }
}
