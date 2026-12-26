// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The background of a selected row, stronger under the pointer.

use objc2::rc::Retained;
use objc2_app_kit::NSColor;

use super::tokens::fill;

/// A selected or current row.
pub(crate) fn selected_fill(hovered: bool) -> Retained<NSColor> {
    fill::color(selected_alphas(hovered))
}

fn selected_alphas(hovered: bool) -> (f64, f64) {
    let (selected, hover) = (fill::SELECTED, fill::HOVER);
    if hovered {
        (selected.0 + hover.0, selected.1 + hover.1)
    } else {
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::selected_alphas;

    #[test]
    fn hovering_adds_to_a_selected_rows_fill() {
        assert_eq!(selected_alphas(false), (0.1, 0.18));
        let (light, dark) = selected_alphas(true);
        assert!((light - 0.15).abs() < 1e-9 && (dark - 0.27).abs() < 1e-9);
    }
}
