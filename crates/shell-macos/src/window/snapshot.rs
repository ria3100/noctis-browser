// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Snapshots of what the window's views show: plain values built from the window's state, which
//! the views draw from. Each carries a sequence number so an older one never replaces a newer one,
//! and items are keyed by ID so a change sends only what changed.

use std::cell::Cell;
use std::collections::HashMap;
use std::hash::Hash;

/// Hands out increasing sequence numbers.
#[derive(Default)]
pub(super) struct Sequence(Cell<u64>);

impl Sequence {
    pub(super) fn next(&self) -> u64 {
        let next = self.0.get() + 1;
        self.0.set(next);
        next
    }
}

/// What a view last drew: its snapshot's sequence number, structure and items by ID.
pub(super) struct Shown<S, K, V> {
    seq: u64,
    structure: S,
    items: HashMap<K, V>,
}

/// How a new snapshot differs from what is shown.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change<K> {
    /// Older than what is shown; drop it.
    Stale,
    /// The structure changed (or nothing is shown yet); redraw everything.
    Structure,
    /// Only these items changed, in snapshot order.
    Items(Vec<K>),
}

impl<S: PartialEq, K: Eq + Hash + Copy, V: PartialEq> Shown<S, K, V> {
    pub(super) fn new(seq: u64, structure: S, items: impl IntoIterator<Item = (K, V)>) -> Self {
        Self {
            seq,
            structure,
            items: items.into_iter().collect(),
        }
    }

    pub(super) fn change(&self, seq: u64, structure: &S, items: &[(K, V)]) -> Change<K> {
        if seq <= self.seq {
            return Change::Stale;
        }
        if *structure != self.structure || items.len() != self.items.len() {
            return Change::Structure;
        }
        let mut changed = Vec::new();
        for (id, item) in items {
            match self.items.get(id) {
                Some(shown) if shown == item => {}
                Some(_) => changed.push(*id),
                None => return Change::Structure,
            }
        }
        Change::Items(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown() -> Shown<Vec<u32>, u32, &'static str> {
        Shown::new(5, vec![1, 2, 3], [(1, "a"), (2, "b"), (3, "c")])
    }

    #[test]
    fn sequence_numbers_increase() {
        let seq = Sequence::default();
        assert_eq!((seq.next(), seq.next()), (1, 2));
    }

    #[test]
    fn only_changed_items_are_sent() {
        let items = [(1, "a"), (2, "B"), (3, "c")];
        assert_eq!(
            shown().change(6, &vec![1, 2, 3], &items),
            Change::Items(vec![2])
        );
        let same = [(1, "a"), (2, "b"), (3, "c")];
        assert_eq!(
            shown().change(6, &vec![1, 2, 3], &same),
            Change::Items(vec![])
        );
    }

    #[test]
    fn an_older_snapshot_never_replaces_a_newer_one() {
        let items = [(1, "x"), (2, "b"), (3, "c")];
        assert_eq!(shown().change(5, &vec![1, 2, 3], &items), Change::Stale);
        assert_eq!(shown().change(4, &vec![3, 2, 1], &items), Change::Stale);
    }

    #[test]
    fn a_new_structure_or_set_of_items_redraws_everything() {
        let items = [(1, "a"), (2, "b"), (3, "c")];
        assert_eq!(shown().change(6, &vec![3, 2, 1], &items), Change::Structure);
        assert_eq!(
            shown().change(6, &vec![1, 2, 3], &items[..2]),
            Change::Structure
        );
        let other = [(1, "a"), (2, "b"), (4, "c")];
        assert_eq!(shown().change(6, &vec![1, 2, 3], &other), Change::Structure);
    }
}
