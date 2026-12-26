// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Toolbar icon buttons.
//!
//! On macOS 26 bordered toolbar items get a Liquid Glass platter and borderless ones show no
//! hover, so the toolbar uses `IconButton`, which shows its own background.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::NSImage;

use crate::ui::icon_button::IconButton;

/// Side of the square button, in points.
pub(crate) const TOOLBAR_BUTTON_SIZE: f64 = 29.0;

/// Leaves vertical room so the hover square, centered on the icon, does not clip
/// (AppKit draws the icon slightly off center).
pub(crate) const TOOLBAR_BUTTON_HEIGHT: f64 = 33.0;

/// An icon button sized for the toolbar.
pub(crate) fn toolbar_button(
    mtm: MainThreadMarker,
    image: Option<&NSImage>,
    label: &str,
    target: &AnyObject,
    action: Sel,
) -> Retained<IconButton> {
    let button = IconButton::new(mtm, label, target, action);
    button.set_background(TOOLBAR_BUTTON_SIZE, true);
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
