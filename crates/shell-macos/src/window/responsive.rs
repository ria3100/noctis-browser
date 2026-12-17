// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! レスポンシブデザインモード（Safari と同じく「開発」メニューから、タブごとに入る）。
//!
//! ページの板の上端に端末を選ぶバーを出し、Web ビューを選んだ端末の大きさにして板の中央に置く。
//! 端末を選ぶと、大きさ・User Agent・画面の倍率（devicePixelRatio）を合わせる。
//! 板より大きい端末は、非公開 API の `_setViewScale:` で縮めて見せる（レイアウトの幅は端末のまま）。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSControlSize, NSFont, NSMenuItem, NSPopUpButton,
    NSStackView, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebView;

use crate::cocoa::{TargetAction, WebViewExt};
use crate::ui::{FlippedView, round_corners, symbol_button};
use crate::webkit::{set_device_scale_override, set_view_scale};
use crate::window::WindowController;
use crate::window::layout::PAGE_CORNER_RADIUS;

/// 端末を選ぶバーの高さ
const BAR_HEIGHT: f64 = 40.0;

/// 端末の画面のまわりの余白
const CANVAS_MARGIN: f64 = 16.0;

/// 幅・高さの入力欄の幅
const SIZE_FIELD_WIDTH: f64 = 56.0;

/// 幅・高さの最小と最大（pt）
const MIN_SIZE: f64 = 200.0;
const MAX_SIZE: f64 = 4000.0;

/// iPhone の Safari の User Agent（iPad と Mac は Mac の Safari と同じなので上書きしない）
const IPHONE_USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) \
AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1";

/// 選べる画面の倍率
const SCALES: [f64; 3] = [1.0, 2.0, 3.0];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    IPhone,
    IPad,
    Mac,
}

/// 登録している端末（大きさは縦向きの pt。Mac は既定の解像度）
struct Device {
    name: &'static str,
    family: Family,
    width: f64,
    height: f64,
    scale: f64,
}

const fn device(name: &'static str, family: Family, width: f64, height: f64, scale: f64) -> Device {
    Device {
        name,
        family,
        width,
        height,
        scale,
    }
}

const DEVICES: &[Device] = &[
    device("iPhone SE", Family::IPhone, 375.0, 667.0, 2.0),
    device("iPhone 16e", Family::IPhone, 390.0, 844.0, 3.0),
    device("iPhone 17", Family::IPhone, 402.0, 874.0, 3.0),
    device("iPhone 17 Pro", Family::IPhone, 402.0, 874.0, 3.0),
    device("iPhone Air", Family::IPhone, 420.0, 912.0, 3.0),
    device("iPhone 17 Pro Max", Family::IPhone, 440.0, 956.0, 3.0),
    device("iPad mini", Family::IPad, 744.0, 1133.0, 2.0),
    device("iPad", Family::IPad, 820.0, 1180.0, 2.0),
    device("iPad Air 11 インチ", Family::IPad, 820.0, 1180.0, 2.0),
    device("iPad Air 13 インチ", Family::IPad, 1024.0, 1366.0, 2.0),
    device("iPad Pro 11 インチ", Family::IPad, 834.0, 1210.0, 2.0),
    device("iPad Pro 13 インチ", Family::IPad, 1032.0, 1376.0, 2.0),
    device("MacBook Air 13 インチ", Family::Mac, 1470.0, 956.0, 2.0),
    device("MacBook Air 15 インチ", Family::Mac, 1710.0, 1112.0, 2.0),
    device("MacBook Pro 14 インチ", Family::Mac, 1512.0, 982.0, 2.0),
    device("MacBook Pro 16 インチ", Family::Mac, 1728.0, 1117.0, 2.0),
];

/// 最初に選ぶ端末（iPhone 17）
const DEFAULT_DEVICE: usize = 2;

/// タブのレスポンシブデザインモードの状態
#[derive(Clone, Copy)]
pub(crate) struct Emulation {
    /// 選んだ端末（大きさを入力したら None）
    device: Option<usize>,
    width: f64,
    height: f64,
    scale: f64,
    /// iPhone の User Agent にしているか
    mobile: bool,
}

impl Emulation {
    fn for_device(index: usize) -> Self {
        let device = &DEVICES[index];
        Self {
            device: Some(index),
            width: device.width,
            height: device.height,
            scale: device.scale,
            mobile: device.family == Family::IPhone,
        }
    }
}

/// 端末を選ぶバーの部品
pub(crate) struct Bar {
    view: Retained<NSView>,
    devices: Retained<NSPopUpButton>,
    width: Retained<NSTextField>,
    height: Retained<NSTextField>,
    scales: Retained<NSPopUpButton>,
    user_agent: Retained<NSButton>,
    /// 端末のまわり（板の背景）
    canvas: Retained<NSBox>,
}

impl WindowController {
    /// 「開発」>「レスポンシブデザインモード」。表示中のタブで入る・出る
    pub(crate) fn toggle_responsive_design_mode(&self) {
        let Some(active) = self.ivars().active_tab.get() else {
            return;
        };
        let (web_view, emulation) = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == active) else {
                return;
            };
            tab.responsive = match tab.responsive {
                Some(_) => None,
                None => Some(Emulation::for_device(DEFAULT_DEVICE)),
            };
            (tab.web_view.clone(), tab.responsive)
        };
        apply(&web_view, emulation, true);
        self.refresh_responsive_bar();
        self.layout_content();
    }

    /// 表示中のタブがレスポンシブデザインモードか
    pub(crate) fn responsive_active(&self) -> bool {
        self.active_emulation().is_some()
    }

    fn active_emulation(&self) -> Option<Emulation> {
        let active = self.ivars().active_tab.get()?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == active)
            .and_then(|t| t.responsive)
    }

    /// 表示中のタブのレスポンシブデザインモードの状態を変える
    fn update_emulation(&self, change: impl FnOnce(&mut Emulation)) {
        let Some(active) = self.ivars().active_tab.get() else {
            return;
        };
        let changed = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == active) else {
                return;
            };
            let Some(emulation) = tab.responsive.as_mut() else {
                return;
            };
            let before_mobile = emulation.mobile;
            change(emulation);
            Some((
                tab.web_view.clone(),
                *emulation,
                before_mobile != emulation.mobile,
            ))
        };
        if let Some((web_view, emulation, user_agent_changed)) = changed {
            apply(&web_view, Some(emulation), user_agent_changed);
        }
        self.refresh_responsive_bar();
        self.layout_content();
    }

    /// バーの端末の選択
    pub(crate) fn responsive_device_selected(&self, popup: &NSPopUpButton) {
        let Ok(index) = usize::try_from(popup.selectedTag()) else {
            return;
        };
        if index < DEVICES.len() {
            self.update_emulation(|e| *e = Emulation::for_device(index));
        }
    }

    /// バーの幅・高さの入力
    pub(crate) fn responsive_size_entered(&self) {
        let Some(bar) = self.ivars().responsive_bar.get() else {
            return;
        };
        let read = |field: &NSTextField| {
            field
                .stringValue()
                .to_string()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| v.round().clamp(MIN_SIZE, MAX_SIZE))
        };
        let (width, height) = (read(&bar.width), read(&bar.height));
        self.update_emulation(|e| {
            if let Some(width) = width {
                e.width = width;
            }
            if let Some(height) = height {
                e.height = height;
            }
            e.device = None;
        });
    }

    /// バーの縦横の切り替え
    pub(crate) fn responsive_rotate(&self) {
        self.update_emulation(|e| std::mem::swap(&mut e.width, &mut e.height));
    }

    /// バーの画面の倍率の選択
    pub(crate) fn responsive_scale_selected(&self, popup: &NSPopUpButton) {
        if let Some(scale) = usize::try_from(popup.selectedTag())
            .ok()
            .and_then(|i| SCALES.get(i))
        {
            self.update_emulation(|e| e.scale = *scale);
        }
    }

    /// バーの User Agent の切り替え（iPhone / Mac）
    pub(crate) fn responsive_toggle_mobile(&self) {
        self.update_emulation(|e| e.mobile = !e.mobile);
    }

    /// 表示中のタブに合わせて、バーを出す・隠し、選択を合わせる
    pub(crate) fn refresh_responsive_bar(&self) {
        let emulation = self.active_emulation();
        if emulation.is_none() && self.ivars().responsive_bar.get().is_none() {
            return;
        }
        let bar = self.responsive_bar();
        bar.view.setHidden(emulation.is_none());
        bar.canvas.setHidden(emulation.is_none());
        let Some(emulation) = emulation else {
            return;
        };
        match emulation.device {
            Some(index) => {
                bar.devices
                    .selectItemWithTag(isize::try_from(index).unwrap_or_default());
            }
            None => {
                bar.devices.selectItemWithTag(CUSTOM_TAG);
            }
        }
        bar.width
            .setStringValue(&NSString::from_str(&format!("{}", emulation.width)));
        bar.height
            .setStringValue(&NSString::from_str(&format!("{}", emulation.height)));
        bar.user_agent.setState(if emulation.mobile {
            objc2_app_kit::NSControlStateValueOn
        } else {
            objc2_app_kit::NSControlStateValueOff
        });
        if let Some(index) = SCALES
            .iter()
            .position(|s| (*s - emulation.scale).abs() < f64::EPSILON)
        {
            bar.scales
                .selectItemWithTag(isize::try_from(index).unwrap_or_default());
        }
    }

    /// 端末を選ぶバー（初めてなら作る）
    fn responsive_bar(&self) -> &Bar {
        let ivars = self.ivars();
        ivars.responsive_bar.get_or_init(|| {
            let bar = self.make_responsive_bar();
            if let (Some(root), Some(container)) = (
                ivars.window.get().and_then(|w| w.contentView()),
                ivars.container.get(),
            ) {
                root.addSubview_positioned_relativeTo(
                    &bar.canvas,
                    NSWindowOrderingMode::Below,
                    Some(container),
                );
                root.addSubview_positioned_relativeTo(
                    &bar.view,
                    NSWindowOrderingMode::Above,
                    Some(container),
                );
            }
            bar
        })
    }

    fn make_responsive_bar(&self) -> Bar {
        let mtm = self.mtm();
        let canvas = NSBox::new(mtm);
        canvas.setBoxType(NSBoxType::Custom);
        canvas.setTitlePosition(NSTitlePosition::NoTitle);
        canvas.setBorderWidth(0.0);
        canvas.setCornerRadius(PAGE_CORNER_RADIUS);
        canvas.setFillColor(&NSColor::windowBackgroundColor());

        let devices = device_popup(mtm);
        devices.set_target_action(self, sel!(responsiveDeviceSelected:));

        let size_field = || {
            let field = NSTextField::new(mtm);
            field.setAlignment(objc2_app_kit::NSTextAlignment::Center);
            field.setControlSize(NSControlSize::Small);
            field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                NSFont::smallSystemFontSize(),
                // SAFETY: AppKit が定義する変更されない定数を読むだけ
                unsafe { objc2_app_kit::NSFontWeightRegular },
            )));
            field.set_target_action(self, sel!(responsiveSizeEntered:));
            field
                .widthAnchor()
                .constraintEqualToConstant(SIZE_FIELD_WIDTH)
                .setActive(true);
            field
        };
        let width = size_field();
        let height = size_field();
        let times = NSTextField::labelWithString(&NSString::from_str("×"), mtm);
        times.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let rotate = symbol_button(
            mtm,
            "rotate.right",
            "縦横を切り替える",
            self,
            sel!(responsiveRotate:),
        );
        rotate.setToolTip(Some(&NSString::from_str("縦横を切り替える")));

        let scales = scale_popup(mtm);
        scales.setToolTip(Some(&NSString::from_str("画面の倍率（devicePixelRatio）")));
        scales.set_target_action(self, sel!(responsiveScaleSelected:));

        // SAFETY: target と action は渡さず（nil）、すぐ下で set_target_action で設定する
        let user_agent = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str("iPhone の User Agent"),
                None,
                None,
                mtm,
            )
        };
        user_agent.set_target_action(self, sel!(responsiveToggleMobile:));

        let done = crate::cocoa::button(mtm, "終了", self, sel!(toggleResponsiveDesignMode:));
        done.setControlSize(NSControlSize::Small);

        for popup in [&devices, &scales] {
            popup.setControlSize(NSControlSize::Small);
            popup.setFont(Some(&NSFont::systemFontOfSize(
                NSFont::smallSystemFontSize(),
            )));
        }
        let views: [&NSView; 8] = [
            &devices,
            &width,
            &times,
            &height,
            &rotate,
            &scales,
            &user_agent,
            &done,
        ];
        let stack =
            NSStackView::stackViewWithViews(&objc2_foundation::NSArray::from_slice(&views), mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(8.0);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        // SAFETY: FlippedView は NSView の子クラスで、init で使える状態になる
        let flipped: Retained<FlippedView> =
            unsafe { objc2::msg_send![FlippedView::alloc(mtm), init] };
        let view: Retained<NSView> = Retained::into_super(flipped);
        view.addSubview(&stack);
        stack
            .centerXAnchor()
            .constraintEqualToAnchor(&view.centerXAnchor())
            .setActive(true);
        stack
            .centerYAnchor()
            .constraintEqualToAnchor(&view.centerYAnchor())
            .setActive(true);
        round_corners(&canvas, PAGE_CORNER_RADIUS);
        Bar {
            view,
            devices,
            width,
            height,
            scales,
            user_agent,
            canvas,
        }
    }

    /// ページの板（`page`）の中に、バーと端末のまわりの背景を置く
    pub(crate) fn layout_responsive(&self, page: NSRect) {
        let ivars = self.ivars();
        if let Some(bar) = ivars.responsive_bar.get() {
            bar.canvas.setFrame(page);
            bar.view.setFrame(NSRect::new(
                NSPoint::new(page.origin.x, page.origin.y + page.size.height - BAR_HEIGHT),
                NSSize::new(page.size.width, BAR_HEIGHT),
            ));
        }
    }

    /// タブの Web ビューの枠（板の中の座標。`size` は板の大きさ）。レスポンシブデザインモードでなければ板いっぱい
    pub(crate) fn web_view_frame(emulation: Option<Emulation>, size: NSSize) -> (NSRect, f64) {
        let Some(emulation) = emulation else {
            return (NSRect::new(NSPoint::new(0.0, 0.0), size), 1.0);
        };
        // バーの下の、余白を除いた場所に収まるように縮める（大きくはしない）
        let available = NSSize::new(
            (size.width - 2.0 * CANVAS_MARGIN).max(1.0),
            (size.height - BAR_HEIGHT - 2.0 * CANVAS_MARGIN).max(1.0),
        );
        let fit = (available.width / emulation.width)
            .min(available.height / emulation.height)
            .min(1.0);
        let shown = NSSize::new(
            (emulation.width * fit).round(),
            (emulation.height * fit).round(),
        );
        let origin = NSPoint::new(
            ((size.width - shown.width) / 2.0).round(),
            (size.height - BAR_HEIGHT - CANVAS_MARGIN - shown.height).round(),
        );
        (NSRect::new(origin, shown), fit)
    }
}

/// 端末を選ぶポップアップ（tag は DEVICES の位置。iPhone・iPad・Mac の間に区切りを入れる）
fn device_popup(mtm: objc2::MainThreadMarker) -> Retained<NSPopUpButton> {
    let devices =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    let menu = devices.menu().expect("pop-up button has a menu");
    let mut family = None;
    for (index, device) in DEVICES.iter().enumerate() {
        if family.is_some_and(|f| f != device.family) {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        family = Some(device.family);
        let item = crate::cocoa::menu_item(mtm, device.name, None, "");
        item.setTag(isize::try_from(index).unwrap_or_default());
        menu.addItem(&item);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let custom = crate::cocoa::menu_item(mtm, "カスタム", None, "");
    custom.setTag(CUSTOM_TAG);
    custom.setEnabled(false);
    menu.addItem(&custom);
    devices
}

/// 画面の倍率を選ぶポップアップ（tag は SCALES の位置）
fn scale_popup(mtm: objc2::MainThreadMarker) -> Retained<NSPopUpButton> {
    let scales =
        NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
    for (index, scale) in SCALES.iter().enumerate() {
        scales.addItemWithTitle(&NSString::from_str(&format!("{scale}x")));
        if let Some(item) = scales.lastItem() {
            item.setTag(isize::try_from(index).unwrap_or_default());
        }
    }
    scales
}

/// 「カスタム」の項目の tag
const CUSTOM_TAG: isize = -1;

/// エージェントの emulate で選ぶ画面の大きさ（端末の名前か、幅・高さ）
pub(crate) struct ViewportRequest {
    pub(crate) device: Option<String>,
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) scale: Option<f64>,
    pub(crate) mobile: Option<bool>,
}

/// エージェントに見せる、登録している端末の名前
pub(crate) fn device_names() -> Vec<&'static str> {
    DEVICES.iter().map(|d| d.name).collect()
}

impl ViewportRequest {
    /// レスポンシブデザインモードの状態にする（端末の名前が分からなければエラー）
    fn emulation(&self) -> Result<Emulation, String> {
        let mut emulation = match &self.device {
            Some(name) => {
                let index = DEVICES
                    .iter()
                    .position(|d| d.name.eq_ignore_ascii_case(name.trim()))
                    .ok_or_else(|| {
                        format!(
                            "unknown device {name}; known: {}",
                            device_names().join(", ")
                        )
                    })?;
                Emulation::for_device(index)
            }
            None => Emulation {
                device: None,
                width: 390.0,
                height: 844.0,
                scale: 2.0,
                mobile: false,
            },
        };
        if let Some(width) = self.width {
            emulation.width = width.clamp(MIN_SIZE, MAX_SIZE);
            emulation.device = None;
        }
        if let Some(height) = self.height {
            emulation.height = height.clamp(MIN_SIZE, MAX_SIZE);
            emulation.device = None;
        }
        if let Some(scale) = self.scale {
            emulation.scale = scale.clamp(1.0, 3.0);
        }
        if let Some(mobile) = self.mobile {
            emulation.mobile = mobile;
        }
        Ok(emulation)
    }
}

impl WindowController {
    /// タブをレスポンシブデザインモードにする・やめる（エージェントの emulate。None でやめる）。
    /// 表示中のタブなら、利用者にもバーと端末の大きさが見える
    pub(crate) fn emulate_viewport(
        &self,
        id: super::TabId,
        request: Option<&ViewportRequest>,
    ) -> Result<(), String> {
        let emulation = request.map(ViewportRequest::emulation).transpose()?;
        let changed = {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let Some(tab) = tabs.iter_mut().find(|t| t.id == id) else {
                return Err("the tab has been closed".into());
            };
            let mobile_before = tab.responsive.is_some_and(|e| e.mobile);
            tab.responsive = emulation;
            let mobile_after = emulation.is_some_and(|e| e.mobile);
            (tab.web_view.clone(), mobile_before != mobile_after)
        };
        apply(&changed.0, emulation, changed.1);
        self.refresh_responsive_bar();
        self.layout_content();
        Ok(())
    }
}

/// Web ビューに、レスポンシブデザインモードの User Agent と画面の倍率を設定する（None なら元に戻す）。
/// User Agent を変えたら読み込み直す
fn apply(web_view: &WKWebView, emulation: Option<Emulation>, user_agent_changed: bool) {
    set_device_scale_override(web_view, emulation.map_or(0.0, |e| e.scale));
    if emulation.is_none() {
        set_view_scale(web_view, 1.0);
    }
    if user_agent_changed {
        let user_agent = emulation
            .filter(|e| e.mobile)
            .map(|_| NSString::from_str(IPHONE_USER_AGENT));
        // SAFETY: User Agent の文字列（または nil で既定に戻す）を渡すだけ
        unsafe { web_view.setCustomUserAgent(user_agent.as_deref()) };
        if web_view.url().is_some() {
            web_view.reload_page();
        }
    }
}

/// Web ビューの縮める倍率と、画面の倍率を合わせる（layout_content から）
pub(crate) fn set_fit_scale(web_view: &WKWebView, emulation: Option<Emulation>, fit: f64) {
    if let Some(emulation) = emulation {
        set_view_scale(web_view, fit);
        // 縮めると devicePixelRatio も同じ割合で小さくなるので、その分を戻す
        set_device_scale_override(web_view, emulation.scale / fit);
    }
}
