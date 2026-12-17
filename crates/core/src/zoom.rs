// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page zoom levels.

/// Zoom factors stepped through by ⌘+ / ⌘-.
pub const LEVELS: [f64; 13] = [
    0.5, 0.63, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0,
];

/// WebKit may return a factor that is not exactly one of `LEVELS`.
const TOLERANCE: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    In,
    Out,
}

/// The next level from `current` in direction `step`, or `None` at either end.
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
        // From between two levels, move to the nearest one in that direction.
        assert_eq!(next_level(1.1, Step::In), Some(1.15));
        assert_eq!(next_level(1.1, Step::Out), Some(1.0));
    }

    #[test]
    fn stops_at_ends() {
        assert_eq!(next_level(4.0, Step::In), None);
        assert_eq!(next_level(0.5, Step::Out), None);
    }
}
