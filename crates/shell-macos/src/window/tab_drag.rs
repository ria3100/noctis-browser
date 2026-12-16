// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーのタブのドラッグによる並べ替え。

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSEvent, NSImage, NSImageView};
use objc2_foundation::NSPoint;

use crate::app::save_all_sessions;
use crate::ui::animation_duration;
use crate::window::sidebar::TabRowView;
use crate::window::{TabId, WindowController};

/// サイドバーでドラッグ中のタブ。
pub(crate) struct TabDrag {
    pub(crate) id: TabId,
    /// 押し始めた位置（ウィンドウ座標の y）
    pub(crate) start_y: f64,
    /// ドラッグ中にカーソルについて動く、行の見た目の写し（動き始めるまでは None）
    pub(crate) snapshot: Option<Retained<NSImageView>>,
    /// 写しの上端からつかんだ位置までの距離（一覧の座標）
    pub(crate) grab_offset: f64,
}

/// 押してからこれ以上上下に動かしたらドラッグとみなす（pt）
pub(crate) const TAB_DRAG_THRESHOLD: f64 = 4.0;

/// ドラッグ中にほかのタブが詰める・離したタブが収まるアニメーションの長さ（秒）
pub(crate) const TAB_MOVE_ANIMATION_DURATION: f64 = 0.15;

impl WindowController {
    /// サイドバーの行が押された。そのタブに切り替え、ドラッグに備える。
    pub(crate) fn begin_tab_drag(&self, row: &TabRowView, event: &NSEvent) {
        let index = self
            .ivars()
            .tab_rows
            .borrow()
            .iter()
            .position(|r| std::ptr::eq(&raw const *r.background, row));
        let Some(id) = index.and_then(|i| self.ivars().tabs.borrow().get(i).map(|t| t.id)) else {
            return;
        };
        self.ivars().tab_drag.replace(Some(TabDrag {
            id,
            start_y: event.locationInWindow().y,
            snapshot: None,
            grab_offset: 0.0,
        }));
        self.activate_tab(id);
    }

    /// ドラッグ中。行の写しをカーソルに合わせて動かし、写しの中心にいちばん近い位置へタブを移す。
    /// ほかの行はアニメーションで空いた場所へ詰める。
    pub(crate) fn continue_tab_drag(&self, event: &NSEvent) {
        let (Some(tab_list), Some(document)) = (
            self.ivars().tab_list.get(),
            self.ivars().tab_list_document.get(),
        ) else {
            return;
        };
        // タブが多くてスクロールするときは、端に寄せると自動でスクロールする
        document.autoscroll(event);
        let point = document.convertPoint_fromView(event.locationInWindow(), None);

        let mut drag = self.ivars().tab_drag.borrow_mut();
        let Some(drag) = drag.as_mut() else {
            return;
        };
        let Some(from) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .position(|t| t.id == drag.id)
        else {
            return;
        };
        // 行は tabs と同じ数だけある約束だが、ずれていても panic しないように get で引く
        let row_frame = |index: usize| {
            let rows = self.ivars().tab_rows.borrow();
            let row = &rows.get(index)?.background;
            Some(row.convertRect_toView(row.bounds(), Some(document)))
        };

        if drag.snapshot.is_none() {
            if (event.locationInWindow().y - drag.start_y).abs() < TAB_DRAG_THRESHOLD {
                return;
            }
            // 動き始めた。行の見た目を写して浮かせ、元の行は空けておく
            let Some(frame) = row_frame(from) else {
                return;
            };
            let rows = self.ivars().tab_rows.borrow();
            let Some(row) = rows.get(from).map(|r| &r.background) else {
                return;
            };
            let bounds = row.bounds();
            let Some(bitmap) = row.bitmapImageRepForCachingDisplayInRect(bounds) else {
                return;
            };
            row.cacheDisplayInRect_toBitmapImageRep(bounds, &bitmap);
            let image = NSImage::initWithSize(NSImage::alloc(), bounds.size);
            image.addRepresentation(&bitmap);
            let snapshot = NSImageView::imageViewWithImage(&image, self.mtm());
            snapshot.setFrame(frame);
            document.addSubview(&snapshot);
            row.setAlphaValue(0.0);
            drag.grab_offset = point.y - frame.origin.y;
            drag.snapshot = Some(snapshot);
        }
        let Some(snapshot) = &drag.snapshot else {
            return;
        };

        // 動かせるのは同じワークスペースの中だけ（ワークスペースごとにデータの保存先が違うため）
        let group = self.same_workspace_tabs(from);
        // 写しをカーソルについて動かす（そのワークスペースのタブの上端と下端の間に収める）
        let (Some(first), Some(last)) = (
            group.first().copied().and_then(row_frame),
            group.last().copied().and_then(row_frame),
        ) else {
            return;
        };
        // clamp は下限が上限を超えると panic するので max / min で収める
        let y = (point.y - drag.grab_offset)
            .max(first.origin.y)
            .min(last.origin.y);
        snapshot.setFrameOrigin(NSPoint::new(first.origin.x, y));

        // 写しの中心にいちばん近い行の位置へ移す
        let center = y + first.size.height / 2.0;
        let to = group
            .iter()
            .copied()
            .min_by(|a, b| {
                let distance = |i: usize| {
                    row_frame(i).map_or(f64::INFINITY, |frame| {
                        (frame.origin.y + frame.size.height / 2.0 - center).abs()
                    })
                };
                distance(*a).total_cmp(&distance(*b))
            })
            .unwrap_or(from);
        if to == from {
            return;
        }
        // タブと行を一緒に動かす（行は tabs と同じ順に並べる約束）
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let tab = tabs.remove(from);
            tabs.insert(to, tab);
            let mut rows = self.ivars().tab_rows.borrow_mut();
            let row = rows.remove(from);
            rows.insert(to, row);
        }
        self.arrange_tab_list(tab_list);
        let tab_list_for_animation = tab_list.retain();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(TAB_MOVE_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            tab_list_for_animation.layoutSubtreeIfNeeded();
        });
        NSAnimationContext::runAnimationGroup(&changes);
    }

    /// `index` のタブと同じワークスペースのタブの位置（tabs の中の位置。並びの順）
    fn same_workspace_tabs(&self, index: usize) -> Vec<usize> {
        let tabs = self.ivars().tabs.borrow();
        let workspace = tabs.get(index).map(|t| t.workspace.clone());
        tabs.iter()
            .enumerate()
            .filter(|(_, t)| Some(&t.workspace) == workspace.as_ref())
            .map(|(i, _)| i)
            .collect()
    }

    /// ドラッグを終えた。写しを行の位置へ戻してから消す。
    pub(crate) fn end_tab_drag(&self) {
        let Some(drag) = self.ivars().tab_drag.replace(None) else {
            return;
        };
        let (Some(snapshot), Some(document)) =
            (drag.snapshot, self.ivars().tab_list_document.get())
        else {
            return;
        };
        let Some(index) = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .position(|t| t.id == drag.id)
        else {
            snapshot.removeFromSuperview();
            return;
        };
        let Some(row) = self
            .ivars()
            .tab_rows
            .borrow()
            .get(index)
            .map(|r| r.background.clone())
        else {
            snapshot.removeFromSuperview();
            return;
        };
        let target = row.convertRect_toView(row.bounds(), Some(document));
        let snapshot_for_animation = snapshot.clone();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit がアニメーション中だけ有効なコンテキストを渡す。
            let context = unsafe { context.as_ref() };
            context.setDuration(animation_duration(TAB_MOVE_ANIMATION_DURATION));
            context.setAllowsImplicitAnimation(true);
            snapshot_for_animation.setFrame(target);
        });
        let completion = RcBlock::new(move || {
            snapshot.removeFromSuperview();
            row.setAlphaValue(1.0);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&completion));
        // 並べ替えた順で保存する
        save_all_sessions();
    }
}
