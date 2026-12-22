// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which of a space's terminals the bottom panel of a window shows. Each window keeps this per
//! space; terminals are counted in the order the strip lists them.

/// The selected terminal and whether the panel shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    pub selected: Option<usize>,
    pub open: bool,
}

/// What opening the panel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    Show(usize),
    /// No terminal yet: start one.
    Start,
}

impl Panel {
    /// The state saved at the last quit, for `count` restored terminals: an unknown selection
    /// falls back to the last terminal, and without terminals the panel stays closed.
    #[must_use]
    pub fn restored(count: usize, selected: Option<usize>, open: bool) -> Panel {
        let selected = selected
            .filter(|index| *index < count)
            .or_else(|| count.checked_sub(1));
        Panel {
            selected,
            open: open && selected.is_some(),
        }
    }

    /// The terminal the panel shows, if it is open.
    #[must_use]
    pub fn shown(self, count: usize) -> Option<usize> {
        self.selected.filter(|index| self.open && *index < count)
    }

    /// Opening shows the selected terminal, or starts one when there is none.
    #[must_use]
    pub fn opening(self, count: usize) -> Opening {
        self.selected
            .filter(|index| *index < count)
            .map_or(Opening::Start, Opening::Show)
    }

    /// Shows the terminal at `index` (picked in the strip, or just added).
    #[must_use]
    pub fn select(index: usize) -> Panel {
        Panel {
            selected: Some(index),
            open: true,
        }
    }

    /// Closes the panel; the selection stays for the next opening.
    #[must_use]
    pub fn hide(self) -> Panel {
        Panel {
            open: false,
            ..self
        }
    }

    /// After the terminal at `index` was removed, leaving `count`: the selection moves to its
    /// neighbor, and with none left the panel closes.
    #[must_use]
    pub fn removed(self, index: usize, count: usize) -> Panel {
        let selected = match self.selected {
            Some(selected) if selected > index => Some(selected - 1),
            Some(selected) if selected == index => count.checked_sub(1).map(|last| index.min(last)),
            other => other.filter(|selected| *selected < count),
        };
        Panel {
            selected,
            open: self.open && selected.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restored_panel_keeps_a_known_selection_and_else_takes_the_last() {
        assert_eq!(Panel::restored(3, Some(1), true), Panel::select(1));
        assert_eq!(
            Panel::restored(3, Some(7), false),
            Panel {
                selected: Some(2),
                open: false
            }
        );
        assert_eq!(
            Panel::restored(2, None, true),
            Panel {
                selected: Some(1),
                open: true
            }
        );
        assert_eq!(Panel::restored(0, Some(0), true), Panel::default());
    }

    #[test]
    fn opening_shows_the_selection_or_starts_a_terminal() {
        assert_eq!(Panel::default().opening(0), Opening::Start);
        assert_eq!(Panel::select(1).hide().opening(2), Opening::Show(1));
        assert_eq!(Panel::select(3).opening(2), Opening::Start);
    }

    #[test]
    fn only_an_open_panel_shows_its_selection() {
        assert_eq!(Panel::select(0).shown(1), Some(0));
        assert_eq!(Panel::select(0).hide().shown(1), None);
        assert_eq!(Panel::select(2).shown(2), None);
    }

    #[test]
    fn removing_the_shown_terminal_moves_to_a_neighbor_or_closes_the_panel() {
        // Before the selection: it keeps pointing at the same terminal.
        assert_eq!(Panel::select(2).removed(0, 2), Panel::select(1));
        // The selected one: the next takes its place, or the new last.
        assert_eq!(Panel::select(1).removed(1, 2), Panel::select(1));
        assert_eq!(Panel::select(2).removed(2, 2), Panel::select(1));
        // After the selection: nothing changes.
        assert_eq!(Panel::select(0).removed(1, 1), Panel::select(0));
        // The last one: the panel closes.
        assert_eq!(Panel::select(0).removed(0, 0), Panel::default());
        // A hidden panel stays hidden.
        assert_eq!(
            Panel::select(1).hide().removed(1, 1),
            Panel {
                selected: Some(0),
                open: false
            }
        );
    }
}
