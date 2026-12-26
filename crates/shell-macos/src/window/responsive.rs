// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Responsive design mode (Develop menu, per tab).
//!
//! A device bar sits at the top of the page area and the web view is sized to the chosen device and
//! centered, with matching user agent and devicePixelRatio. Devices larger than the area are shrunk with
//! the private `_setViewScale:` while keeping the device's layout width.

mod swift;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSControlSize, NSFont, NSMenuItem, NSPopUpButton, NSStackView,
    NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebView;

use crate::cocoa::{TargetAction, WebViewExt};
use crate::ui::tokens::{color, radius, spacing};
use crate::ui::{FlippedView, round_corners, symbol_button};
use crate::webkit::{set_device_scale_override, set_view_scale};
use crate::window::WindowController;

/// Device bar height, in points.
const BAR_HEIGHT: f64 = 40.0;

/// Margin around the device screen, in points.
const CANVAS_MARGIN: f64 = spacing::LARGE;

/// Width of the width/height fields, in points.
const SIZE_FIELD_WIDTH: f64 = 56.0;

/// Width/height limits, in points.
const MIN_SIZE: f64 = 200.0;
const MAX_SIZE: f64 = 4000.0;

/// iPhone user agent. iPad and Mac already send the default Mac user agent, so they are not overridden.
const IPHONE_USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X) \
AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1";

const SCALES: [f64; 3] = [1.0, 2.0, 3.0];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    IPhone,
    IPad,
    Mac,
}

/// Sizes are portrait, in points; Macs use the default resolution.
struct Device {
    model: &'static str,
    /// Screen size in the name, for models sold in several sizes.
    inches: Option<u8>,
    family: Family,
    width: f64,
    height: f64,
    scale: f64,
}

const fn device(
    model: &'static str,
    inches: Option<u8>,
    family: Family,
    width: f64,
    height: f64,
    scale: f64,
) -> Device {
    Device {
        model,
        inches,
        family,
        width,
        height,
        scale,
    }
}

impl Device {
    /// The name the agent uses.
    fn name(&self) -> String {
        match self.inches {
            Some(inches) => format!("{} {inches}-inch", self.model),
            None => self.model.to_owned(),
        }
    }

    fn label(&self) -> String {
        match self.inches {
            Some(inches) => tr!(
                "window-responsive-device-size",
                model = self.model,
                inches = inches
            ),
            None => self.model.to_owned(),
        }
    }
}

const DEVICES: &[Device] = &[
    device("iPhone SE", None, Family::IPhone, 375.0, 667.0, 2.0),
    device("iPhone 16e", None, Family::IPhone, 390.0, 844.0, 3.0),
    device("iPhone 17", None, Family::IPhone, 402.0, 874.0, 3.0),
    device("iPhone 17 Pro", None, Family::IPhone, 402.0, 874.0, 3.0),
    device("iPhone Air", None, Family::IPhone, 420.0, 912.0, 3.0),
    device("iPhone 17 Pro Max", None, Family::IPhone, 440.0, 956.0, 3.0),
    device("iPad mini", None, Family::IPad, 744.0, 1133.0, 2.0),
    device("iPad", None, Family::IPad, 820.0, 1180.0, 2.0),
    device("iPad Air", Some(11), Family::IPad, 820.0, 1180.0, 2.0),
    device("iPad Air", Some(13), Family::IPad, 1024.0, 1366.0, 2.0),
    device("iPad Pro", Some(11), Family::IPad, 834.0, 1210.0, 2.0),
    device("iPad Pro", Some(13), Family::IPad, 1032.0, 1376.0, 2.0),
    device("MacBook Air", Some(13), Family::Mac, 1470.0, 956.0, 2.0),
    device("MacBook Air", Some(15), Family::Mac, 1710.0, 1112.0, 2.0),
    device("MacBook Pro", Some(14), Family::Mac, 1512.0, 982.0, 2.0),
    device("MacBook Pro", Some(16), Family::Mac, 1728.0, 1117.0, 2.0),
];

/// iPhone 17.
const DEFAULT_DEVICE: usize = 2;

#[derive(Clone, Copy)]
pub(crate) struct Emulation {
    /// `None` once a size is entered manually.
    device: Option<usize>,
    width: f64,
    height: f64,
    scale: f64,
    /// Whether the iPhone user agent is set.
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

pub(crate) struct Bar {
    view: Retained<NSView>,
    content: Content,
    /// Background around the device.
    canvas: Retained<NSBox>,
}

enum Content {
    AppKit(Box<Controls>),
    /// The Swift bar (`NOCTIS_SWIFT_UI=1`) inside `view`.
    Swift(swift::SwiftBar),
}

struct Controls {
    devices: Retained<NSPopUpButton>,
    width: Retained<NSTextField>,
    height: Retained<NSTextField>,
    scales: Retained<NSPopUpButton>,
    user_agent: Retained<NSButton>,
}

impl WindowController {
    /// Develop menu: toggles the mode for the active tab.
    pub(crate) fn toggle_responsive_design_mode(&self) {
        let Some(active) = self.active_tab() else {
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

    pub(crate) fn responsive_active(&self) -> bool {
        self.active_emulation().is_some()
    }

    fn active_emulation(&self) -> Option<Emulation> {
        let active = self.active_tab()?;
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == active)
            .and_then(|t| t.responsive)
    }

    fn update_emulation(&self, change: impl FnOnce(&mut Emulation)) {
        let Some(active) = self.active_tab() else {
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

    pub(crate) fn responsive_device_selected(&self, popup: &NSPopUpButton) {
        let Ok(index) = usize::try_from(popup.selectedTag()) else {
            return;
        };
        if index < DEVICES.len() {
            self.update_emulation(|e| *e = Emulation::for_device(index));
        }
    }

    pub(crate) fn responsive_size_entered(&self) {
        let Some(Content::AppKit(bar)) = self.ivars().responsive_bar.get().map(|b| &b.content)
        else {
            return;
        };
        self.set_responsive_size(
            &bar.width.stringValue().to_string(),
            &bar.height.stringValue().to_string(),
        );
    }

    /// Takes the size fields' text. A field that is not a number keeps its size.
    fn set_responsive_size(&self, width: &str, height: &str) {
        let (width, height) = (entered_size(width), entered_size(height));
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

    pub(crate) fn responsive_rotate(&self) {
        self.update_emulation(|e| std::mem::swap(&mut e.width, &mut e.height));
    }

    pub(crate) fn responsive_scale_selected(&self, popup: &NSPopUpButton) {
        if let Some(scale) = usize::try_from(popup.selectedTag())
            .ok()
            .and_then(|i| SCALES.get(i))
        {
            self.update_emulation(|e| e.scale = *scale);
        }
    }

    pub(crate) fn responsive_toggle_mobile(&self) {
        self.update_emulation(|e| e.mobile = !e.mobile);
    }

    /// Shows or hides the bar and syncs its controls with the active tab.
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
        let bar = match &bar.content {
            Content::AppKit(controls) => controls,
            Content::Swift(swift) => {
                if let Some(tab) = self.active_tab() {
                    swift.update(tab, &emulation);
                }
                return;
            }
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

    /// Device bar, created on first use.
    fn responsive_bar(&self) -> &Bar {
        let ivars = self.ivars();
        ivars.responsive_bar.get_or_init(|| {
            let bar = self
                .make_swift_responsive_bar()
                .unwrap_or_else(|| self.make_responsive_bar());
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
        let canvas = make_canvas(mtm);

        let devices = device_popup(mtm);
        devices.set_target_action(self, sel!(responsiveDeviceSelected:));

        let size_field = || {
            let field = NSTextField::new(mtm);
            field.setAlignment(objc2_app_kit::NSTextAlignment::Center);
            field.setControlSize(NSControlSize::Small);
            field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                NSFont::smallSystemFontSize(),
                // SAFETY: Reads an immutable AppKit-defined constant.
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
        times.setTextColor(Some(&color::secondary_text()));

        let rotate = symbol_button(
            mtm,
            "rotate.right",
            &tr!("window-responsive-rotate"),
            self,
            sel!(responsiveRotate:),
        );
        rotate.setToolTip(Some(&NSString::from_str(&tr!("window-responsive-rotate"))));

        let scales = scale_popup(mtm);
        scales.setToolTip(Some(&NSString::from_str(&tr!("window-responsive-scale"))));
        scales.set_target_action(self, sel!(responsiveScaleSelected:));

        // SAFETY: Target and action are nil here and set right below with set_target_action.
        let user_agent = unsafe {
            NSButton::checkboxWithTitle_target_action(
                &NSString::from_str(&tr!("window-responsive-iphone-user-agent")),
                None,
                None,
                mtm,
            )
        };
        user_agent.set_target_action(self, sel!(responsiveToggleMobile:));

        let done = crate::cocoa::button(
            mtm,
            &tr!("window-responsive-done"),
            self,
            sel!(toggleResponsiveDesignMode:),
        );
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
        stack.setSpacing(spacing::STANDARD);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        // SAFETY: FlippedView subclasses NSView and is usable after `init`.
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
        Bar {
            view,
            content: Content::AppKit(Box::new(Controls {
                devices,
                width,
                height,
                scales,
                user_agent,
            })),
            canvas,
        }
    }

    /// Lays out the bar and the device background inside the page area `page`.
    pub(crate) fn layout_responsive(&self, page: NSRect) {
        let ivars = self.ivars();
        if let Some(bar) = ivars.responsive_bar.get() {
            bar.canvas.setFrame(page);
            bar.view
                .setFrame(bar_frame(page, self.responsive_side(bar, page.size)));
        }
    }

    /// The side of Split View the bar takes; the Swift bar folds what does not fit, so it takes
    /// the active one.
    fn responsive_side(&self, bar: &Bar, page: NSSize) -> Option<NSRect> {
        match bar.content {
            Content::AppKit(_) => None,
            Content::Swift(_) => self.active_tab().and_then(|id| self.split_frame(id, page)),
        }
    }

    /// Where the device bar is in the page area `page`, while the active tab shows it.
    pub(super) fn responsive_bar_frame(&self, page: NSRect) -> Option<NSRect> {
        let bar = self.ivars().responsive_bar.get()?;
        self.responsive_active()
            .then(|| bar_frame(page, self.responsive_side(bar, page.size)))
    }

    /// Web view frame within the page area of `size`; the whole area outside responsive mode.
    pub(crate) fn web_view_frame(emulation: Option<Emulation>, size: NSSize) -> (NSRect, f64) {
        let Some(emulation) = emulation else {
            return (NSRect::new(NSPoint::new(0.0, 0.0), size), 1.0);
        };
        // Shrink (never enlarge) to fit below the bar inside the margins.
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

/// The bar's strip along the top of `page`, or of `side` (relative to `page`).
fn bar_frame(page: NSRect, side: Option<NSRect>) -> NSRect {
    let (x, width) = side.map_or((0.0, page.size.width), |r| (r.origin.x, r.size.width));
    NSRect::new(
        NSPoint::new(
            page.origin.x + x,
            page.origin.y + page.size.height - BAR_HEIGHT,
        ),
        NSSize::new(width, BAR_HEIGHT),
    )
}

fn make_canvas(mtm: objc2::MainThreadMarker) -> Retained<NSBox> {
    let canvas = NSBox::new(mtm);
    canvas.setBoxType(NSBoxType::Custom);
    canvas.setTitlePosition(NSTitlePosition::NoTitle);
    canvas.setBorderWidth(0.0);
    canvas.setCornerRadius(radius::PANEL);
    canvas.setFillColor(&color::page());
    round_corners(&canvas, radius::PANEL);
    canvas
}

/// The size a field asks for, within the limits; `None` when it is not a number.
fn entered_size(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| !v.is_nan())
        .map(|v| v.round().clamp(MIN_SIZE, MAX_SIZE))
}

/// Tags are indices into DEVICES; separators divide iPhone, iPad and Mac.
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
        let item = crate::cocoa::menu_item(mtm, &device.label(), None, "");
        item.setTag(isize::try_from(index).unwrap_or_default());
        menu.addItem(&item);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let custom = crate::cocoa::menu_item(mtm, &tr!("window-responsive-custom"), None, "");
    custom.setTag(CUSTOM_TAG);
    custom.setEnabled(false);
    menu.addItem(&custom);
    devices
}

/// Tags are indices into SCALES.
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

const CUSTOM_TAG: isize = -1;

/// Viewport requested by the agent's `emulate`: a device name or a width and height.
pub(crate) struct ViewportRequest {
    pub(crate) device: Option<String>,
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) scale: Option<f64>,
    pub(crate) mobile: Option<bool>,
}

/// Device names shown to the agent.
pub(crate) fn device_names() -> Vec<String> {
    DEVICES.iter().map(Device::name).collect()
}

impl ViewportRequest {
    /// Errors if the device name is unknown.
    fn emulation(&self) -> Result<Emulation, String> {
        let mut emulation = match &self.device {
            Some(name) => {
                let index = DEVICES
                    .iter()
                    .position(|d| d.name().eq_ignore_ascii_case(name.trim()))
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
    /// Agent `emulate`: enters responsive mode for a tab, or leaves it with `None`. For the active tab,
    /// the user sees the bar and device size too.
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

/// Sets the emulated user agent and device scale, or restores defaults with `None`. Reloads if the user agent changed.
fn apply(web_view: &WKWebView, emulation: Option<Emulation>, user_agent_changed: bool) {
    set_device_scale_override(web_view, emulation.map_or(0.0, |e| e.scale));
    if emulation.is_none() {
        set_view_scale(web_view, 1.0);
    }
    if user_agent_changed {
        let user_agent = emulation
            .filter(|e| e.mobile)
            .map(|_| NSString::from_str(IPHONE_USER_AGENT));
        // SAFETY: Passes a user agent string, or nil to restore the default.
        unsafe { web_view.setCustomUserAgent(user_agent.as_deref()) };
        if web_view.url().is_some() {
            web_view.reload_page();
        }
    }
}

/// Applies the fit scale and compensates the device scale. Called from layout_content.
pub(crate) fn set_fit_scale(web_view: &WKWebView, emulation: Option<Emulation>, fit: f64) {
    if let Some(emulation) = emulation {
        set_view_scale(web_view, fit);
        // Shrinking also lowers devicePixelRatio by the same factor, so compensate.
        set_device_scale_override(web_view, emulation.scale / fit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_lies_along_the_top_of_the_page_or_of_one_side() {
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let page = rect(100.0, 8.0, 600.0, 500.0);
        let top = 508.0 - BAR_HEIGHT;
        assert_eq!(bar_frame(page, None), rect(100.0, top, 600.0, BAR_HEIGHT));
        let right = Some(rect(308.0, 0.0, 292.0, 500.0));
        assert_eq!(bar_frame(page, right), rect(408.0, top, 292.0, BAR_HEIGHT));
    }

    #[test]
    fn entered_sizes_are_rounded_and_limited() {
        for (text, size) in [
            (" 390 ", Some(390.0)),
            ("390.6", Some(391.0)),
            ("1", Some(MIN_SIZE)),
            ("-5", Some(MIN_SIZE)),
            ("99999", Some(MAX_SIZE)),
            ("inf", Some(MAX_SIZE)),
            ("", None),
            ("wide", None),
            ("NaN", None),
        ] {
            assert_eq!(entered_size(text), size, "{text:?}");
        }
    }
}
