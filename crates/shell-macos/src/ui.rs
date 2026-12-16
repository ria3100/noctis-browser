// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AppKit の部品を作る小さな処理。

use crate::cocoa::keep_when_closed;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSImage, NSResponder, NSView, NSWindow,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};

define_class!(
    /// 上端を原点にするビュー（スクロールビューの中身を上から詰めるため）。
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFlippedView"]
    pub(crate) struct FlippedView;

    impl FlippedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

/// SF Symbols の画像。
pub(crate) fn symbol_image(name: &str, description: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        Some(&NSString::from_str(description)),
    )
}

/// SF Symbols の画像だけの、枠のないボタン。押すと `target` の `action` を呼ぶ
pub(crate) fn symbol_button(
    mtm: MainThreadMarker,
    symbol: &str,
    description: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let image = symbol_image(symbol, description)
        .unwrap_or_else(|| panic!("SF Symbol {symbol} が見つからない"));
    // SAFETY: target はボタンより長く生きるコントローラ（AppKit は target を弱参照で持つ）
    let button =
        unsafe { NSButton::buttonWithImage_target_action(&image, Some(target), Some(action), mtm) };
    button.setBordered(false);
    button
}

/// 自動レイアウトで置く、控えめな色の SF Symbols のボタン（サイドバーやアドレスバーの中のもの）
pub(crate) fn secondary_symbol_button(
    mtm: MainThreadMarker,
    symbol: &str,
    description: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let button = symbol_button(mtm, symbol, description, target, action);
    button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    button
}

/// アニメーションの時間。「視差効果を減らす」が入っていたら 0（アニメーションせずにすぐ切り替える）
pub(crate) fn animation_duration(duration: f64) -> f64 {
    if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        0.0
    } else {
        duration
    }
}

/// 2 つの参照が同じ Objective-C のオブジェクトを指しているか（型が違っても比べられる）
pub(crate) fn is_same_object<A: Message, B: Message>(a: &A, b: &B) -> bool {
    std::ptr::addr_eq(std::ptr::from_ref(a), std::ptr::from_ref(b))
}

/// ブラウザ以外の補助のウィンドウ（設定・履歴・ダウンロードなど）。閉じても解放せず、開き直せる
pub(crate) fn make_panel_window(
    mtm: MainThreadMarker,
    size: NSSize,
    style: NSWindowStyleMask,
    title: &str,
) -> Retained<NSWindow> {
    // SAFETY: 作ったばかりのウィンドウを、閉じても解放しない設定にしてから返す
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), size),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    keep_when_closed(&window);
    window.setTitle(&NSString::from_str(title));
    window
}
