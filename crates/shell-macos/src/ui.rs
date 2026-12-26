// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Small helpers that build AppKit views.

pub(crate) mod button;
pub(crate) mod field;
pub(crate) mod form;
pub(crate) mod gallery;
pub(crate) mod help_button;
pub(crate) mod hover;
pub(crate) mod icon_button;
pub(crate) mod list_row;
pub(crate) mod live_menu;
pub(crate) mod multiline_field;
pub(crate) mod reveal;
pub(crate) mod row;
pub(crate) mod tokens;

use crate::cocoa::keep_when_closed;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAlert, NSAppearance, NSAppearanceCustomization,
    NSAppearanceNameAccessibilityHighContrastAqua,
    NSAppearanceNameAccessibilityHighContrastDarkAqua, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSApplication, NSAutoresizingMaskOptions, NSBackingStoreType, NSBox,
    NSBoxType, NSButton, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSFont,
    NSGlassEffectView, NSGlassEffectViewStyle, NSImage, NSResponder, NSTextField, NSTitlePosition,
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString};
use std::cell::Cell;
use std::ptr::NonNull;

/// Most characters of a URL or title handed to an AppKit view; pages can make them megabytes long,
/// which stalls layout. Copying and editing use the whole text.
const DISPLAY_MAX_CHARS: usize = 2048;

/// `text` cut to `DISPLAY_MAX_CHARS` characters (with "…") for showing in a view.
pub(crate) fn display_text(text: &str) -> std::borrow::Cow<'_, str> {
    match text.char_indices().nth(DISPLAY_MAX_CHARS) {
        Some((end, _)) => std::borrow::Cow::Owned(format!("{}…", &text[..end])),
        None => std::borrow::Cow::Borrowed(text),
    }
}

/// Text from a site or an extension shown inside Noctis's own message: on one line, without
/// control or direction-changing characters (which could fake where it ends), cut to `max`
/// characters with "…".
pub(crate) fn untrusted_line(text: &str, max: usize) -> String {
    let is_hidden = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{061C}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
            )
    };
    let line: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !is_hidden(*c))
        .collect();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

define_class!(
    /// Top-left origin, so scroll view contents stack from the top.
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

pub(crate) fn symbol_image(name: &str, description: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        Some(&NSString::from_str(description)),
    )
}

/// The symbol `name` centered in an image `width` wide, so that buttons with icons of different
/// widths before their titles start the titles at the same place.
pub(crate) fn symbol_in_column(
    name: &str,
    description: &str,
    width: f64,
) -> Option<Retained<NSImage>> {
    let symbol = symbol_image(name, description)?;
    let size = symbol.size();
    let handler = RcBlock::new(move |rect: NSRect| -> objc2::runtime::Bool {
        symbol.drawInRect(NSRect::new(
            NSPoint::new((rect.size.width - size.width) / 2.0, 0.0),
            size,
        ));
        objc2::runtime::Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(
        NSSize::new(width.max(size.width), size.height),
        false,
        &handler,
    );
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(&NSString::from_str(description)));
    Some(image)
}

/// Borderless SF Symbols button that sends `action` to `target`.
pub(crate) fn symbol_button(
    mtm: MainThreadMarker,
    symbol: &str,
    description: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let image =
        symbol_image(symbol, description).unwrap_or_else(|| panic!("SF Symbol {symbol} not found"));
    // SAFETY: `target` is a controller that outlives the button (AppKit holds targets weakly).
    let button =
        unsafe { NSButton::buttonWithImage_target_action(&image, Some(target), Some(action), mtm) };
    button.setBordered(false);
    button
}

/// Muted SF Symbols button for Auto Layout (inside the sidebar or address bar).
pub(crate) fn secondary_symbol_button(
    mtm: MainThreadMarker,
    symbol: &str,
    description: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let button = symbol_button(mtm, symbol, description, target, action);
    button.setContentTintColor(Some(&tokens::color::secondary_text()));
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    button
}

define_class!(
    /// Forwards clicks on subviews that overflow its bounds. Used for the address bar, which overflows
    /// vertically because the toolbar caps item height.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisOverflowView"]
    pub(crate) struct OverflowView;

    impl OverflowView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // `point` is in the superview's coordinates; subviews are tested in ours.
            // SAFETY: Reads the superview, retained only for the coordinate conversion.
            let superview = unsafe { self.superview() };
            let local = self.convertPoint_fromView(point, superview.as_deref());
            let in_subview = self
                .subviews()
                .to_vec()
                .into_iter()
                .rev()
                .find_map(|subview| subview.hitTest(local));
            // SAFETY: Calls NSView's implementation of the same method.
            in_subview.or_else(|| unsafe { msg_send![super(self), hitTest: point] })
        }
    }
);

impl OverflowView {
    pub(crate) fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: Calls NSView's `init`.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// Alpha of the window background color tinting the chrome's backdrop blur while inactive (and initially).
const CHROME_BACKDROP_TINT_ALPHA: f64 = 0.25;

/// Same, while active; slightly higher to reduce translucency.
const CHROME_BACKDROP_ACTIVE_TINT_ALPHA: f64 = 0.4;

/// New tab page backdrop tint while active; higher than the sidebar for legibility.
const NEW_TAB_PAGE_ACTIVE_TINT_ALPHA: f64 = 0.85;

/// Same, while inactive (25% translucent).
const NEW_TAB_PAGE_INACTIVE_TINT_ALPHA: f64 = 0.75;

/// Switches the new tab page backdrop tint; stays translucent while inactive.
pub(crate) fn set_new_tab_page_backdrop_active(backdrop: &NSVisualEffectView, active: bool) {
    set_translucent_backdrop_active(
        backdrop,
        active,
        NEW_TAB_PAGE_ACTIVE_TINT_ALPHA,
        NEW_TAB_PAGE_INACTIVE_TINT_ALPHA,
    );
}

/// Keeps a `chrome_backdrop` view translucent while inactive and tints it with `active_alpha` or
/// `inactive_alpha` depending on window state.
pub(crate) fn set_translucent_backdrop_active(
    backdrop: &NSVisualEffectView,
    active: bool,
    active_alpha: f64,
    inactive_alpha: f64,
) {
    // The default FollowsWindowActiveState stops the blur and turns opaque while inactive.
    backdrop.setState(NSVisualEffectState::Active);
    set_chrome_backdrop_tint(backdrop, if active { active_alpha } else { inactive_alpha });
}

fn chrome_backdrop_tint(alpha: f64) -> Retained<NSColor> {
    with_alpha(&tokens::color::window(), alpha)
}

/// Matches the chrome backdrop to the window's active state: translucent even while inactive, slightly
/// denser tint while active.
pub(crate) fn set_chrome_backdrop_active(backdrop: &NSVisualEffectView, active: bool) {
    set_translucent_backdrop_active(
        backdrop,
        active,
        CHROME_BACKDROP_ACTIVE_TINT_ALPHA,
        CHROME_BACKDROP_TINT_ALPHA,
    );
}

pub(crate) fn set_chrome_backdrop_tint(backdrop: &NSVisualEffectView, alpha: f64) {
    // The tint view is the first subview added by chrome_backdrop.
    let subviews = backdrop.subviews();
    if let Some(tint) = subviews
        .firstObject()
        .and_then(|view| view.downcast::<NSBox>().ok())
    {
        tint.setFillColor(&chrome_backdrop_tint(alpha));
    }
}

/// A single-line note in the small size and the secondary label color.
pub(crate) fn caption_label(mtm: MainThreadMarker, text: &str) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(tokens::text::caption())));
    label.setTextColor(Some(&tokens::color::secondary_text()));
    label
}

/// The faint, bordered box behind a large text field, rounded by `corner_radius`.
pub(crate) fn field_box(mtm: MainThreadMarker, corner_radius: f64) -> Retained<NSBox> {
    let field_box = NSBox::new(mtm);
    field_box.setBoxType(NSBoxType::Custom);
    field_box.setTitlePosition(NSTitlePosition::NoTitle);
    field_box.setBorderWidth(1.0);
    field_box.setCornerRadius(corner_radius);
    field_box.setFillColor(&tokens::fill::color(tokens::fill::HOVER));
    field_box.setBorderColor(&tokens::fill::border());
    field_box
}

/// Rounds the corners and clips overflowing content.
pub(crate) fn round_corners(view: &NSView, radius: f64) {
    view.setWantsLayer(true);
    if let Some(layer) = view.layer() {
        // SAFETY: Sets CALayer cornerRadius (CGFloat), cornerCurve (the `continuous` NSString constant) and masksToBounds (BOOL).
        unsafe {
            let _: () = objc2::msg_send![&*layer, setCornerRadius: radius];
            let _: () =
                objc2::msg_send![&*layer, setCornerCurve: &*NSString::from_str("continuous")];
            let _: () = objc2::msg_send![&*layer, setMasksToBounds: true];
        }
    }
}

/// Blurred, translucent backdrop showing what is behind the window, for the toolbar and sidebar.
/// Translucent only while active until set_chrome_backdrop_active is applied.
///
/// FullScreenUI keeps color through the blur (Popover desaturates to gray); a light tint of the
/// window background color keeps it from being too bright.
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

/// Brightness of the backing under the glass in dark theme, so it looks the same over light pages as over dark ones.
const DARK_GLASS_BACKING_WHITE: f64 = 0.07;

/// Alpha of the black tint over the glass in dark theme.
const DARK_GLASS_TINT_ALPHA: f64 = 0.4;

/// Liquid Glass floating over the page that stays dark in dark theme even over light pages.
///
/// Glass adapts to the brightness behind it, so dark theme adds a dark backing and a light black tint
/// (tintColor alone turns gray with dark text over white pages). Set the frame on `view`; put content in
/// `glass`'s contentView.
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

    /// Shows or hides the backing for the window's theme. Call on every show and when the window becomes key.
    pub(crate) fn refresh_theme(&self) {
        // SAFETY: Reads AppKit-defined constants.
        let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[aqua, dark]);
        let is_dark = self
            .view
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&names)
            .is_some_and(|name| name.isEqualToString(dark));
        self.backing.setHidden(!is_dark);
        // The backing alone picks up surrounding light pages and turns gray, so add a little black.
        let tint =
            is_dark.then(|| NSColor::blackColor().colorWithAlphaComponent(DARK_GLASS_TINT_ALPHA));
        self.glass.setTintColor(tint.as_deref());
    }
}

pub(crate) fn is_dark(appearance: &NSAppearance) -> bool {
    // SAFETY: Reads AppKit-defined constants.
    let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    appearance
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[aqua, dark]))
        .is_some_and(|name| name.isEqualToString(dark))
}

/// Whether `appearance` is one of the high-contrast ones used with Increase Contrast.
fn is_increased_contrast(appearance: &NSAppearance) -> bool {
    // SAFETY: Reads AppKit-defined constants.
    let names = unsafe {
        [
            NSAppearanceNameAqua,
            NSAppearanceNameDarkAqua,
            NSAppearanceNameAccessibilityHighContrastAqua,
            NSAppearanceNameAccessibilityHighContrastDarkAqua,
        ]
    };
    appearance
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&names))
        .is_some_and(|name| name.isEqualToString(names[2]) || name.isEqualToString(names[3]))
}

/// How much stronger fills are with Increase Contrast.
const INCREASED_CONTRAST_FILL_SCALE: f64 = 2.0;

/// Label color at `light_alpha` or `dark_alpha` by theme, stronger with Increase Contrast.
/// Resolved at draw time, so it follows theme and setting changes.
pub(crate) fn label_fill_color(light_alpha: f64, dark_alpha: f64) -> Retained<NSColor> {
    // The text color's own components: deriving from `labelColor` here would fix the fill to
    // whichever theme is current when it is created.
    let fill = |white: f64, alpha: f64| {
        let strong = (alpha * INCREASED_CONTRAST_FILL_SCALE).min(1.0);
        (
            NSColor::colorWithWhite_alpha(white, alpha),
            NSColor::colorWithWhite_alpha(white, strong),
        )
    };
    let (light, light_strong) = fill(0.0, light_alpha);
    let (dark, dark_strong) = fill(1.0, dark_alpha);
    let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit passes an appearance valid while the color is resolved.
        let appearance = unsafe { appearance.as_ref() };
        let dark_theme = is_dark(appearance);
        let strong = is_increased_contrast(appearance);
        let color = match (dark_theme, strong) {
            (false, false) => &light,
            (false, true) => &light_strong,
            (true, false) => &dark,
            (true, true) => &dark_strong,
        };
        NonNull::from(&**color)
    });
    // SAFETY: The color retains the provider block, which owns the returned colors.
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}

/// `base` at `alpha`, resolved for the theme it is drawn in. `colorWithAlphaComponent` alone
/// resolves `base` once, for the theme current when it is called.
pub(crate) fn with_alpha(base: &NSColor, alpha: f64) -> Retained<NSColor> {
    // SAFETY: Reads AppKit-defined constants.
    let names = unsafe {
        [
            NSAppearanceNameAqua,
            NSAppearanceNameDarkAqua,
            NSAppearanceNameAccessibilityHighContrastAqua,
            NSAppearanceNameAccessibilityHighContrastDarkAqua,
        ]
    };
    let [light, dark, light_strong, dark_strong] = names.map(|name| {
        let resolved = Cell::new(None);
        if let Some(appearance) = NSAppearance::appearanceNamed(name) {
            let resolve = RcBlock::new(|| resolved.set(Some(base.colorWithAlphaComponent(alpha))));
            appearance.performAsCurrentDrawingAppearance(&resolve);
        }
        resolved
            .take()
            .unwrap_or_else(|| base.colorWithAlphaComponent(alpha))
    });
    let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit passes an appearance valid while the color is resolved.
        let appearance = unsafe { appearance.as_ref() };
        let color = match (is_dark(appearance), is_increased_contrast(appearance)) {
            (false, false) => &light,
            (false, true) => &light_strong,
            (true, false) => &dark,
            (true, true) => &dark_strong,
        };
        NonNull::from(&**color)
    });
    // SAFETY: The color retains the provider block, which owns the returned colors.
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}

/// `light` or `dark` by theme. Resolved at draw time, so it follows theme changes.
pub(crate) fn appearance_color(
    light: Retained<NSColor>,
    dark: Retained<NSColor>,
) -> Retained<NSColor> {
    let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit passes an appearance valid while the color is resolved.
        let appearance = unsafe { appearance.as_ref() };
        // SAFETY: Reads AppKit-defined constants.
        let (aqua, dark_name) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let names = NSArray::from_slice(&[aqua, dark_name]);
        let is_dark = appearance
            .bestMatchFromAppearancesWithNames(&names)
            .is_some_and(|name| name.isEqualToString(dark_name));
        let color = if is_dark { &dark } else { &light };
        NonNull::from(&**color)
    });
    // SAFETY: The color retains the provider block, which owns the returned colors.
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}

/// Returns 0 when Reduce Motion is on, so changes apply immediately.
pub(crate) fn animation_duration(duration: f64) -> f64 {
    if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        0.0
    } else {
        duration
    }
}

/// Whether two references point to the same Objective-C object, regardless of type.
pub(crate) fn is_same_object<A: Message, B: Message>(a: &A, b: &B) -> bool {
    std::ptr::addr_eq(std::ptr::from_ref(a), std::ptr::from_ref(b))
}

/// Gives `panel`, shown over `window`, the appearance set on that window: child windows do not
/// inherit it. A window that sets none leaves the panel to follow the app.
pub(crate) fn match_appearance(panel: &objc2_app_kit::NSPanel, window: &objc2_app_kit::NSWindow) {
    panel.setAppearance(window.appearance().as_deref());
}

/// Auxiliary window (history, the tour, ...) that is kept when closed so it can be reopened.
pub(crate) fn make_panel_window(
    mtm: MainThreadMarker,
    size: NSSize,
    style: NSWindowStyleMask,
    title: &str,
) -> Retained<NSWindow> {
    // SAFETY: The new window is set not to release itself on close before it is returned.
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

/// Key code of Esc.
const ESCAPE_KEY_CODE: u16 = 53;
/// Key codes of Return and of Enter on the numeric keypad.
const RETURN_KEY_CODES: [u16; 2] = [36, 76];

/// Modifier keys held with the Return or Enter key being handled, if it is one. The field editor
/// turns these keys into insertNewline: only without ⌘.
pub(crate) fn current_return_key(mtm: MainThreadMarker) -> Option<NSEventModifierFlags> {
    NSApplication::sharedApplication(mtm)
        .currentEvent()
        .filter(|e| e.r#type() == NSEventType::KeyDown && RETURN_KEY_CODES.contains(&e.keyCode()))
        .map(|e| e.modifierFlags())
}

/// Removes its key monitor when dropped.
pub(crate) struct EscapeMonitor(Option<Retained<AnyObject>>);

impl Drop for EscapeMonitor {
    fn drop(&mut self) {
        if let Some(monitor) = self.0.take() {
            // SAFETY: The monitor was returned by addLocalMonitorForEventsMatchingMask_handler and
            // is removed only once.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    }
}

/// Confirmation of an action that cannot be undone: Cancel becomes the default button (Return)
/// and also answers Esc, and the confirm button is marked destructive. Keep the returned monitor
/// until the alert is answered.
pub(crate) fn cancel_by_default(
    alert: &NSAlert,
    confirm: &NSButton,
    cancel: &NSButton,
) -> EscapeMonitor {
    confirm.setKeyEquivalent(&NSString::from_str(""));
    confirm.setHasDestructiveAction(true);
    cancel.setKeyEquivalent(&NSString::from_str("\r"));
    close_on_escape(alert, cancel)
}

/// Adds a Cancel (or Close) button titled `title` that Esc presses. AppKit gives Esc only to a
/// button titled "Cancel" in English, so localized titles need it set.
pub(crate) fn add_cancel_button(alert: &NSAlert, title: &str) -> Retained<NSButton> {
    let button = alert.addButtonWithTitle(&NSString::from_str(title));
    button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    button
}

/// Esc presses `button` of `alert`, which keeps its own key equivalent (such as Return on the
/// default button). Keep the returned monitor until the alert is answered.
pub(crate) fn close_on_escape(alert: &NSAlert, button: &NSButton) -> EscapeMonitor {
    let window = alert.window();
    let button = button.retain();
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event.
        let event = unsafe { event.as_ref() };
        let in_alert = event.windowNumber() == window.windowNumber();
        if in_alert && event.keyCode() == ESCAPE_KEY_CODE {
            // SAFETY: Clicking the alert's own button with no sender.
            unsafe { button.performClick(None) };
            return std::ptr::null_mut();
        }
        std::ptr::from_ref(event).cast_mut()
    });
    // SAFETY: The handler returns the event unchanged or nil, as the API requires.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
    EscapeMonitor(monitor)
}

/// A question that grants something and should not be answered by a stray keystroke: Return does
/// nothing, Esc answers `deny`, and the keyboard focus starts on `focus` (with Full Keyboard Access
/// on), never on `allow`. `allow` is then chosen by clicking it, or by Space once focused. Call
/// after the alert's accessory view is set, and keep the returned monitor until it is answered.
pub(crate) fn no_default_button(
    alert: &NSAlert,
    allow: &NSButton,
    deny: &NSButton,
    focus: &NSView,
) -> EscapeMonitor {
    allow.setKeyEquivalent(&NSString::from_str(""));
    deny.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    alert.layout();
    let window = alert.window();
    window.setDefaultButtonCell(None);
    window.setAutorecalculatesKeyViewLoop(true);
    window.setInitialFirstResponder(Some(focus));
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit passes a valid event.
        let event = unsafe { event.as_ref() };
        let swallow = event.windowNumber() == window.windowNumber()
            && RETURN_KEY_CODES.contains(&event.keyCode());
        if swallow {
            std::ptr::null_mut()
        } else {
            std::ptr::from_ref(event).cast_mut()
        }
    });
    // SAFETY: The handler returns the event unchanged or nil, as the API requires.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
    EscapeMonitor(monitor)
}

/// Stops watching text fields when dropped (see `enable_when_filled`).
pub(crate) struct TextWatch(
    Vec<Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>>,
);

impl Drop for TextWatch {
    fn drop(&mut self) {
        let center = objc2_foundation::NSNotificationCenter::defaultCenter();
        for observer in self.0.drain(..) {
            // SAFETY: The observer was returned by addObserverForName and is removed only once.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
    }
}

/// Keeps `button` enabled only while every field in `fields` has text other than spaces. Keep the
/// returned value as long as the fields are shown.
pub(crate) fn enable_when_filled(
    button: &NSButton,
    fields: &[Retained<objc2_app_kit::NSTextField>],
) -> TextWatch {
    let fields: Vec<_> = fields.to_vec();
    let update = {
        let button = button.retain();
        let fields = fields.clone();
        move || {
            let filled = fields
                .iter()
                .all(|field| !field.stringValue().to_string().trim().is_empty());
            button.setEnabled(filled);
        }
    };
    update();
    let block = RcBlock::new(move |_: NonNull<objc2_foundation::NSNotification>| update());
    let center = objc2_foundation::NSNotificationCenter::defaultCenter();
    let observers = fields
        .iter()
        .map(|field| {
            // SAFETY: Text fields post this notification on the main thread, and without a queue
            // the block runs there synchronously; the observer is removed by TextWatch.
            unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(objc2_app_kit::NSControlTextDidChangeNotification),
                    Some(field),
                    None,
                    &block,
                )
            }
        })
        .collect();
    TextWatch(observers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_text_stays_on_one_short_line() {
        assert_eq!(untrusted_line("a\nb\r\tc", 10), "a b c");
        assert_eq!(untrusted_line("x\u{202E}gnp.exe\u{2069}", 20), "xgnp.exe");
        assert_eq!(untrusted_line("abcdef", 3), "abc…");
        assert_eq!(untrusted_line("あいう", 3), "あいう");
        assert_eq!(untrusted_line("  spaced   out \u{2028} ", 20), "spaced out");
    }

    #[test]
    fn display_text_cuts_long_text_at_a_character() {
        assert_eq!(display_text("short"), "short");
        let exact = "a".repeat(DISPLAY_MAX_CHARS);
        assert_eq!(display_text(&exact), exact);
        let long = "あ".repeat(DISPLAY_MAX_CHARS + 5);
        let shown = display_text(&long);
        assert_eq!(shown.chars().count(), DISPLAY_MAX_CHARS + 1);
        assert!(shown.ends_with('…'));
    }
}
