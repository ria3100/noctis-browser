// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The confirmation bar's dimensions and how its size follows from the text, apart from what
//! draws it.

use crate::ui::tokens::{radius, spacing};

/// Height of the bar when its text fits on one line.
pub(super) const HEIGHT: f64 = 40.0;
/// Lines of text the bar shows before it sends the confirmation to the agent column.
pub(super) const MAX_LINES: usize = 3;
/// Lines of text of a stacked bar, which is narrow and can grow downward.
pub(super) const STACKED_MAX_LINES: usize = 8;
/// Text width below which one row is too narrow, and the Swift bar stacks.
const STACK_TEXT_WIDTH: f64 = 240.0;
/// The stacked bar is no narrower than this, and reaches past a narrower page: in less, its
/// text and buttons cannot be read.
pub(super) const STACKED_MIN_WIDTH: f64 = 200.0;
/// A stacked bar's space at the sides and bottom, and between its rows and buttons.
const STACK_INSET: f64 = spacing::STANDARD;
/// Height of a button in a stacked bar (`Sizing.control`), and of each further line of a wrapped
/// title.
const BUTTON_HEIGHT: f64 = 24.0;
const BUTTON_LINE: f64 = 17.0;
/// Space at each side of a button's title (`Sizing.buttonPadding`).
pub(super) const BUTTON_PADDING: f64 = spacing::MEDIUM;
/// Room for the two sides measuring text a little differently.
const STACK_SLACK: f64 = 4.0;
/// Space above and below the text when it takes more than one line.
const TEXT_INSET: f64 = spacing::MEDIUM;
pub(super) const MAX_WIDTH: f64 = 640.0;
/// Inset from the page's top edge and sides.
pub(super) const MARGIN: f64 = spacing::MEDIUM;
pub(super) const CORNER_RADIUS: f64 = radius::capsule(HEIGHT);
pub(super) const SYMBOL: &str = "hand.raised.fill";

/// What the second button offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Second {
    AllowOnce,
    AllowSite,
    /// Opens the confirmation in the agent column.
    Read,
}

impl Second {
    pub(super) fn allow(per_site: bool) -> Self {
        if per_site {
            Self::AllowSite
        } else {
            Self::AllowOnce
        }
    }

    pub(super) fn title(self) -> String {
        match self {
            Self::AllowOnce => tr!("agent-approval-allow-once"),
            Self::AllowSite => tr!("agent-approval-allow-site"),
            Self::Read => tr!("agent-approval-read-in-column"),
        }
    }
}

/// How the bar's text and buttons are laid out.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Arrangement {
    pub(super) stacked: bool,
    pub(super) column: bool,
}

/// Sizes of what the bar holds, as the side that draws it has them.
pub(super) trait Measure {
    fn icon_width(&self) -> f64;
    fn deny_width(&self) -> f64;
    fn second_width(&self, second: Second) -> f64;
    /// Height of `text` wrapped at `width`, with no limit on lines.
    fn text_height(&self, text: &str, width: f64) -> f64;

    fn line_height(&self, width: f64) -> f64 {
        self.text_height("X", width).max(1.0)
    }

    /// Lines the text takes when wrapped at `width`, line breaks included.
    fn lines(&self, text: &str, width: f64) -> usize {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small positive count"
        )]
        let lines = (self.text_height(text, width) / self.line_height(width))
            .round()
            .max(1.0) as usize;
        lines
    }
}

/// How a bar holds a confirmation.
#[derive(Debug)]
pub(super) struct Fit {
    pub(super) height: f64,
    /// Width the text wraps at.
    pub(super) text_width: f64,
    /// The text does not all show, so the second button cannot allow.
    pub(super) cut_off: bool,
    pub(super) arrangement: Arrangement,
}

/// The bar of `width` for `text`, whose second button allows as `allow` if the text shows.
pub(super) fn fit(
    measure: &impl Measure,
    text: &str,
    allow: Second,
    width: f64,
    can_stack: bool,
) -> Fit {
    let row = text_width(measure, width, allow);
    if can_stack && row < STACK_TEXT_WIDTH {
        return fit_stacked(measure, text, allow, width);
    }
    let lines = measure.lines(text, row);
    let cut_off = lines > MAX_LINES;
    let text_width = if cut_off {
        text_width(measure, width, Second::Read)
    } else {
        row
    };
    Fit {
        height: height_for(measure, lines, text_width),
        text_width,
        cut_off,
        arrangement: Arrangement::default(),
    }
}

/// As `fit`, for text above the buttons.
fn fit_stacked(measure: &impl Measure, text: &str, allow: Second, width: f64) -> Fit {
    let inner = (width - STACK_INSET * 2.0).max(1.0);
    let text_width = (inner - measure.icon_width() - spacing::STANDARD).max(1.0);
    let lines = measure.lines(text, text_width);
    // Either title may show: the bar offers reading if its drawing finds the text cut off.
    let (column, buttons) = stack_buttons(
        inner,
        measure.deny_width(),
        measure
            .second_width(allow)
            .max(measure.second_width(Second::Read)),
    );
    #[expect(
        clippy::cast_precision_loss,
        reason = "at most STACKED_MAX_LINES lines"
    )]
    let text = measure.line_height(text_width) * lines.min(STACKED_MAX_LINES) as f64;
    Fit {
        height: (TEXT_INSET + text + spacing::STANDARD + buttons + STACK_INSET + STACK_SLACK)
            .ceil(),
        text_width,
        cut_off: lines > STACKED_MAX_LINES,
        arrangement: Arrangement {
            stacked: true,
            column,
        },
    }
}

/// The height of a one-row bar for `lines` lines of text at `width`.
pub(super) fn height_for(measure: &impl Measure, lines: usize, width: f64) -> f64 {
    if lines <= 1 {
        return HEIGHT;
    }
    #[expect(clippy::cast_precision_loss, reason = "at most MAX_LINES lines")]
    let text = measure.line_height(width) * lines.min(MAX_LINES) as f64;
    (text + TEXT_INSET * 2.0).max(HEIGHT)
}

/// The width a one-row bar of `width` leaves the text.
fn text_width(measure: &impl Measure, width: f64, second: Second) -> f64 {
    let others = measure.icon_width() + measure.deny_width() + measure.second_width(second);
    (width - spacing::MEDIUM - spacing::STANDARD - spacing::STANDARD * 3.0 - others).max(1.0)
}

/// Whether buttons `deny` and `other` wide must go one above the other in `inner`, and the height
/// they take. A title wider than that wraps.
fn stack_buttons(inner: f64, deny: f64, other: f64) -> (bool, f64) {
    if deny + spacing::STANDARD + other <= inner {
        return (false, BUTTON_HEIGHT);
    }
    let room = (inner - BUTTON_PADDING * 2.0).max(1.0);
    let height = |width: f64| {
        let lines = ((width - BUTTON_PADDING * 2.0) / room).ceil().max(1.0);
        BUTTON_HEIGHT + (lines - 1.0) * BUTTON_LINE
    };
    (true, height(deny) + spacing::STANDARD + height(other))
}

#[cfg(test)]
mod tests {
    use super::{
        BUTTON_HEIGHT, HEIGHT, MAX_LINES, Measure, STACKED_MAX_LINES, Second, fit, stack_buttons,
    };

    /// Every character 10 wide and 14 high; buttons as wide as said.
    struct Cells;

    impl Measure for Cells {
        fn icon_width(&self) -> f64 {
            14.0
        }

        fn deny_width(&self) -> f64 {
            60.0
        }

        fn second_width(&self, second: Second) -> f64 {
            match second {
                Second::AllowOnce => 80.0,
                Second::AllowSite => 160.0,
                Second::Read => 120.0,
            }
        }

        fn text_height(&self, text: &str, width: f64) -> f64 {
            let across = (width / 10.0).floor().max(1.0);
            #[expect(clippy::cast_precision_loss, reason = "short test strings")]
            let lines = (text.chars().count() as f64 / across).ceil().max(1.0);
            lines * 14.0
        }
    }

    #[test]
    fn text_past_the_last_line_is_cut_off_and_wraps_beside_the_reading_button() {
        // 640 less 214 of buttons and icon and 44 of spacing leaves 38 characters a line.
        let whole = fit(
            &Cells,
            &"a".repeat(38 * MAX_LINES),
            Second::AllowOnce,
            640.0,
            true,
        );
        assert!(!whole.cut_off);
        assert!((whole.text_width - 442.0).abs() < 0.5);
        assert!((whole.height - (14.0 * 3.0 + 24.0)).abs() < 0.5);
        let long = "a".repeat(44 * MAX_LINES + 1);
        let cut = fit(&Cells, &long, Second::AllowOnce, 640.0, true);
        assert!(cut.cut_off);
        assert!((cut.text_width - 402.0).abs() < 0.5);
        assert!((cut.height - whole.height).abs() < 0.5);
        let short = fit(&Cells, "a", Second::AllowOnce, 640.0, true);
        assert!((short.height - HEIGHT).abs() < 0.5);
    }

    #[test]
    fn a_narrow_row_stacks_only_where_the_drawing_can() {
        let row = fit(&Cells, "a", Second::AllowSite, 420.0, false);
        assert!(!row.arrangement.stacked);
        let stacked = fit(&Cells, "a", Second::AllowSite, 420.0, true);
        assert!(stacked.arrangement.stacked && !stacked.arrangement.column);
        let column = fit(&Cells, "a", Second::AllowSite, 200.0, true);
        assert!(column.arrangement.column);
        assert!(column.height > stacked.height);
        let long = "a".repeat(400);
        assert!(long.len() > 16 * STACKED_MAX_LINES);
        assert!(fit(&Cells, &long, Second::AllowOnce, 200.0, true).cut_off);
    }

    #[test]
    fn stacked_buttons_go_one_above_the_other_only_when_they_do_not_fit_in_a_row() {
        assert_eq!(stack_buttons(300.0, 90.0, 150.0), (false, BUTTON_HEIGHT));
        let (column, height) = stack_buttons(220.0, 90.0, 150.0);
        assert!(column);
        assert!(height > BUTTON_HEIGHT * 2.0);
        let (_, wrapped) = stack_buttons(150.0, 90.0, 200.0);
        assert!(
            wrapped > height,
            "a title wider than the bar takes two lines"
        );
    }
}
