// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブを左右に分割して表示する（Split View）。
//! 「Split View」を始めると、表示中のタブ（左）の右に新しいタブを開いて組にする。サイドバーでは、
//! フォルダと同じ形の見出し「Split View」の下に 2 つのタブを並べる（`split_sidebar.rs`）。
//! ツールバーのアドレスバーも左右に分ける（`split_address.rs`）。
//!
//! 2 つのタブを 1 組にして、どちらかを表示しているあいだは板を左右に分けて両方を出す。
//! クリックしたほうが表示中のタブ（アドレスバーやメニューの対象）になり、縁取りで示す。
//! 組にないタブに切り替えると 1 枚の表示に戻り、組のタブに戻るとまた並ぶ。
//! 間の境目をドラッグすると左右の幅を変えられ、中央（50:50）の近くでは中央に吸い付く。
//! 境目をダブルクリックすると 50:50 に戻る。
//! 組と左右の割合はセッションに保存する。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilitySplitterRole, NSBox, NSBoxType, NSColor, NSCursor, NSEvent,
    NSMenu, NSResponder, NSTitlePosition, NSView, NSWindowOrderingMode,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebView;

use super::layout::{PAGE_CORNER_RADIUS, PAGE_MARGIN};
use super::{AddressText, TabId, WindowController, controller_for_view, save_all_sessions};
use crate::cocoa::menu_item;
use crate::ui::{is_same_object, round_corners};

/// 並べた 2 つのタブの間の幅
pub(super) const SPLIT_GAP: f64 = PAGE_MARGIN;

/// 表示中のほうの縁取りの太さと濃さ
const RIM_WIDTH: f64 = 2.0;
const RIM_ALPHA: f64 = 0.8;

/// 左の幅の割合の初期値（中央）
pub(crate) const DEFAULT_SPLIT_RATIO: f64 = 0.5;

/// 片側の最小の幅
const MIN_PANE_WIDTH: f64 = 200.0;

/// 境目を中央に吸い付かせる距離（中央からこれより近ければ 50:50 にする）
const SNAP_DISTANCE: f64 = 20.0;

/// 押してからこれ以上動かしたら、ドラッグとして扱う（クリックのときのわずかな動きでは幅を変えない）
const DRAG_THRESHOLD: f64 = 3.0;

/// 境目の操作の状態
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum SplitDrag {
    #[default]
    Idle,
    /// 押した（押した位置の x。ウィンドウの座標）
    Pressed(f64),
    /// ドラッグしている
    Dragging,
    /// ダブルクリックで 50:50 に戻した（離すまでドラッグを無視する）
    Reset,
}

/// 境目をつかめる幅（間の幅より少し広げて、つかみやすくする）
const DIVIDER_GRAB_WIDTH: f64 = SPLIT_GAP + 4.0;

define_class!(
    /// 並べた 2 つのタブの境目（ドラッグで左右の幅を変える）
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSplitDivider"]
    struct SplitDivider;

    impl SplitDivider {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::columnResizeCursor());
        }

        /// 押した。ダブルクリックなら 50:50 に戻し、離すまでドラッグを無視する
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                if event.clickCount() >= 2 {
                    app.ivars().split_drag.set(SplitDrag::Reset);
                    app.reset_split_ratio();
                } else {
                    app.ivars().split_drag.set(SplitDrag::Pressed(event.locationInWindow().x));
                }
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.drag_split_divider(event);
            }
        }

        /// 離した（ドラッグしていなければ幅は変えない）
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                if app.ivars().split_drag.get() == SplitDrag::Dragging {
                    app.drag_split_divider(event);
                }
                app.ivars().split_drag.set(SplitDrag::Idle);
                save_all_sessions();
            }
        }
    }
);

/// 境目の位置（板の左端からの距離）から、左の幅の割合を決める。中央の近くなら中央に吸い付く
fn ratio_for(x: f64, width: f64) -> f64 {
    let usable = width - SPLIT_GAP;
    if usable <= MIN_PANE_WIDTH * 2.0 {
        return DEFAULT_SPLIT_RATIO;
    }
    let left = (x - SPLIT_GAP / 2.0).clamp(MIN_PANE_WIDTH, usable - MIN_PANE_WIDTH);
    if (left - usable / 2.0).abs() <= SNAP_DISTANCE {
        DEFAULT_SPLIT_RATIO
    } else {
        left / usable
    }
}

/// 左の幅（割合と板の幅から。両側の最小の幅を守る）
fn left_width(ratio: f64, width: f64) -> f64 {
    let usable = width - SPLIT_GAP;
    if usable <= MIN_PANE_WIDTH * 2.0 {
        return (usable / 2.0).floor();
    }
    (usable * ratio)
        .round()
        .clamp(MIN_PANE_WIDTH, usable - MIN_PANE_WIDTH)
}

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

    /// 「表示」>「Split View」。分割していればやめ、していなければ表示中のタブの右に新しいタブを開いて組にする
    /// （新しいタブのページの入力欄を入力の対象にする）
    pub(crate) fn toggle_split_view(&self) {
        if self.split_partner().is_some() {
            self.unsplit();
            return;
        }
        let Some(left) = self.ivars().active_tab.get() else {
            return;
        };
        let space = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == left)
            .and_then(|t| t.space.clone());
        let configuration = self.configuration_for(space.as_deref());
        let web_view = self.insert_tab_after_active(
            space,
            &configuration,
            super::tabs::Activation::Background,
        );
        let Some(right) = self.tab_of(&web_view) else {
            return;
        };
        self.ivars().split.set(Some((left, right)));
        self.activate_tab(right);
        self.select_address_bar();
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
        let left_w = left_width(self.ivars().split_ratio.get(), size.width);
        let right_w = size.width - SPLIT_GAP - left_w;
        let pane = |x: f64, w: f64| {
            Some(NSRect::new(
                NSPoint::new(x, 0.0),
                NSSize::new(w, size.height),
            ))
        };
        if id == left {
            pane(0.0, left_w)
        } else if id == right {
            pane(size.width - right_w, right_w)
        } else {
            None
        }
    }

    /// Web ビューの角と縁取りを、並べているかに合わせる（page は板の枠）
    pub(super) fn layout_split(&self, page: NSRect) {
        self.apply_split_corners();
        self.layout_split_rim(page);
        self.layout_split_divider(page);
        // 左右の割合が変わったら、アドレスバーの幅も合わせる
        self.refresh_split_address();
    }

    /// 左の幅の割合（保存・復元用）
    pub(crate) fn split_ratio(&self) -> f64 {
        self.ivars().split_ratio.get()
    }

    pub(crate) fn set_split_ratio(&self, ratio: f64) {
        self.ivars().split_ratio.set(ratio.clamp(0.05, 0.95));
    }

    /// 境目をドラッグした（カーソルの位置に境目を動かす）
    fn drag_split_divider(&self, event: &NSEvent) {
        let Some(container) = self.ivars().container.get() else {
            return;
        };
        let location = event.locationInWindow();
        match self.ivars().split_drag.get() {
            SplitDrag::Dragging => {}
            SplitDrag::Pressed(start) if (location.x - start).abs() >= DRAG_THRESHOLD => {
                self.ivars().split_drag.set(SplitDrag::Dragging);
            }
            _ => return,
        }
        let point = container.convertPoint_fromView(location, None);
        let width = container.frame().size.width;
        self.ivars().split_ratio.set(ratio_for(point.x, width));
        self.layout_content();
    }

    /// 50:50 に戻す（境目のダブルクリック）
    fn reset_split_ratio(&self) {
        self.ivars().split_ratio.set(DEFAULT_SPLIT_RATIO);
        self.layout_content();
        save_all_sessions();
    }

    /// 境目のつかむ部分を、間に合わせて置く（並べていなければ隠す）
    fn layout_split_divider(&self, page: NSRect) {
        let shown = self.split_partner().is_some();
        let divider = match self.ivars().split_divider.get() {
            Some(divider) => divider,
            None if !shown => return,
            None => {
                let Some(container) = self.ivars().container.get() else {
                    return;
                };
                // SAFETY: 板の親のビュー（ウィンドウの中身）を引くだけ
                let Some(root) = (unsafe { container.superview() }) else {
                    return;
                };
                // SAFETY: SplitDivider は NSView の子クラスで、init で使える状態になる
                let divider: Retained<SplitDivider> =
                    unsafe { msg_send![SplitDivider::alloc(self.mtm()), init] };
                divider.setAccessibilityElement(true);
                // SAFETY: AppKit が定義する定数を読むだけ
                divider.setAccessibilityRole(Some(unsafe { NSAccessibilitySplitterRole }));
                divider.setAccessibilityLabel(Some(&NSString::from_str("Split View の幅")));
                let divider: Retained<NSView> = Retained::into_super(divider);
                root.addSubview_positioned_relativeTo(
                    &divider,
                    NSWindowOrderingMode::Above,
                    Some(container),
                );
                let _ = self.ivars().split_divider.set(divider);
                let Some(divider) = self.ivars().split_divider.get() else {
                    return;
                };
                divider
            }
        };
        divider.setHidden(!shown);
        if shown {
            let left_w = left_width(self.ivars().split_ratio.get(), page.size.width);
            let center = page.origin.x + left_w + SPLIT_GAP / 2.0;
            divider.setFrame(NSRect::new(
                NSPoint::new(center - DIVIDER_GRAB_WIDTH / 2.0, page.origin.y),
                NSSize::new(DIVIDER_GRAB_WIDTH, page.size.height),
            ));
            if let Some(window) = divider.window() {
                window.invalidateCursorRectsForView(divider);
            }
        }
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
                "Split View をやめる",
                Some(objc2::sel!(unsplitTabs:)),
                "",
            );
            crate::cocoa::TargetAction::set_target_action(&*item, self, objc2::sel!(unsplitTabs:));
            menu.addItem(&item);
        } else if active == Some(id) {
            let item = menu_item(mtm, "Split View", None, "");
            crate::cocoa::TargetAction::set_target_action(
                &*item,
                self,
                objc2::sel!(toggleSplitView:),
            );
            menu.addItem(&item);
        } else if active.is_some() {
            let item = menu_item(mtm, "表示中のタブと Split View", None, "");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_center() {
        let width = 1000.0 + SPLIT_GAP;
        // 中央から 20pt 以内は 50:50、それより離れていれば吸い付かない
        assert!((ratio_for(500.0 + SPLIT_GAP / 2.0 + 19.0, width) - 0.5).abs() < f64::EPSILON);
        assert!((ratio_for(500.0 + SPLIT_GAP / 2.0 - 19.0, width) - 0.5).abs() < f64::EPSILON);
        assert!((ratio_for(500.0 + SPLIT_GAP / 2.0 + 25.0, width) - 0.525).abs() < 1e-9);
        assert!((ratio_for(700.0 + SPLIT_GAP / 2.0, width) - 0.7).abs() < 1e-9);
    }

    #[test]
    fn keeps_minimum_width() {
        let width = 1000.0 + SPLIT_GAP;
        assert!((left_width(ratio_for(0.0, width), width) - MIN_PANE_WIDTH).abs() < f64::EPSILON);
        assert!((left_width(0.99, width) - (1000.0 - MIN_PANE_WIDTH)).abs() < f64::EPSILON);
    }
}
