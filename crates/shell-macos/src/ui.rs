// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! AppKit の部品を作る小さな処理。

use crate::cocoa::keep_when_closed;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAutoresizingMaskOptions, NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor,
    NSGlassEffectView, NSGlassEffectViewStyle, NSImage, NSResponder, NSTitlePosition, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString};
use std::cell::Cell;
use std::ptr::NonNull;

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

define_class!(
    /// 中身が枠の外にはみ出していても、はみ出した部分のクリックを中身に届けるビュー
    /// （ツールバーが項目の高さを抑えるので、アドレスバーを上下にはみ出させて置くのに使う）。
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisOverflowView"]
    pub(crate) struct OverflowView;

    impl OverflowView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // point は親の座標。中身は自分の座標で調べる
            // SAFETY: 親のビューを読むだけ（保持して座標の変換に使い、すぐ手放す）
            let superview = unsafe { self.superview() };
            let local = self.convertPoint_fromView(point, superview.as_deref());
            let in_subview = self
                .subviews()
                .to_vec()
                .into_iter()
                .rev()
                .find_map(|subview| subview.hitTest(local));
            // SAFETY: NSView の同名のメソッドを呼ぶだけ
            in_subview.or_else(|| unsafe { msg_send![super(self), hitTest: point] })
        }
    }
);

impl OverflowView {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSView の init を呼ぶだけ
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// ツールバー・サイドバー・ページのまわりの背面のぼかしに重ねる、ウィンドウの背景色の濃さ
/// （非アクティブのとき。作った直後もこの濃さ）。Zen と同じ色の背景の上で測り、透け具合が近くなる値にした
const CHROME_BACKDROP_TINT_ALPHA: f64 = 0.25;

/// 同じく、アクティブのときの濃さ。非アクティブより少し濃くして、透け具合を抑える
const CHROME_BACKDROP_ACTIVE_TINT_ALPHA: f64 = 0.4;

/// 新しいタブのページの背面に重ねる濃さ（アクティブのとき）。
/// 文字を読みやすくするためサイドバーより濃くし、非アクティブより少し濃くして透け具合を抑える
const NEW_TAB_PAGE_ACTIVE_TINT_ALPHA: f64 = 0.85;

/// 同じく、非アクティブのときの濃さ（透ける割合 25%）
const NEW_TAB_PAGE_INACTIVE_TINT_ALPHA: f64 = 0.75;

/// 新しいタブのページの背面の、重ねる色の濃さを切り替える（非アクティブのときも透かす）
pub(crate) fn set_new_tab_page_backdrop_active(backdrop: &NSVisualEffectView, active: bool) {
    set_translucent_backdrop_active(
        backdrop,
        active,
        NEW_TAB_PAGE_ACTIVE_TINT_ALPHA,
        NEW_TAB_PAGE_INACTIVE_TINT_ALPHA,
    );
}

/// chrome_backdrop で作ったビューを、非アクティブのときも透かすようにして、ウィンドウがアクティブかどうかに
/// 合わせた濃さ（`active_alpha` / `inactive_alpha`）で色を重ねる
pub(crate) fn set_translucent_backdrop_active(
    backdrop: &NSVisualEffectView,
    active: bool,
    active_alpha: f64,
    inactive_alpha: f64,
) {
    // 既定の FollowsWindowActiveState では、非アクティブのときにぼかしが止まって不透明になる
    backdrop.setState(NSVisualEffectState::Active);
    set_chrome_backdrop_tint(backdrop, if active { active_alpha } else { inactive_alpha });
}

/// 背面に重ねる色
fn chrome_backdrop_tint(alpha: f64) -> Retained<NSColor> {
    NSColor::windowBackgroundColor().colorWithAlphaComponent(alpha)
}

/// ツールバー・サイドバー・ページのまわりの背面を、ウィンドウがアクティブかどうかに合わせる。
/// 非アクティブのときも不透明な灰色にせずぼかして透かし、アクティブのときは少し濃く重ねる
pub(crate) fn set_chrome_backdrop_active(backdrop: &NSVisualEffectView, active: bool) {
    set_translucent_backdrop_active(
        backdrop,
        active,
        CHROME_BACKDROP_ACTIVE_TINT_ALPHA,
        CHROME_BACKDROP_TINT_ALPHA,
    );
}

/// chrome_backdrop で作ったビューに重ねる色の濃さを、`alpha` にする
pub(crate) fn set_chrome_backdrop_tint(backdrop: &NSVisualEffectView, alpha: f64) {
    // 重ねる色の箱は、chrome_backdrop で最初に入れた子ビュー
    let subviews = backdrop.subviews();
    if let Some(tint) = subviews
        .firstObject()
        .and_then(|view| view.downcast::<NSBox>().ok())
    {
        // colorWithAlphaComponent は、その時点の描画の外観で色を決めてしまう。
        // テーマを切り替えた直後でも新しいテーマの色になるよう、このビューの外観で決める
        let color = Cell::new(None);
        let resolve = RcBlock::new(|| color.set(Some(chrome_backdrop_tint(alpha))));
        backdrop
            .effectiveAppearance()
            .performAsCurrentDrawingAppearance(&resolve);
        if let Some(color) = color.take() {
            tint.setFillColor(&color);
        }
    }
}

/// ビューの角を丸め、はみ出した中身を切る
pub(crate) fn round_corners(view: &NSView, radius: f64) {
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        // SAFETY: CALayer の cornerRadius（CGFloat）、cornerCurve（NSString の定数 continuous）、masksToBounds（BOOL）を設定する
        unsafe {
            let _: () = objc2::msg_send![&*layer, setCornerRadius: radius];
            let _: () =
                objc2::msg_send![&*layer, setCornerCurve: &*NSString::from_str("continuous")];
            let _: () = objc2::msg_send![&*layer, setMasksToBounds: true];
        }
    }
}

/// ツールバーとサイドバーの背面に敷く、ウィンドウの後ろ（デスクトップや他のウィンドウ）を
/// ぼかして透かすビュー。作った直後は、アクティブなときだけ透け、非アクティブなときは不透明な灰色になる。
/// ツールバー・サイドバー・ページのまわりは set_chrome_backdrop_active で、非アクティブでも透かす。
///
/// マテリアルは、色を残して透ける FullScreenUI（Popover は色が抜けて灰色寄りになる）。
/// そのままでは Zen より明るく透けるので、ウィンドウの背景色を薄く重ねて抑える。
pub(crate) fn chrome_backdrop(mtm: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let backdrop = NSVisualEffectView::new(mtm);
    backdrop.setMaterial(NSVisualEffectMaterial::FullScreenUI);
    backdrop.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    backdrop.setState(NSVisualEffectState::FollowsWindowActiveState);
    let tint = NSBox::new(mtm);
    tint.setBoxType(NSBoxType::Custom);
    tint.setTitlePosition(NSTitlePosition::NoTitle);
    tint.setBorderWidth(0.0);
    tint.setFillColor(&chrome_backdrop_tint(CHROME_BACKDROP_TINT_ALPHA));
    tint.setFrame(backdrop.bounds());
    tint.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    backdrop.addSubview(&tint);
    backdrop
}

/// ダークテーマのときに Glass の後ろに敷く下地の明るさ（暗いページの上と同じ見え方になる）
const DARK_GLASS_BACKING_WHITE: f64 = 0.07;

/// ダークテーマのときに Glass に重ねる黒の濃さ
const DARK_GLASS_TINT_ALPHA: f64 = 0.4;

/// ページの上に浮かべる Liquid Glass。ダークテーマのときは、明るいページの上でも黒いままにする。
///
/// Glass は後ろの明るさに合わせて明るく・暗くなるので、ダークテーマのときは後ろに暗い下地を敷き、
/// 黒を少し重ねる（tintColor だけでは、白いページの上で文字が暗い色になり、灰色にしかならない）。
/// 位置と大きさは `view` に設定する。中身は `glass` の contentView に置く。
pub(crate) struct FloatingGlass {
    pub(crate) view: Retained<NSView>,
    pub(crate) glass: Retained<NSGlassEffectView>,
    backing: Retained<NSBox>,
}

impl FloatingGlass {
    pub(crate) fn new(mtm: MainThreadMarker, frame: NSRect, corner_radius: f64) -> Self {
        let view = NSView::initWithFrame(NSView::alloc(mtm), frame);
        let fill = NSAutoresizingMaskOptions::ViewWidthSizable
            | NSAutoresizingMaskOptions::ViewHeightSizable;
        let bounds = view.bounds();
        let backing = NSBox::initWithFrame(NSBox::alloc(mtm), bounds);
        backing.setBoxType(NSBoxType::Custom);
        backing.setTitlePosition(NSTitlePosition::NoTitle);
        backing.setBorderWidth(0.0);
        backing.setCornerRadius(corner_radius);
        backing.setFillColor(&NSColor::colorWithWhite_alpha(
            DARK_GLASS_BACKING_WHITE,
            1.0,
        ));
        backing.setAutoresizingMask(fill);
        backing.setHidden(true);
        view.addSubview(&backing);
        let glass = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), bounds);
        glass.setStyle(NSGlassEffectViewStyle::Regular);
        glass.setCornerRadius(corner_radius);
        glass.setAutoresizingMask(fill);
        view.addSubview(&glass);
        Self {
            view,
            glass,
            backing,
        }
    }

    /// ウィンドウのテーマに合わせて、下地を出す・隠す（表示するたびと、ウィンドウが前面になったときに呼ぶ）
    pub(crate) fn refresh_theme(&self) {
        // SAFETY: AppKit が定義する定数を読むだけ
        let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[aqua, dark]);
        let is_dark = self
            .view
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&names)
            .is_some_and(|name| name.isEqualToString(dark));
        self.backing.setHidden(!is_dark);
        // 下地だけでは、まわりの明るいページを拾って灰色に寄るので、黒を少し重ねる
        let tint =
            is_dark.then(|| NSColor::blackColor().colorWithAlphaComponent(DARK_GLASS_TINT_ALPHA));
        self.glass.setTintColor(tint.as_deref());
    }
}

/// 文字の色を、ライトのテーマでは `light_alpha`、ダークのテーマでは `dark_alpha` の濃さにした色。
/// 描くときの外観で選ぶので、テーマを切り替えても塗り直さずに追従する
pub(crate) fn label_fill_color(light_alpha: f64, dark_alpha: f64) -> Retained<NSColor> {
    appearance_color(
        NSColor::labelColor().colorWithAlphaComponent(light_alpha),
        NSColor::labelColor().colorWithAlphaComponent(dark_alpha),
    )
}

/// ライトのテーマでは `light`、ダークのテーマでは `dark` になる色。
/// 描くときの外観で選ぶので、テーマを切り替えても塗り直さずに追従する
pub(crate) fn appearance_color(
    light: Retained<NSColor>,
    dark: Retained<NSColor>,
) -> Retained<NSColor> {
    let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit が、色を決めるあいだ有効な外観を渡す
        let appearance = unsafe { appearance.as_ref() };
        // SAFETY: AppKit が定義する定数を読むだけ
        let (aqua, dark_name) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[aqua, dark_name]);
        let is_dark = appearance
            .bestMatchFromAppearancesWithNames(&names)
            .is_some_and(|name| name.isEqualToString(dark_name));
        let color = if is_dark { &dark } else { &light };
        NonNull::from(&**color)
    });
    // SAFETY: 返す色は block が持っているので、block（色が持つ）が生きている間は有効
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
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
