// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A window's Split View pairs. A tab is in at most one.

pub const DEFAULT_RATIO: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair<Id> {
    pub left: Id,
    pub right: Id,
    /// Fraction of the width taken by the left tab (0-1).
    pub ratio: f64,
}

impl<Id: Copy + Eq> Pair<Id> {
    pub fn contains(&self, id: Id) -> bool {
        self.left == id || self.right == id
    }

    pub fn partner(&self, id: Id) -> Option<Id> {
        if self.left == id {
            Some(self.right)
        } else if self.right == id {
            Some(self.left)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pairs<Id>(Vec<Pair<Id>>);

impl<Id> Default for Pairs<Id> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<Id: Copy + Eq> Pairs<Id> {
    pub fn all(&self) -> &[Pair<Id>] {
        &self.0
    }

    pub fn of(&self, id: Id) -> Option<Pair<Id>> {
        self.0.iter().find(|pair| pair.contains(id)).copied()
    }

    /// Pairs two different tabs, taking each out of the pair it was in. Two tabs that were
    /// already a pair keep their ratio.
    pub fn join(&mut self, left: Id, right: Id) {
        if left == right {
            return;
        }
        let ratio = self
            .of(left)
            .filter(|pair| pair.contains(right))
            .map_or(DEFAULT_RATIO, |pair| pair.ratio);
        self.0
            .retain(|pair| !pair.contains(left) && !pair.contains(right));
        self.0.push(Pair { left, right, ratio });
    }

    /// Ends the pair `id` is in; false if it is in none.
    pub fn dissolve(&mut self, id: Id) -> bool {
        let count = self.0.len();
        self.0.retain(|pair| !pair.contains(id));
        self.0.len() != count
    }

    /// Exchanges the sides of the pair `id` is in. The ratio stays the left side's.
    pub fn swap(&mut self, id: Id) {
        if let Some(pair) = self.0.iter_mut().find(|pair| pair.contains(id)) {
            std::mem::swap(&mut pair.left, &mut pair.right);
        }
    }

    pub fn set_ratio(&mut self, id: Id, ratio: f64) {
        if let Some(pair) = self.0.iter_mut().find(|pair| pair.contains(id)) {
            pair.ratio = ratio;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(of: &[(u32, u32)]) -> Pairs<u32> {
        let mut pairs = Pairs::default();
        for (left, right) in of {
            pairs.join(*left, *right);
        }
        pairs
    }

    fn sides(pairs: &Pairs<u32>) -> Vec<(u32, u32)> {
        pairs.all().iter().map(|p| (p.left, p.right)).collect()
    }

    #[test]
    fn joining_ends_only_the_pairs_the_two_tabs_were_in() {
        let mut p = pairs(&[(1, 2), (3, 4), (5, 6), (7, 8)]);
        p.join(2, 3);
        assert_eq!(sides(&p), [(5, 6), (7, 8), (2, 3)]);
        assert_eq!((p.of(1), p.of(4)), (None, None));
        p.join(5, 5);
        assert_eq!(sides(&p), [(5, 6), (7, 8), (2, 3)]);
    }

    #[test]
    fn dissolving_leaves_the_other_pairs() {
        let mut p = pairs(&[(1, 2), (3, 4)]);
        assert!(p.dissolve(4));
        assert!(!p.dissolve(4));
        assert_eq!(sides(&p), [(1, 2)]);
    }

    #[test]
    fn each_pair_has_its_own_ratio() {
        let mut p = pairs(&[(1, 2), (3, 4)]);
        p.set_ratio(3, 0.3);
        p.swap(4);
        assert_eq!(
            p.of(3),
            Some(Pair {
                left: 4,
                right: 3,
                ratio: 0.3
            })
        );
        assert!((p.of(1).unwrap().ratio - DEFAULT_RATIO).abs() < f64::EPSILON);
        // The same two again, on other sides.
        p.join(3, 4);
        assert!((p.of(3).unwrap().ratio - 0.3).abs() < f64::EPSILON);
        p.join(3, 1);
        assert!((p.of(3).unwrap().ratio - DEFAULT_RATIO).abs() < f64::EPSILON);
    }
}
