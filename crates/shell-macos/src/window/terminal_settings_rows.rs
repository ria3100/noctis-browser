// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rows of the Terminal settings pane.

use crate::terminal_settings::{self as settings, FONT_SIZES, SCROLLBACK_SIZES, Theme};

// The changes, from either settings screen; each applies to open terminals at once.

pub(crate) fn set_theme(theme: Theme) {
    settings::set_theme(theme);
    crate::terminal::apply_settings();
}

pub(crate) fn set_theme_name(value: &str) {
    if value.trim() != settings::theme_name() {
        settings::set_theme_name(value);
        crate::terminal::apply_settings();
    }
}

pub(crate) fn set_font_family(value: &str) {
    if value.trim() != settings::font_family() {
        settings::set_font_family(value);
        crate::terminal::apply_settings();
    }
}

/// Ignores sizes that are not one of `FONT_SIZES`.
pub(crate) fn set_font_size(size: u32) {
    if FONT_SIZES.contains(&size) {
        settings::set_font_size(size);
        crate::terminal::apply_settings();
    }
}

/// Ignores sizes that are not one of `SCROLLBACK_SIZES`.
pub(crate) fn set_scrollback(megabytes: u32) {
    if SCROLLBACK_SIZES.contains(&megabytes) {
        settings::set_scrollback_megabytes(megabytes);
        crate::terminal::apply_settings();
    }
}

pub(crate) fn set_option_as_meta(on: bool) {
    settings::set_option_as_meta(on);
    crate::terminal::apply_settings();
}

/// Turning it off also removes what was saved.
pub(crate) fn set_restore_content(on: bool) {
    settings::set_restore_content(on);
    if !on {
        crate::terminal_restore::remove_saved();
    }
}

pub(crate) fn set_prevent_sleep(on: bool) {
    settings::set_prevent_sleep(on);
    crate::sleep_guard::refresh();
}
