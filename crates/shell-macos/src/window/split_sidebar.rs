// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーの Split View の組。
//!
//! Split View の 2 つのタブの行を上下に並べ（左のタブが上、右のタブが下）、2 行の後ろに
//! 背景と枠を 1 枚敷いて、ひとつのグループに見せる。Split View をやめるのは、行の右クリックから。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSStackView, NSTitlePosition, NSView, NSWindowOrderingMode,
};

use super::sidebar::TabRow;
use super::{Tab, WindowController};

/// グループの背景の濃さ（文字の色に掛ける。ライトのテーマ / ダークのテーマ）
const SPLIT_GROUP_FILL_ALPHA: f64 = 0.05;
const SPLIT_GROUP_DARK_FILL_ALPHA: f64 = 0.1;

/// グループの枠の太さ
const SPLIT_GROUP_BORDER_WIDTH: f64 = 1.0;

/// グループの角の丸み（タブの行と同じ）
const SPLIT_GROUP_CORNER_RADIUS: f64 = 8.0;

impl WindowController {
    /// サイドバーの一覧にタブの行を加える。Split View の組の行を（隠さずに）並べたら、
    /// `split_shown` を立てる（あとで refresh_split_group がグループの背景を合わせる）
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

    /// Split View の 2 つの行の後ろの背景と枠を、いまの組の行に合わせる（`shown` でなければ隠す）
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
        // テーマを切り替えたときも新しい外観の色になるよう、合わせるたびに塗り直す
        group.setFillColor(&crate::ui::label_fill_color(
            SPLIT_GROUP_FILL_ALPHA,
            SPLIT_GROUP_DARK_FILL_ALPHA,
        ));
        group.setBorderColor(&NSColor::separatorColor());
        group.setHidden(false);
    }
}

/// グループの背景と枠を作り、一覧の中の行より奥に置く（一覧の並びには入れない）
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
