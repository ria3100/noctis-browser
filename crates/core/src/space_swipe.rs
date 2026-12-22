// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Following a two-finger horizontal swipe over the sidebar's tab list: whether a gesture is a
//! swipe or a scroll, how far the list moves, and whether releasing it switches spaces.
//!
//! Offsets are in points the content moved with the fingers: negative is to the left, which
//! brings in the next space.

use crate::space_nav::Direction;

/// Movement (in points, both axes summed) that decides a gesture's direction.
const DECIDE_DISTANCE: f64 = 4.0;
/// Share of the list's width past which releasing switches.
const COMMIT_FRACTION: f64 = 0.3;
/// Speed (points per second) past which releasing switches, whatever the distance.
const COMMIT_SPEED: f64 = 400.0;
/// How far back the speed is measured, in seconds.
const SPEED_WINDOW: f64 = 0.08;

/// The part of a scroll gesture an event belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Began,
    Changed,
    Ended,
    Cancelled,
}

/// What to do with a scroll event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Keep the event until the gesture's direction is known.
    Hold,
    /// Scroll normally, after passing on the held events when `release`.
    Scroll { release: bool },
    /// Show the list at `offset`; `started` on the first event of the swipe.
    Swipe { offset: f64, started: bool },
    /// The fingers left: move to the space in `Some` direction, or back.
    Settle(Option<Direction>),
}

/// Whether there is a space to move to on either side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Neighbors {
    pub previous: bool,
    pub next: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    Deciding { dx: f64, dy: f64 },
    Scrolling,
    Swiping,
}

#[derive(Clone, Debug)]
pub struct SwipeTracker {
    state: State,
    width: f64,
    neighbors: Neighbors,
    offset: f64,
    /// Recent (time, offset) pairs for the speed.
    samples: Vec<(f64, f64)>,
    /// The last gesture was a swipe, so its momentum events are dropped.
    swiped: bool,
}

impl Default for SwipeTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl SwipeTracker {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            width: 0.0,
            neighbors: Neighbors::default(),
            offset: 0.0,
            samples: Vec::new(),
            swiped: false,
        }
    }

    /// A gesture starts over a list `width` points wide.
    pub fn begin(&mut self, width: f64, neighbors: Neighbors) {
        *self = Self {
            width: width.max(1.0),
            neighbors,
            state: State::Deciding { dx: 0.0, dy: 0.0 },
            ..Self::new()
        };
    }

    /// Stops following the gesture; its remaining events scroll normally.
    pub fn cancel(&mut self) {
        self.state = State::Idle;
        self.offset = 0.0;
        self.samples.clear();
    }

    #[must_use]
    pub fn is_swiping(&self) -> bool {
        self.state == State::Swiping
    }

    /// Whether momentum events after the gesture are dropped (they follow a swipe).
    #[must_use]
    pub fn drops_momentum(&self) -> bool {
        self.swiped
    }

    /// An event of the gesture: the fingers moved the content by `dx`, `dy` at `time` (seconds).
    pub fn event(&mut self, phase: Phase, dx: f64, dy: f64, time: f64) -> Step {
        let ended = matches!(phase, Phase::Ended | Phase::Cancelled);
        match self.state {
            State::Idle => Step::Scroll { release: false },
            State::Scrolling => {
                if ended {
                    self.state = State::Idle;
                }
                Step::Scroll { release: false }
            }
            State::Deciding { dx: x, dy: y } => {
                let (x, y) = (x + dx, y + dy);
                if ended {
                    self.state = State::Idle;
                    return Step::Scroll { release: true };
                }
                if x.abs() + y.abs() < DECIDE_DISTANCE {
                    self.state = State::Deciding { dx: x, dy: y };
                    return Step::Hold;
                }
                if y.abs() >= x.abs() {
                    self.state = State::Scrolling;
                    return Step::Scroll { release: true };
                }
                self.state = State::Swiping;
                self.swiped = true;
                self.offset = self.limited(x);
                self.samples.push((time, self.offset));
                Step::Swipe {
                    offset: self.offset,
                    started: true,
                }
            }
            State::Swiping => {
                if ended {
                    self.state = State::Idle;
                    let settle = if phase == Phase::Ended {
                        self.settle(time)
                    } else {
                        None
                    };
                    return Step::Settle(settle);
                }
                self.offset = self.limited(self.offset + dx);
                self.samples.push((time, self.offset));
                self.samples.retain(|(t, _)| time - t <= SPEED_WINDOW);
                Step::Swipe {
                    offset: self.offset,
                    started: false,
                }
            }
        }
    }

    /// Where the list is drawn.
    #[must_use]
    pub fn shown_offset(&self) -> f64 {
        self.offset
    }

    /// `offset` kept within one space, and at 0 on a side with no space.
    fn limited(&self, offset: f64) -> f64 {
        let min = if self.neighbors.next {
            -self.width
        } else {
            0.0
        };
        let max = if self.neighbors.previous {
            self.width
        } else {
            0.0
        };
        offset.clamp(min, max)
    }

    /// The offset at which the list shows the space in `direction` in place.
    #[must_use]
    pub fn settled_offset(&self, direction: Option<Direction>) -> f64 {
        match direction {
            Some(Direction::Next) => -self.width,
            Some(Direction::Previous) => self.width,
            None => 0.0,
        }
    }

    /// The space an offset (or speed) with this sign leads to, if there is one there.
    fn target(&self, signed: f64) -> Option<Direction> {
        if signed < 0.0 && self.neighbors.next {
            Some(Direction::Next)
        } else if signed > 0.0 && self.neighbors.previous {
            Some(Direction::Previous)
        } else {
            None
        }
    }

    fn settle(&self, time: f64) -> Option<Direction> {
        let speed = self
            .samples
            .iter()
            .find(|(t, _)| time - t <= SPEED_WINDOW)
            .map_or(0.0, |(t, offset)| {
                let elapsed = time - t;
                if elapsed > 0.0 {
                    (self.offset - offset) / elapsed
                } else {
                    0.0
                }
            });
        if speed.abs() >= COMMIT_SPEED {
            // A flick back toward the start cancels.
            if self.offset != 0.0 && speed.signum() != self.offset.signum() {
                return None;
            }
            return self.target(speed);
        }
        if self.offset.abs() >= self.width * COMMIT_FRACTION {
            return self.target(self.offset);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f64 = 200.0;

    #[expect(clippy::fn_params_excessive_bools, reason = "test shorthand")]
    fn tracker(previous: bool, next: bool) -> SwipeTracker {
        let mut t = SwipeTracker::new();
        t.begin(WIDTH, Neighbors { previous, next });
        assert_eq!(t.event(Phase::Began, 0.0, 0.0, 0.0), Step::Hold);
        t
    }

    /// Moves by `dx` in steps of 10 points, 0.1 s apart (slow).
    fn drag(t: &mut SwipeTracker, dx: f64, mut time: f64) -> f64 {
        let mut moved = 0.0;
        while moved < dx.abs() {
            time += 0.1;
            moved += 10.0;
            t.event(Phase::Changed, 10.0_f64.copysign(dx), 0.0, time);
        }
        time
    }

    #[test]
    fn the_first_movement_decides_the_direction() {
        let mut t = tracker(true, true);
        assert_eq!(t.event(Phase::Changed, 1.0, 1.0, 0.01), Step::Hold);
        assert_eq!(
            t.event(Phase::Changed, 0.0, 3.0, 0.02),
            Step::Scroll { release: true }
        );
        // Stays a scroll, even when the fingers then move sideways.
        assert_eq!(
            t.event(Phase::Changed, -50.0, 0.0, 0.03),
            Step::Scroll { release: false }
        );
        assert!(!t.drops_momentum());

        let mut t = tracker(true, true);
        assert_eq!(
            t.event(Phase::Changed, -5.0, 1.0, 0.01),
            Step::Swipe {
                offset: -5.0,
                started: true
            }
        );
        // Stays a swipe, even when the fingers then move up and down.
        assert_eq!(
            t.event(Phase::Changed, 0.0, 40.0, 0.02),
            Step::Swipe {
                offset: -5.0,
                started: false
            }
        );
        assert!(t.drops_momentum());
    }

    #[test]
    fn a_short_gesture_scrolls() {
        let mut t = tracker(true, true);
        assert_eq!(
            t.event(Phase::Ended, 1.0, 0.0, 0.01),
            Step::Scroll { release: true }
        );
    }

    #[test]
    fn far_enough_switches_and_short_goes_back() {
        let mut t = tracker(true, true);
        let time = drag(&mut t, -70.0, 0.0);
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, time + 0.1),
            Step::Settle(Some(Direction::Next))
        );
        let mut t = tracker(true, true);
        let time = drag(&mut t, 40.0, 0.0);
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, time + 0.1),
            Step::Settle(None)
        );
        let mut t = tracker(true, true);
        let time = drag(&mut t, 70.0, 0.0);
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, time + 0.1),
            Step::Settle(Some(Direction::Previous))
        );
        assert_eq!(t.settled_offset(Some(Direction::Previous)), WIDTH);
        assert_eq!(t.settled_offset(Some(Direction::Next)), -WIDTH);
    }

    #[test]
    fn a_quick_flick_switches() {
        let mut t = tracker(true, true);
        t.event(Phase::Changed, -10.0, 0.0, 0.01);
        t.event(Phase::Changed, -15.0, 0.0, 0.03);
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, 0.04),
            Step::Settle(Some(Direction::Next))
        );
        // Flicking back toward the start cancels.
        let mut t = tracker(true, true);
        let time = drag(&mut t, -80.0, 0.0);
        t.event(Phase::Changed, 20.0, 0.0, time + 0.02);
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, time + 0.03),
            Step::Settle(None)
        );
    }

    #[test]
    fn a_side_with_no_space_does_not_move() {
        for (previous, next, dx) in [(false, true, 150.0_f64), (true, false, -150.0)] {
            let mut t = tracker(previous, next);
            assert_eq!(
                t.event(Phase::Changed, dx.signum() * 5.0, 0.0, 0.01),
                Step::Swipe {
                    offset: 0.0,
                    started: true
                }
            );
            let time = drag(&mut t, dx, 0.0);
            assert_eq!(t.shown_offset(), 0.0);
            assert_eq!(
                t.event(Phase::Ended, 0.0, 0.0, time + 0.1),
                Step::Settle(None)
            );
        }
    }

    #[test]
    fn turning_back_from_an_edge_follows_at_once() {
        let mut t = tracker(false, true);
        let time = drag(&mut t, 300.0, 0.0);
        assert_eq!(
            t.event(Phase::Changed, -10.0, 0.0, time + 0.1),
            Step::Swipe {
                offset: -10.0,
                started: false
            }
        );
    }

    #[test]
    fn coming_back_stops_at_zero() {
        let mut t = tracker(false, true);
        let time = drag(&mut t, -50.0, 0.0);
        let time = drag(&mut t, 120.0, time);
        assert_eq!(t.shown_offset(), 0.0);
        assert_eq!(
            t.event(Phase::Changed, -10.0, 0.0, time + 0.1),
            Step::Swipe {
                offset: -10.0,
                started: false
            }
        );
    }

    #[test]
    fn a_flick_toward_an_edge_does_not_switch() {
        let mut t = tracker(false, true);
        t.event(Phase::Changed, 10.0, 0.0, 0.01);
        t.event(Phase::Changed, 30.0, 0.0, 0.03);
        assert_eq!(t.shown_offset(), 0.0);
        assert_eq!(t.event(Phase::Ended, 0.0, 0.0, 0.04), Step::Settle(None));
    }

    #[test]
    fn one_space_in_all_does_not_move() {
        let mut t = tracker(false, false);
        assert_eq!(
            t.event(Phase::Changed, -8.0, 0.0, 0.01),
            Step::Swipe {
                offset: 0.0,
                started: true
            }
        );
        let time = drag(&mut t, 200.0, 0.0);
        let time = drag(&mut t, -400.0, time);
        assert_eq!(t.shown_offset(), 0.0);
        assert!(t.drops_momentum());
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, time + 0.1),
            Step::Settle(None)
        );
    }

    #[test]
    fn one_space_at_most() {
        let mut t = tracker(true, true);
        let time = drag(&mut t, -600.0, 0.0);
        assert!((t.shown_offset() + WIDTH).abs() < 1e-9);
        assert_eq!(
            t.event(Phase::Ended, 0.0, 0.0, time + 0.1),
            Step::Settle(Some(Direction::Next))
        );
    }

    #[test]
    fn cancelled_gestures_go_back() {
        let mut t = tracker(true, true);
        drag(&mut t, -100.0, 0.0);
        assert_eq!(t.event(Phase::Cancelled, 0.0, 0.0, 2.0), Step::Settle(None));
    }

    #[test]
    fn events_after_cancel_scroll() {
        let mut t = tracker(true, true);
        drag(&mut t, -100.0, 0.0);
        t.cancel();
        assert!(!t.is_swiping());
        assert_eq!(
            t.event(Phase::Changed, -10.0, 0.0, 2.0),
            Step::Scroll { release: false }
        );
        // A gesture `begin` was not called for scrolls.
        t.cancel();
        assert_eq!(
            t.event(Phase::Began, 0.0, 0.0, 3.0),
            Step::Scroll { release: false }
        );
    }
}
