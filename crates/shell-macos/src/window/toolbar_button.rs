// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! ツールバーのアイコンボタン（カーソルを乗せると角丸の背景が出る）と、それを置く項目。
//!
//! 標準のツールバーの項目は、macOS 26 では枠付きにすると Liquid Glass の台が付き、
//! 枠なしにするとカーソルを乗せても何も出ない。Zen と同じ見た目にするため、自前のボタンを置く。

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSButton, NSColor, NSControl, NSEvent, NSImage, NSImageScaling, NSResponder,
    NSStackView, NSToolbarItem, NSTrackingArea, NSTrackingAreaOptions,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

use crate::cocoa::TargetAction;
use crate::window::controller_for_window;
use crate::window::toolbar::toolbar_symbol;

/// ボタンの大きさ（正方形の一辺、pt）。Zen のツールバーのボタンと同じ
pub(crate) const TOOLBAR_BUTTON_SIZE: f64 = 29.0;

/// ボタンの高さ。背景（TOOLBAR_BUTTON_SIZE の正方形）をアイコンの中心に合わせても
/// はみ出さないよう、上下に少し余裕を持たせる（AppKit はアイコンを中央から少しずらして描く）
pub(crate) const TOOLBAR_BUTTON_HEIGHT: f64 = 33.0;

/// カーソルを乗せたときの背景の角の丸み
const TOOLBAR_BUTTON_CORNER_RADIUS: f64 = 6.0;

/// カーソルを乗せたとき・押しているときの背景の濃さ（文字色を薄くして使う）
const TOOLBAR_BUTTON_HOVER_ALPHA: f64 = 0.1;

const TOOLBAR_BUTTON_PRESSED_ALPHA: f64 = 0.18;

define_class!(
    /// カーソルを乗せると角丸の背景が出る、アイコンだけのボタン。
    /// ivars は、カーソルが乗っているかどうか。
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisToolbarButton"]
    #[ivars = Cell<bool>]
    pub(crate) struct ToolbarButton;

    impl ToolbarButton {
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking_areas(&self) {
            for area in self.trackingAreas() {
                self.removeTrackingArea(&area);
            }
            // 大きさが変わっても追従するよう、見えている範囲全体で受け取る
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveInActiveApp
                | NSTrackingAreaOptions::InVisibleRect;
            // SAFETY: owner は自分自身で、追跡領域より長く生きる（取り除くのも自分）。
            // userInfo は渡さない
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    options,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            // SAFETY: NSView の同名のメソッドを呼ぶだけ
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.set_hovered(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.set_hovered(false);
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, rect: NSRect) {
            if self.isEnabled() && (self.ivars().get() || self.isHighlighted()) {
                let alpha = if self.isHighlighted() {
                    TOOLBAR_BUTTON_PRESSED_ALPHA
                } else {
                    TOOLBAR_BUTTON_HOVER_ALPHA
                };
                NSColor::labelColor().colorWithAlphaComponent(alpha).setFill();
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    self.hover_rect(),
                    TOOLBAR_BUTTON_CORNER_RADIUS,
                    TOOLBAR_BUTTON_CORNER_RADIUS,
                )
                .fill();
            }
            // SAFETY: NSButton の同名のメソッドで、アイコンを描く
            let _: () = unsafe { msg_send![super(self), drawRect: rect] };
        }
    }
);

impl ToolbarButton {
    /// `identifier` は、有効・無効を問い合わせるときの名前（toolbar の ITEM_*）
    pub(crate) fn new(
        mtm: MainThreadMarker,
        identifier: &str,
        image: Option<&NSImage>,
        label: &str,
        target: &AnyObject,
        action: Sel,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        let frame = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(TOOLBAR_BUTTON_SIZE, TOOLBAR_BUTTON_HEIGHT),
        );
        // SAFETY: NSButton の指定イニシャライザ（NSView から継ぐ）を呼ぶ
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setIdentifier(Some(&NSString::from_str(identifier)));
        this.setBordered(false);
        this.setImage(image);
        this.setImageScaling(NSImageScaling::ScaleNone);
        this.setToolTip(Some(&NSString::from_str(label)));
        this.set_target_action(target, action);
        this.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this.widthAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_SIZE)
            .setActive(true);
        this.heightAnchor()
            .constraintEqualToConstant(TOOLBAR_BUTTON_HEIGHT)
            .setActive(true);
        this
    }

    /// カーソルを乗せたときの背景の範囲（アイコンを中心にした正方形）
    fn hover_rect(&self) -> NSRect {
        let bounds = self.bounds();
        let center_y = self
            .cell()
            .map_or(bounds.origin.y + bounds.size.height / 2.0, |cell| {
                let image = cell.imageRectForBounds(bounds);
                image.origin.y + image.size.height / 2.0
            });
        let size = TOOLBAR_BUTTON_SIZE;
        let y = (center_y - size / 2.0)
            .clamp(bounds.origin.y, bounds.origin.y + bounds.size.height - size);
        NSRect::new(
            NSPoint::new(bounds.origin.x, y),
            NSSize::new(bounds.size.width, size),
        )
    }

    /// カーソルが乗ったら、背景を出してアイコンを濃くする
    fn set_hovered(&self, hovered: bool) {
        self.ivars().set(hovered);
        let tint = if hovered {
            NSColor::labelColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.setContentTintColor(Some(&tint));
        NSView::setNeedsDisplay(self, true);
    }
}

define_class!(
    /// ToolbarButton を置く項目（1 つのボタンか、ボタンを並べた NSStackView）。
    /// ボタンを置いた項目は AppKit が有効・無効を判断しないので、ボタンごとに
    /// （ボタンの identifier で）ウィンドウに問い合わせて反映する。
    #[unsafe(super(NSToolbarItem, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisButtonToolbarItem"]
    pub(crate) struct ButtonToolbarItem;

    impl ButtonToolbarItem {
        #[unsafe(method(validate))]
        fn validate(&self) {
            let Some(view) = self.view() else {
                return;
            };
            let Some(controller) = view.window().and_then(|w| controller_for_window(&w)) else {
                return;
            };
            let buttons = match view.downcast::<NSStackView>() {
                Ok(stack) => stack.arrangedSubviews().to_vec(),
                Err(view) => vec![view],
            };
            for button in buttons {
                let Ok(button) = button.downcast::<NSButton>() else {
                    continue;
                };
                let Some(identifier) = button.identifier() else {
                    continue;
                };
                let (enabled, icon) = controller.toolbar_button_state(&identifier.to_string());
                button.setEnabled(enabled);
                // 再読み込み / 中止の切り替え
                if let Some((symbol, label)) = icon {
                    button.setImage(toolbar_symbol(symbol, label).as_deref());
                    button.setToolTip(Some(&NSString::from_str(label)));
                }
            }
        }
    }
);

impl ButtonToolbarItem {
    pub(crate) fn new(
        mtm: MainThreadMarker,
        identifier: &NSString,
        view: &NSView,
    ) -> Retained<Self> {
        // SAFETY: NSToolbarItem の指定イニシャライザを呼ぶ
        let this: Retained<Self> =
            unsafe { msg_send![Self::alloc(mtm), initWithItemIdentifier: identifier] };
        this.setView(Some(view));
        this
    }
}
