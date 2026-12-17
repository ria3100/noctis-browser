// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーのタブのドラッグによる並べ替えと、フォルダへの出し入れ。
//!
//! ドラッグ中の行の写しの中心にいちばん近いものへ、タブを動かす。
//! - タブの行: その行の位置へ移し、その行と同じフォルダに入れる（フォルダの外の行ならフォルダから出す）
//! - フォルダの見出し: そのフォルダの先頭に入れる（たたんでいれば開く）
//! - 一覧の末尾（最後の行の下）: フォルダから出して、スペースの最後に移す
//! - Split View の組のもう一方の行: 左右を入れ替える（サイドバーでは上下が入れ替わる）
//! - Split View の組のタブを、組の外（ほかの行・フォルダ・一覧の末尾）へ動かす: Split View をやめて、そこへ移す
//! - ほかのタブの行の真ん中に重ねて離す: そのタブと Split View にする（重ねたタブが左、ドラッグしたタブが右）。
//!   重ねている間は、その行を縁取る。ほかの行は、写しの中心が行の真ん中を越えてから詰める
//!
//! ピン留めしたタブは、ピン留めしたタブの中でだけ並べ替える（フォルダには入れない）。

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{NSAnimationContext, NSColor, NSEvent, NSImage, NSImageView, NSView};
use objc2_foundation::NSPoint;

use crate::app::save_all_sessions;
use crate::ui::animation_duration;
use crate::window::sidebar::{TAB_ROW_HEIGHT, TabRowView};
use crate::window::{TabId, WindowController};

/// ドラッグ中のタブを動かす先
#[derive(Clone, PartialEq, Debug)]
enum DropTarget {
    /// その位置（tabs の中の位置）のタブの行
    Row(usize),
    /// フォルダの見出し（フォルダの ID）
    Folder(String),
    /// 一覧の末尾
    End,
}

/// サイドバーでドラッグ中のタブ。
pub(crate) struct TabDrag {
    pub(crate) id: TabId,
    /// 押し始めた位置（ウィンドウ座標の y）
    pub(crate) start_y: f64,
    /// ドラッグ中にカーソルについて動く、行の見た目の写し（動き始めるまでは None）
    pub(crate) snapshot: Option<Retained<NSImageView>>,
    /// 写しの上端からつかんだ位置までの距離（一覧の座標）
    pub(crate) grab_offset: f64,
    /// 真ん中に重ねているタブの行（離すとそのタブと Split View にする）
    pub(crate) merge: Option<TabId>,
}

/// 押してからこれ以上上下に動かしたらドラッグとみなす（pt）
pub(crate) const TAB_DRAG_THRESHOLD: f64 = 4.0;

/// ドラッグ中にほかのタブが詰める・離したタブが収まるアニメーションの長さ（秒）
pub(crate) const TAB_MOVE_ANIMATION_DURATION: f64 = 0.15;

/// 写しの中心がほかの行の中心からこの距離（pt）の内にあれば、重ねているとみなす（離すと Split View）
const TAB_MERGE_ZONE: f64 = TAB_ROW_HEIGHT / 4.0;

/// 重ねている行の縁取りの太さ
const TAB_MERGE_BORDER_WIDTH: f64 = 2.0;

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
            merge: None,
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

        let mut guard = self.ivars().tab_drag.borrow_mut();
        let Some(drag) = guard.as_mut() else {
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

        // 写しをカーソルについて動かす（動かせる先のいちばん上と下の間に収める）
        let targets = self.drop_targets(from, document);
        let (Some(top), Some(bottom), Some(first)) = (
            targets.iter().map(|(y, _)| *y).reduce(f64::min),
            targets.iter().map(|(y, _)| *y).reduce(f64::max),
            row_frame(from),
        ) else {
            return;
        };
        let half = first.size.height / 2.0;
        // clamp は下限が上限を超えると panic するので max / min で収める
        let y = (point.y - drag.grab_offset)
            .max(top - half)
            .min(bottom - half);
        snapshot.setFrameOrigin(NSPoint::new(first.origin.x, y));

        let id = drag.id;
        let (target, merge) = self.choose_drop(id, from, targets, y + half, first.origin.y + half);
        let previous = std::mem::replace(&mut drag.merge, merge);
        // 一覧を並べ直す前に、ドラッグの状態の借用を返す
        drop(guard);
        if previous != merge {
            self.mark_merge_target(previous, false);
            self.mark_merge_target(merge, true);
        }
        if let Some(target) = target
            && self.move_dragged_tab(id, from, &target)
        {
            self.refresh_tab_list();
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
    }

    /// 写しの中心 `center` にいちばん近い先を選ぶ（`slot` はドラッグ中のタブの行の中心）。
    /// 動かす先と、重ねているタブ（離すと Split View にする）を返す。ほかのタブの行なら、真ん中に重ねている間は
    /// 動かさずに Split View の候補にし、真ん中を越えてから動かす（Split View の相手の行は、すぐ入れ替える）
    fn choose_drop(
        &self,
        id: TabId,
        from: usize,
        targets: Vec<(f64, DropTarget)>,
        center: f64,
        slot: f64,
    ) -> (Option<DropTarget>, Option<TabId>) {
        let nearest = targets
            .into_iter()
            .min_by(|a, b| (a.0 - center).abs().total_cmp(&(b.0 - center).abs()));
        match nearest {
            Some((row_y, DropTarget::Row(index))) if index != from => {
                let other = self.ivars().tabs.borrow().get(index).map(|t| t.id);
                let partner = other.is_some() && self.split_partner_of(id) == other;
                let passed = (row_y - slot).signum() == (center - row_y).signum();
                if !partner && (center - row_y).abs() <= TAB_MERGE_ZONE {
                    (None, other)
                } else if partner || passed {
                    (Some(DropTarget::Row(index)), None)
                } else {
                    (None, None)
                }
            }
            other => (other.map(|(_, target)| target), None),
        }
    }

    /// 重ねている行（`id` のタブ）を縁取る / 縁取りを外す
    fn mark_merge_target(&self, id: Option<TabId>, on: bool) {
        let Some(id) = id else {
            return;
        };
        let Some(index) = self.ivars().tabs.borrow().iter().position(|t| t.id == id) else {
            return;
        };
        if let Some(row) = self.ivars().tab_rows.borrow().get(index) {
            row.background
                .setBorderColor(&NSColor::controlAccentColor());
            row.background
                .setBorderWidth(if on { TAB_MERGE_BORDER_WIDTH } else { 0.0 });
        }
    }

    /// ドラッグ中のタブ（`from` の位置）を動かせる先と、その中心の y（一覧の座標）。
    /// 同じスペースの、見えているタブの行（ピン留めしているかが同じもの）と、フォルダの見出しと、一覧の末尾
    fn drop_targets(&self, from: usize, document: &NSView) -> Vec<(f64, DropTarget)> {
        let center = |view: &NSView| {
            let frame = view.convertRect_toView(view.bounds(), Some(document));
            frame.origin.y + frame.size.height / 2.0
        };
        let tabs = self.ivars().tabs.borrow();
        let rows = self.ivars().tab_rows.borrow();
        let Some(dragged) = tabs.get(from) else {
            return Vec::new();
        };
        let mut targets: Vec<(f64, DropTarget)> = tabs
            .iter()
            .zip(rows.iter())
            .enumerate()
            .filter(|(_, (tab, row))| {
                tab.space == dragged.space
                    && tab.pinned == dragged.pinned
                    && !row.background.isHidden()
            })
            .map(|(index, (_, row))| (center(&row.background), DropTarget::Row(index)))
            .collect();
        if dragged.pinned {
            return targets;
        }
        let space = dragged.space.as_deref();
        for header in self.ivars().folder_headers.borrow().iter() {
            if Some(header.space.as_str()) == space && !header.view.isHidden() {
                targets.push((center(&header.view), DropTarget::Folder(header.id.clone())));
            }
        }
        // 末尾は、いちばん下のものの 1 行下
        if let Some(last) = targets.iter().map(|(y, _)| *y).reduce(f64::max) {
            targets.push((last + TAB_ROW_HEIGHT, DropTarget::End));
        }
        targets
    }

    /// ドラッグ中のタブ（`from` の位置）を `target` へ動かす。動かしたら true
    fn move_dragged_tab(&self, id: TabId, from: usize, target: &DropTarget) -> bool {
        if let DropTarget::Row(index) = target
            && self.swap_split_by_drag(id, from, *index)
        {
            return true;
        }
        // 組のタブを組の外へ動かしたら、Split View をやめる（表示中のタブだけを残す）
        let leaves_split = self.split_partner_of(id).is_some() && *target != DropTarget::Row(from);
        if leaves_split {
            self.unsplit();
        }
        let split = self.ivars().split.get();
        let mut tabs = self.ivars().tabs.borrow_mut();
        let Some(dragged) = tabs.get(from) else {
            return false;
        };
        let pinned = dragged.pinned;
        let space = dragged.space.clone();
        // 行が並んでいるフォルダ（Split View の右のタブは、左のタブのところに並ぶ）
        let shown_folder = |index: usize| {
            let tab = tabs.get(index)?;
            let lead = split
                .filter(|(_, right)| *right == tab.id)
                .and_then(|(left, _)| tabs.iter().find(|t| t.id == left))
                .unwrap_or(tab);
            lead.folder.clone().filter(|_| !lead.pinned)
        };
        let (to, folder) = match target {
            DropTarget::Row(index) => (*index, shown_folder(*index)),
            DropTarget::Folder(folder) => {
                let first = tabs.iter().position(|t| {
                    t.id != id && !t.pinned && t.folder.as_deref() == Some(folder.as_str())
                });
                (first.unwrap_or(from), Some(folder.clone()))
            }
            DropTarget::End => {
                let last = tabs.iter().rposition(|t| t.space == space);
                (last.unwrap_or(from), None)
            }
        };
        // ピン留めしたタブはフォルダに入れない
        let folder = if pinned {
            tabs[from].folder.clone()
        } else {
            folder
        };
        if to == from && tabs[from].folder == folder {
            // 並びは変わらなくても、組から出したなら一覧を並べ直す
            return leaves_split;
        }
        let mut tab = tabs.remove(from);
        let to = to.min(tabs.len());
        tab.folder.clone_from(&folder);
        tabs.insert(to, tab);
        drop(tabs);
        let mut rows = self.ivars().tab_rows.borrow_mut();
        let row = rows.remove(from);
        let to = to.min(rows.len());
        rows.insert(to, row);
        drop(rows);
        // たたんだフォルダに入れたら開く
        if let (Some(folder), Some(space)) = (&folder, &space) {
            super::tab_groups::expand_folder(space, folder);
        }
        true
    }

    /// Split View の組の片方（`from` の位置）を、もう一方の行（`to` の位置）へドラッグしたら、左右を入れ替える。
    /// 組の場所（左のタブの位置とフォルダ）は変えないよう、2 つのタブの位置とフォルダも入れ替える。入れ替えたら true
    fn swap_split_by_drag(&self, id: TabId, from: usize, to: usize) -> bool {
        let Some((left, right)) = self.ivars().split.get() else {
            return false;
        };
        let partner = if id == left {
            right
        } else if id == right {
            left
        } else {
            return false;
        };
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let mut rows = self.ivars().tab_rows.borrow_mut();
            if from == to || from.max(to) >= tabs.len().min(rows.len()) || tabs[to].id != partner {
                return false;
            }
            let (folder_from, folder_to) = (tabs[from].folder.clone(), tabs[to].folder.clone());
            tabs.swap(from, to);
            rows.swap(from, to);
            tabs[from].folder = folder_from;
            tabs[to].folder = folder_to;
        }
        self.ivars().split.set(Some((right, left)));
        // 左右のページとアドレスバーを入れ替えた並びに置き直す
        self.layout_content();
        // ターミナルとエージェントのカラムは左のタブのものを出すので、入れ替わったタブのものにする
        self.sync_tab_panels();
        true
    }

    /// ドラッグを終えた。写しを行の位置へ戻してから消す。
    pub(crate) fn end_tab_drag(&self) {
        let Some(drag) = self.ivars().tab_drag.replace(None) else {
            return;
        };
        // 重ねて離したら、重ねたタブ（左）とドラッグしたタブ（右）で Split View にする
        if let Some(target) = drag.merge {
            self.mark_merge_target(Some(target), false);
            self.ivars().split.set(Some((target, drag.id)));
            self.activate_tab(drag.id);
            self.refresh_tab_list();
            if let Some(tab_list) = self.ivars().tab_list.get() {
                tab_list.layoutSubtreeIfNeeded();
            }
        }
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
