// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ページが要求するカーソルを NSCursor に対応させる。

use noctis_engine::CursorKind;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{ClassType, sel};
use objc2_app_kit::{
    NSCursor, NSCursorFrameResizeDirections as Directions, NSCursorFrameResizePosition as Position,
};

/// macOS 15 で追加されたカーソル API が使えるか。
fn has_class_method(selector: Sel) -> bool {
    NSCursor::class().metaclass().responds_to(selector)
}

fn frame_resize(position: Position) -> Option<Retained<NSCursor>> {
    has_class_method(sel!(frameResizeCursorFromPosition:inDirections:))
        .then(|| NSCursor::frameResizeCursorFromPosition_inDirections(position, Directions::All))
}

/// `CursorKind::Hidden` の場合は `None`（カーソルを隠す）。
/// 対応する公開 API がないもの（待機・ヘルプなど）は矢印にする。
#[allow(deprecated)] // resizeLeftCursor などは macOS 15 で非推奨だが、14 では代替がない
pub fn ns_cursor(kind: CursorKind) -> Option<Retained<NSCursor>> {
    let cursor = match kind {
        CursorKind::Hidden => return None,
        CursorKind::Default | CursorKind::Help | CursorKind::Wait | CursorKind::Progress => {
            NSCursor::arrowCursor()
        }
        CursorKind::Pointer => NSCursor::pointingHandCursor(),
        CursorKind::Text => NSCursor::IBeamCursor(),
        CursorKind::VerticalText => NSCursor::IBeamCursorForVerticalLayout(),
        CursorKind::Crosshair | CursorKind::Cell => NSCursor::crosshairCursor(),
        CursorKind::Move | CursorKind::Grab => NSCursor::openHandCursor(),
        CursorKind::Grabbing => NSCursor::closedHandCursor(),
        CursorKind::NotAllowed => NSCursor::operationNotAllowedCursor(),
        CursorKind::ContextMenu => NSCursor::contextualMenuCursor(),
        CursorKind::Copy => NSCursor::dragCopyCursor(),
        CursorKind::Alias => NSCursor::dragLinkCursor(),
        CursorKind::ZoomIn if has_class_method(sel!(zoomInCursor)) => NSCursor::zoomInCursor(),
        CursorKind::ZoomOut if has_class_method(sel!(zoomOutCursor)) => NSCursor::zoomOutCursor(),
        CursorKind::ZoomIn | CursorKind::ZoomOut => NSCursor::arrowCursor(),
        CursorKind::ResizeLeftRight => NSCursor::resizeLeftRightCursor(),
        CursorKind::ResizeUpDown => NSCursor::resizeUpDownCursor(),
        CursorKind::ResizeLeft => NSCursor::resizeLeftCursor(),
        CursorKind::ResizeRight => NSCursor::resizeRightCursor(),
        CursorKind::ResizeUp => NSCursor::resizeUpCursor(),
        CursorKind::ResizeDown => NSCursor::resizeDownCursor(),
        CursorKind::ResizeColumn if has_class_method(sel!(columnResizeCursor)) => {
            NSCursor::columnResizeCursor()
        }
        CursorKind::ResizeRow if has_class_method(sel!(rowResizeCursor)) => {
            NSCursor::rowResizeCursor()
        }
        CursorKind::ResizeColumn => NSCursor::resizeLeftRightCursor(),
        CursorKind::ResizeRow => NSCursor::resizeUpDownCursor(),
        CursorKind::ResizeNe | CursorKind::ResizeNeSw => {
            frame_resize(Position::TopRight).unwrap_or_else(NSCursor::arrowCursor)
        }
        CursorKind::ResizeNw | CursorKind::ResizeNwSe => {
            frame_resize(Position::TopLeft).unwrap_or_else(NSCursor::arrowCursor)
        }
        CursorKind::ResizeSe => {
            frame_resize(Position::BottomRight).unwrap_or_else(NSCursor::arrowCursor)
        }
        CursorKind::ResizeSw => {
            frame_resize(Position::BottomLeft).unwrap_or_else(NSCursor::arrowCursor)
        }
    };
    Some(cursor)
}
