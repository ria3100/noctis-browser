// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Toolbar icon buttons and the toolbar item that hosts them.
//!
//! On macOS 26 bordered toolbar items get a Liquid Glass platter and borderless ones show no
//! hover, so the toolbar uses `IconButton`, which shows its own background.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSButton, NSImage, NSStackView, NSToolbarItem, NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSObject, NSString};

use crate::ui::icon_button::IconButton;
use crate::window::controller_for_window;
use crate::window::toolbar::toolbar_symbol;

/// Side of the square button, in points.
pub(crate) const TOOLBAR_BUTTON_SIZE: f64 = 29.0;

/// Leaves vertical room so the hover square, centered on the icon, does not clip
/// (AppKit draws the icon slightly off center).
pub(crate) const TOOLBAR_BUTTON_HEIGHT: f64 = 33.0;

/// An icon button sized for the toolbar. `identifier` is the name used to query enabled state
/// (toolbar's `ITEM_*`).
pub(crate) fn toolbar_button(
    mtm: MainThreadMarker,
    identifier: &str,
    image: Option<&NSImage>,
    label: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<IconButton> {
    let button = IconButton::new(mtm, label, target, action);
    button.set_background(TOOLBAR_BUTTON_SIZE, true);
    button.setIdentifier(Some(&NSString::from_str(identifier)));
    button.setImage(image);
    button
        .widthAnchor()
        .constraintEqualToConstant(TOOLBAR_BUTTON_SIZE)
        .setActive(true);
    button
        .heightAnchor()
        .constraintEqualToConstant(TOOLBAR_BUTTON_HEIGHT)
        .setActive(true);
    button
}

define_class!(
    /// Item hosting a toolbar button or an NSStackView of them. AppKit does not validate items
    /// with custom views, so each button's enabled state is queried from the window by its identifier.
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
                if let Some((symbol, label)) = icon {
                    button.setImage(toolbar_symbol(symbol, &label).as_deref());
                    button.setToolTip(Some(&NSString::from_str(&label)));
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
        // SAFETY: Calls NSToolbarItem's designated initializer.
        let this: Retained<Self> =
            unsafe { msg_send![Self::alloc(mtm), initWithItemIdentifier: identifier] };
        this.setView(Some(view));
        this
    }
}
