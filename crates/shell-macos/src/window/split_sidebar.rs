// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Split View pair in the sidebar: the two tab rows (left tab on top) share one background
//! and border so they read as a single group.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSStackView, NSTitlePosition, NSView, NSWindowOrderingMode,
};

use super::sidebar::TabRow;
use super::{Tab, WindowController};
use crate::ui::tokens::radius;

/// Group fill opacity, applied to the label color (light / dark appearance).
const SPLIT_GROUP_FILL_ALPHA: f64 = 0.05;
const SPLIT_GROUP_DARK_FILL_ALPHA: f64 = 0.1;

const SPLIT_GROUP_BORDER_WIDTH: f64 = 1.0;

/// Matches the tab row corner radius.
const SPLIT_GROUP_CORNER_RADIUS: f64 = radius::ROW;

impl WindowController {
    /// Appends a tab row to the sidebar list. Sets `split_shown` when a visible row belongs to the
    /// Split View pair, so `refresh_split_group` can show the group background.
    pub(crate) fn push_tab_row(
        &self,
        order: &mut Vec<Retained<NSView>>,
        (tab, row): (&Tab, &TabRow),
        hidden: bool,
        split_shown: &mut bool,
    ) {
        if !hidden && self.split_partner_of(tab.id).is_some() {
            *split_shown = true;
        }
        row.background.setHidden(hidden);
        order.push(Retained::into_super(Retained::into_super(
            row.background.clone(),
        )));
    }

    /// Fits the group background behind the current Split View rows, or hides it unless `shown`.
    pub(crate) fn refresh_split_group(&self, shown: bool) {
        let ivars = self.ivars();
        let Some(tab_list) = ivars.tab_list.get() else {
            return;
        };
        let group = ivars.split_group.get_or_init(|| make_split_group(tab_list));
        for constraint in ivars.split_group_constraints.borrow_mut().drain(..) {
            constraint.setActive(false);
        }
        let rows = ivars.split.get().and_then(|(left, right)| {
            let tabs = ivars.tabs.borrow();
            let rows = ivars.tab_rows.borrow();
            let row_of = |id| {
                tabs.iter()
                    .position(|t| t.id == id)
                    .and_then(|i| rows.get(i))
                    .map(|row| row.background.clone())
            };
            Some((row_of(left)?, row_of(right)?))
        });
        let Some((top, bottom)) = rows.filter(|_| shown) else {
            group.setHidden(true);
            return;
        };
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
        group.setFillColor(&crate::ui::label_fill_color(
            SPLIT_GROUP_FILL_ALPHA,
            SPLIT_GROUP_DARK_FILL_ALPHA,
        ));
        group.setBorderColor(&NSColor::separatorColor());
        group.setHidden(false);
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
