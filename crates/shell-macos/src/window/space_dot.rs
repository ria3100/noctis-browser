// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A dot standing for a space (or a profile) in the row at the bottom of the sidebar, drawn in a
//! [`IconButton`] that is wider than the dot. Its size and brightness show whether its space is
//! current, and its color the space's mark.

use std::cell::Cell;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{NSBox, NSBoxType, NSColor, NSLayoutConstraint, NSTitlePosition};
use objc2_foundation::NSSize;

use super::tab_activity::{self, Dot};
use crate::ui::icon_button::IconButton;
use crate::ui::tokens::color;

const LARGE_SIZE: f64 = 8.0;
const SMALL_SIZE: f64 = 4.0;
/// Alpha of the label color for a plain dot, and for the current space's.
const ALPHA: f64 = 0.3;
const CURRENT_ALPHA: f64 = 0.42;
/// Alpha of a mark's color on a dot that is not the current space's.
const MARK_ALPHA: f64 = 0.6;
const RING_WIDTH: f64 = 1.5;

pub(super) struct SpaceDot {
    pub(super) button: Retained<IconButton>,
    dot: Retained<NSBox>,
    /// The dot's width and height.
    size: [Retained<NSLayoutConstraint>; 2],
    current: Cell<bool>,
    large: Cell<bool>,
    mark: Cell<Option<Dot>>,
}

impl SpaceDot {
    pub(super) fn new(mtm: MainThreadMarker, target: &AnyObject, action: Sel) -> Self {
        let button = IconButton::new_empty(mtm, target, action);
        let dot = NSBox::new(mtm);
        dot.setBoxType(NSBoxType::Custom);
        dot.setTitlePosition(NSTitlePosition::NoTitle);
        dot.setBorderWidth(0.0);
        dot.setContentViewMargins(NSSize::new(0.0, 0.0));
        dot.setTranslatesAutoresizingMaskIntoConstraints(false);
        dot.setWantsLayer(true);
        button.addSubview(&dot);
        let width = dot.widthAnchor().constraintEqualToConstant(LARGE_SIZE);
        let height = dot.heightAnchor().constraintEqualToConstant(LARGE_SIZE);
        for constraint in [
            dot.centerXAnchor()
                .constraintEqualToAnchor(&button.centerXAnchor()),
            dot.centerYAnchor()
                .constraintEqualToAnchor(&button.centerYAnchor()),
            width.clone(),
            height.clone(),
        ] {
            constraint.setActive(true);
        }
        let this = Self {
            button,
            dot,
            size: [width, height],
            current: Cell::new(false),
            large: Cell::new(true),
            mark: Cell::new(None),
        };
        this.apply();
        this
    }

    /// `large` gives every dot its full size, not only the current one.
    pub(super) fn set_look(&self, (current, large): (bool, bool)) {
        let changed =
            (self.current.replace(current), self.large.replace(large)) != (current, large);
        if changed {
            self.apply();
        }
    }

    /// `Dot::Hidden` for a plain dot.
    pub(super) fn set_mark(&self, mark: Dot) {
        let mark = (mark != Dot::Hidden).then_some(mark);
        if self.mark.replace(mark) != mark {
            self.apply();
        }
    }

    fn apply(&self) {
        let current = self.current.get();
        let mark = self.mark.get();
        // Marked dots keep their full size so the mark stays visible.
        let large = self.large.get() || current || mark.is_some();
        let diameter = if large { LARGE_SIZE } else { SMALL_SIZE };
        for constraint in &self.size {
            constraint.setConstant(diameter);
        }
        self.dot.setCornerRadius(diameter / 2.0);
        let alpha = match (mark, current) {
            (None, false) => ALPHA,
            (None, true) => CURRENT_ALPHA,
            (Some(_), false) => MARK_ALPHA,
            (Some(_), true) => 1.0,
        };
        let color = match mark {
            Some(Dot::Attention) => color::accent(),
            Some(Dot::Busy) => NSColor::systemYellowColor(),
            _ => color::text(),
        };
        let color = crate::ui::with_alpha(&color, alpha);
        if mark == Some(Dot::Unread) {
            self.dot.setFillColor(&NSColor::clearColor());
            self.dot.setBorderColor(&color);
            self.dot.setBorderWidth(RING_WIDTH);
        } else {
            self.dot.setFillColor(&color);
            self.dot.setBorderWidth(0.0);
        }
        tab_activity::set_blinking(&self.dot, mark == Some(Dot::Busy));
    }
}
