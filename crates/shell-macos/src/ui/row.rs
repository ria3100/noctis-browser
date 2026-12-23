// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The background of a clickable row: faint under the pointer, stronger when selected, and both
//! together on a selected row under the pointer.

use objc2::rc::Retained;
use objc2_app_kit::NSColor;

use super::tokens::fill;

/// A row that is not selected: clear, or the hover fill under the pointer.
pub(crate) fn fill(hovered: bool) -> Retained<NSColor> {
    color(None, hovered)
}

/// A selected or current row.
pub(crate) fn selected_fill(hovered: bool) -> Retained<NSColor> {
    color(Some(fill::SELECTED), hovered)
}

fn color(base: Option<(f64, f64)>, hovered: bool) -> Retained<NSColor> {
    fill_alphas(base, hovered).map_or_else(NSColor::clearColor, fill::color)
}

fn fill_alphas(base: Option<(f64, f64)>, hovered: bool) -> Option<(f64, f64)> {
    let hover = hovered.then_some(fill::HOVER);
    match (base, hover) {
        (Some(base), Some(hover)) => Some((base.0 + hover.0, base.1 + hover.1)),
        (Some(alphas), None) | (None, Some(alphas)) => Some(alphas),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{fill, fill_alphas};

    #[test]
    fn hovering_adds_to_a_selected_rows_fill() {
        assert_eq!(fill_alphas(None, false), None);
        assert_eq!(fill_alphas(None, true), Some((0.05, 0.09)));
        assert_eq!(fill_alphas(Some(fill::SELECTED), false), Some((0.1, 0.18)));
        let (light, dark) = fill_alphas(Some(fill::SELECTED), true).unwrap();
        assert!((light - 0.15).abs() < 1e-9 && (dark - 0.27).abs() < 1e-9);
    }
}
