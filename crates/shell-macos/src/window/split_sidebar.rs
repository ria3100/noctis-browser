// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Split View pairs in the sidebar: a pair's two tab rows (left tab on top) share one background
//! and border so they read as a single group.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSBox, NSBoxType, NSStackView, NSTitlePosition, NSView, NSWindowOrderingMode};

use super::sidebar::TabRow;
use super::{Tab, TabId, WindowController};
use crate::ui::tokens::{fill, radius};

const SPLIT_GROUP_BORDER_WIDTH: f64 = 1.0;

/// Matches the tab row corner radius.
const SPLIT_GROUP_CORNER_RADIUS: f64 = radius::ROW;

impl WindowController {
    /// Appends a tab row to the sidebar list. A visible left tab of a Split View pair is added to
    /// `split_shown`, for `refresh_split_groups` to show the pair's background.
    pub(crate) fn push_tab_row(
        &self,
        order: &mut Vec<Retained<NSView>>,
        (tab, row): (&Tab, &TabRow),
        hidden: bool,
        split_shown: &mut Vec<TabId>,
    ) {
        if !hidden && self.split_sides().iter().any(|(left, _)| *left == tab.id) {
            split_shown.push(tab.id);
        }
        row.background.setHidden(hidden);
        order.push(Retained::into_super(Retained::into_super(
            row.background.clone(),
        )));
    }

    /// Fits a group background behind the rows of each pair whose left tab is in `shown`.
    pub(crate) fn refresh_split_groups(&self, shown: &[TabId]) {
        let ivars = self.ivars();
        let Some(tab_list) = ivars.tab_list.get() else {
            return;
        };
        for constraint in ivars.split_group_constraints.borrow_mut().drain(..) {
            constraint.setActive(false);
        }
        let pairs: Vec<_> = {
            let tabs = ivars.tabs.borrow();
            let rows = ivars.tab_rows.borrow();
            let row_of = |id| {
                tabs.iter()
                    .position(|t| t.id == id)
                    .and_then(|i| rows.get(i))
                    .map(|row| row.background.clone())
            };
            self.split_sides()
                .into_iter()
                .filter(|(left, _)| shown.contains(left))
                .filter_map(|(left, right)| Some((row_of(left)?, row_of(right)?)))
                .collect()
        };
        let mut groups = ivars.split_groups.borrow_mut();
        while groups.len() < pairs.len() {
            groups.push(make_split_group(tab_list));
        }
        for group in groups.iter().skip(pairs.len()) {
            group.setHidden(true);
        }
        for (group, (top, bottom)) in groups.iter().zip(&pairs) {
            let constraints = [
                group.topAnchor().constraintEqualToAnchor(&top.topAnchor()),
                group
                    .bottomAnchor()
                    .constraintEqualToAnchor(&bottom.bottomAnchor()),
                group
                    .leadingAnchor()
                    .constraintEqualToAnchor(&top.leadingAnchor()),
                group
                    .trailingAnchor()
                    .constraintEqualToAnchor(&top.trailingAnchor()),
            ];
            for constraint in &constraints {
                constraint.setActive(true);
            }
            ivars
                .split_group_constraints
                .borrow_mut()
                .extend(constraints);
            // Recolor every time so a theme change picks up the new appearance.
            group.setFillColor(&fill::color(fill::HOVER));
            group.setBorderColor(&fill::border());
            group.setHidden(false);
        }
    }
}

/// Creates the group box behind the rows, outside the stack view's arranged subviews.
fn make_split_group(tab_list: &NSStackView) -> Retained<NSBox> {
    let group = NSBox::new(tab_list.mtm());
    group.setBoxType(NSBoxType::Custom);
    group.setTitlePosition(NSTitlePosition::NoTitle);
    group.setBorderWidth(SPLIT_GROUP_BORDER_WIDTH);
    group.setCornerRadius(SPLIT_GROUP_CORNER_RADIUS);
    group.setTranslatesAutoresizingMaskIntoConstraints(false);
    group.setHidden(true);
    tab_list.addSubview_positioned_relativeTo(&group, NSWindowOrderingMode::Below, None);
    group.retain()
}
