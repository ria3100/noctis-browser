// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブを左右に並べて表示する（スプリットビュー）。
//!
//! 2 つのタブを 1 組にして、どちらかを表示しているあいだは板を左右に分けて両方を出す。
//! クリックしたほうが表示中のタブ（アドレスバーやメニューの対象）になり、縁取りで示す。
//! 組にないタブに切り替えると 1 枚の表示に戻り、組のタブに戻るとまた並ぶ。組はセッションに保存する。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, msg_send};
use objc2_app_kit::{NSBox, NSBoxType, NSColor, NSMenu, NSTitlePosition, NSWindowOrderingMode};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_web_kit::WKWebView;

use super::layout::{PAGE_CORNER_RADIUS, PAGE_MARGIN};
use super::{AddressText, TabId, WindowController};
use crate::cocoa::menu_item;
use crate::ui::{is_same_object, round_corners};

/// 並べた 2 つのタブの間の幅
const SPLIT_GAP: f64 = PAGE_MARGIN;

/// 表示中のほうの縁取りの太さと濃さ
const RIM_WIDTH: f64 = 2.0;
const RIM_ALPHA: f64 = 0.8;

/// Web ビューの角の丸みを変える（並べているときは丸め、戻したら 0 にする）
fn set_corner_radius(web_view: &WKWebView, rounded: bool) {
    if rounded {
        round_corners(web_view, PAGE_CORNER_RADIUS);
    } else if let Some(layer) = web_view.layer() {
        // SAFETY: CALayer の cornerRadius（CGFloat）を 0 に戻すだけ
        unsafe {
            let _: () = msg_send![&*layer, setCornerRadius: 0.0_f64];
        }
    }
}

impl WindowController {
    /// 表示中のタブと並べているタブ（並べていなければ None）
    pub(crate) fn split_partner(&self) -> Option<TabId> {
        let (left, right) = self.ivars().split.get()?;
        let active = self.ivars().active_tab.get()?;
        if active == left {
            Some(right)
        } else if active == right {
            Some(left)
        } else {
            None
        }
    }

    /// `id` のタブと組になっているタブ
    pub(super) fn split_partner_of(&self, id: TabId) -> Option<TabId> {
        let (left, right) = self.ivars().split.get()?;
        if id == left {
            Some(right)
        } else if id == right {
            Some(left)
        } else {
            None
        }
    }

    /// `id` のタブを、表示中のタブの右に並べる
    pub(crate) fn split_with(&self, id: TabId) {
        let Some(active) = self.ivars().active_tab.get() else {
            return;
        };
        if active == id {
            return;
        }
        self.ivars().split.set(Some((active, id)));
        self.activate_tab(active);
    }

    /// 並べるのをやめる（表示中のタブだけを残す）
    pub(crate) fn unsplit(&self) {
        self.ivars().split.set(None);
        if let Some(active) = self.ivars().active_tab.get() {
            self.activate_tab(active);
        }
    }

    /// 「表示」>「タブを並べて表示」。並べていれば戻し、並べていなければ次のタブ（なければ前のタブ）と並べる
    pub(crate) fn toggle_split_view(&self) {
        if self.split_partner().is_some() {
            self.unsplit();
            return;
        }
        let next = {
            let tabs = self.ivars().tabs.borrow();
            let active = self.ivars().active_tab.get();
            tabs.iter()
                .position(|t| Some(t.id) == active)
                .and_then(|index| {
                    tabs.get(index + 1)
                        .or_else(|| index.checked_sub(1).and_then(|i| tabs.get(i)))
                        .map(|t| t.id)
                })
        };
        if let Some(next) = next {
            self.split_with(next);
        }
    }

    /// 並べたタブの片方をクリックしたら、そちらを表示中のタブにする
    pub(crate) fn focus_split_web_view(&self, web_view: &WKWebView) {
        let id = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| is_same_object(&*t.web_view, web_view))
            .map(|t| t.id);
        let Some(id) = id else { return };
        if self.split_partner() != Some(id) {
            return;
        }
        self.ivars().active_tab.set(Some(id));
        self.refresh_tab_list();
        self.refresh_active_tab_info(AddressText::Replace);
        self.layout_content();
    }

    /// タブを閉じたとき、組から外す
    pub(super) fn forget_split_tab(&self, id: TabId) {
        if self.split_partner_of(id).is_some() {
            self.ivars().split.set(None);
        }
    }

    /// 並べているときの、`id` のタブの Web ビューの枠（板の中の座標）。並べていないタブは None
    pub(super) fn split_frame(&self, id: TabId, size: NSSize) -> Option<NSRect> {
        let (left, right) = self.ivars().split.get()?;
        self.split_partner()?;
        let width = ((size.width - SPLIT_GAP) / 2.0).floor();
        let pane = |x: f64| {
            Some(NSRect::new(
                NSPoint::new(x, 0.0),
                NSSize::new(width, size.height),
            ))
        };
        if id == left {
            pane(0.0)
        } else if id == right {
            pane(size.width - width)
        } else {
            None
        }
    }

    /// Web ビューの角と縁取りを、並べているかに合わせる（page は板の枠）
    pub(super) fn layout_split(&self, page: NSRect) {
        self.apply_split_corners();
        self.layout_split_rim(page);
    }

    /// Web ビューの角を、並べているかに合わせる
    fn apply_split_corners(&self) {
        for tab in self.ivars().tabs.borrow().iter() {
            let split = self.split_partner_of(tab.id).is_some() && self.split_partner().is_some();
            set_corner_radius(&tab.web_view, split);
        }
    }

    /// 表示中のほうの縁取りを、板（page。親のビューの座標）に合わせて置く
    fn layout_split_rim(&self, page: NSRect) {
        let active = self.ivars().active_tab.get();
        let half = active
            .filter(|_| self.split_partner().is_some())
            .and_then(|id| self.split_frame(id, page.size));
        let rim = match (self.ivars().split_rim.get(), half) {
            (Some(rim), _) => rim,
            (None, None) => return,
            (None, Some(_)) => {
                let Some(container) = self.ivars().container.get() else {
                    return;
                };
                // SAFETY: 板の親のビュー（ウィンドウの中身）を引くだけ
                let Some(root) = (unsafe { container.superview() }) else {
                    return;
                };
                let rim = NSBox::new(self.mtm());
                rim.setBoxType(NSBoxType::Custom);
                rim.setTitlePosition(NSTitlePosition::NoTitle);
                rim.setBorderWidth(0.0);
                rim.setCornerRadius(PAGE_CORNER_RADIUS + RIM_WIDTH);
                rim.setFillColor(&NSColor::controlAccentColor().colorWithAlphaComponent(RIM_ALPHA));
                root.addSubview_positioned_relativeTo(
                    &rim,
                    NSWindowOrderingMode::Below,
                    Some(container),
                );
                let _ = self.ivars().split_rim.set(rim);
                let Some(rim) = self.ivars().split_rim.get() else {
                    return;
                };
                rim
            }
        };
        match half {
            Some(half) => {
                rim.setHidden(false);
                rim.setFrame(NSRect::new(
                    NSPoint::new(
                        page.origin.x + half.origin.x - RIM_WIDTH,
                        page.origin.y + half.origin.y - RIM_WIDTH,
                    ),
                    NSSize::new(
                        half.size.width + RIM_WIDTH * 2.0,
                        half.size.height + RIM_WIDTH * 2.0,
                    ),
                ));
            }
            None => rim.setHidden(true),
        }
    }

    /// サイドバーのタブの行の右クリックのメニュー
    pub(super) fn tab_context_menu(&self, id: TabId) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let active = self.ivars().active_tab.get();
        if self.split_partner_of(id).is_some() {
            let item = menu_item(
                mtm,
                "並べて表示をやめる",
                Some(objc2::sel!(unsplitTabs:)),
                "",
            );
            crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(unsplitTabs:));
            menu.addItem(&item);
        } else if active.is_some() && active != Some(id) {
            let item = menu_item(mtm, "表示中のタブと並べて表示", None, "");
            crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(splitWithTab:));
            item.setTag(id.tag());
            menu.addItem(&item);
        }
        menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
        self.add_tab_group_items(&menu, id);
        let sleep = menu_item(mtm, "タブをスリープ", None, "");
        crate::cocoa::TargetAction::set_target_action(&*sleep, self, objc2::sel!(sleepTab:));
        sleep.setTag(id.tag());
        // スリープできないタブ（表示中など）では使えなくする
        sleep.setEnabled(self.can_sleep_tab(id));
        menu.setAutoenablesItems(false);
        menu.addItem(&sleep);
        menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
        let item = menu_item(mtm, "タブを閉じる", None, "");
        crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(closeTabMenuItem:));
        item.setTag(id.tag());
        menu.addItem(&item);
        menu
    }
}
