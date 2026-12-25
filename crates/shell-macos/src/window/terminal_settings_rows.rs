// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Rows of the Terminal settings pane.

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{NSPopUpButton, NSSwitch, NSTextField, NSView};
use objc2_foundation::NSString;

use super::WindowController;
use super::settings_window::Row;
use crate::cocoa::TargetAction;
use crate::terminal_settings::{self as settings, FONT_SIZES, SCROLLBACK_SIZES, Theme};

const FIELD_WIDTH: f64 = 200.0;

impl WindowController {
    /// Theme, Ghostty theme, font and font size.
    pub(super) fn terminal_appearance_rows(&self) -> Vec<Row> {
        let themes: Vec<String> = Theme::ALL.iter().map(|t| t.title()).collect();
        let current_theme = settings::theme();
        let sizes: Vec<String> = FONT_SIZES
            .iter()
            .map(|&s| {
                if s == 0 {
                    tr!("settings-terminal-from-ghostty")
                } else {
                    tr!("settings-terminal-points", size = s)
                }
            })
            .collect();
        let popup = |titles: &[String], selected: usize, action: Sel| {
            let items: Vec<(&str, isize)> = titles.iter().map(|t| (t.as_str(), 0)).collect();
            self.settings_popup(&items, selected, action)
        };
        vec![
            Row {
                title: tr!("settings-terminal-theme"),
                description: None,
                help: Some(tr!("settings-terminal-theme-description")),
                reveal: false,
                control: popup(
                    &themes,
                    Theme::ALL
                        .iter()
                        .position(|&t| t == current_theme)
                        .unwrap_or(0),
                    sel!(terminalThemeChanged:),
                ),
            },
            Row {
                title: tr!("settings-terminal-theme-name"),
                description: None,
                help: Some(tr!("settings-terminal-theme-name-description")),
                reveal: false,
                control: self
                    .settings_text_field(&settings::theme_name(), sel!(terminalThemeNameChanged:)),
            },
            Row {
                title: tr!("settings-terminal-font"),
                description: None,
                help: None,
                reveal: false,
                control: self
                    .settings_text_field(&settings::font_family(), sel!(terminalFontChanged:)),
            },
            Row {
                title: tr!("settings-terminal-font-size"),
                description: None,
                help: None,
                reveal: false,
                control: popup(
                    &sizes,
                    FONT_SIZES
                        .iter()
                        .position(|&s| s == settings::font_size())
                        .unwrap_or(0),
                    sel!(terminalFontSizeChanged:),
                ),
            },
        ]
    }

    /// Scrollback, then the switches.
    pub(super) fn terminal_behavior_rows(&self) -> Vec<Row> {
        let scrollback: Vec<String> = SCROLLBACK_SIZES
            .iter()
            .map(|&s| {
                if s == 0 {
                    tr!("settings-terminal-from-ghostty")
                } else {
                    tr!("settings-terminal-megabytes", size = s)
                }
            })
            .collect();
        let items: Vec<(&str, isize)> = scrollback.iter().map(|t| (t.as_str(), 0)).collect();
        let mut rows = vec![Row {
            title: tr!("settings-terminal-scrollback"),
            description: Some(tr!("settings-terminal-scrollback-description")),
            help: None,
            reveal: false,
            control: self.settings_popup(
                &items,
                SCROLLBACK_SIZES
                    .iter()
                    .position(|&s| s == settings::scrollback_megabytes())
                    .unwrap_or(0),
                sel!(terminalScrollbackChanged:),
            ),
        }];
        rows.extend(self.terminal_switch_rows());
        rows
    }

    fn terminal_switch_rows(&self) -> Vec<Row> {
        vec![
            Row {
                title: tr!("settings-terminal-option-as-meta"),
                description: None,
                help: Some(tr!("settings-terminal-option-as-meta-description")),
                reveal: false,
                control: self.settings_switch(
                    settings::option_as_meta(),
                    sel!(terminalOptionAsMetaChanged:),
                ),
            },
            Row {
                title: tr!("settings-terminal-notify"),
                description: None,
                help: Some(tr!("settings-terminal-notify-description")),
                reveal: false,
                control: self
                    .settings_switch(settings::notify_finished(), sel!(terminalNotifyChanged:)),
            },
            Row {
                title: tr!("settings-terminal-restore-content"),
                description: Some(tr!("settings-terminal-restore-content-note")),
                help: Some(tr!("settings-terminal-restore-content-description")),
                reveal: false,
                control: self.settings_switch(
                    settings::restore_content(),
                    sel!(terminalRestoreContentChanged:),
                ),
            },
            Row {
                title: tr!("settings-terminal-prevent-sleep"),
                description: None,
                help: Some(tr!("settings-terminal-prevent-sleep-description")),
                reveal: false,
                control: self.settings_switch(
                    settings::prevent_sleep(),
                    sel!(terminalPreventSleepChanged:),
                ),
            },
        ]
    }

    /// Text field that sends `action` when editing ends; empty shows "Ghostty config".
    fn settings_text_field(&self, value: &str, action: Sel) -> Retained<NSView> {
        let field = crate::ui::field::text_field(self.mtm(), value);
        field.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "settings-terminal-from-ghostty"
        ))));
        if let Some(cell) = field.cell() {
            cell.setSendsActionOnEndEditing(true);
        }
        field.set_target_action(self, action);
        field
            .widthAnchor()
            .constraintEqualToConstant(FIELD_WIDTH)
            .setActive(true);
        Retained::into_super(Retained::into_super(field))
    }
}

fn index(sender: &NSPopUpButton) -> usize {
    usize::try_from(sender.indexOfSelectedItem()).unwrap_or(0)
}

fn is_on(sender: &NSSwitch) -> bool {
    sender.state() == objc2_app_kit::NSControlStateValueOn
}

pub(super) fn theme_changed(sender: &NSPopUpButton) {
    if let Some(&theme) = Theme::ALL.get(index(sender)) {
        set_theme(theme);
    }
}

pub(super) fn theme_name_changed(sender: &NSTextField) {
    set_theme_name(&sender.stringValue().to_string());
}

pub(super) fn font_changed(sender: &NSTextField) {
    set_font_family(&sender.stringValue().to_string());
}

pub(super) fn font_size_changed(sender: &NSPopUpButton) {
    if let Some(&size) = FONT_SIZES.get(index(sender)) {
        set_font_size(size);
    }
}

pub(super) fn scrollback_changed(sender: &NSPopUpButton) {
    if let Some(&size) = SCROLLBACK_SIZES.get(index(sender)) {
        set_scrollback(size);
    }
}

pub(super) fn option_as_meta_changed(sender: &NSSwitch) {
    set_option_as_meta(is_on(sender));
}

pub(super) fn notify_changed(sender: &NSSwitch) {
    settings::set_notify_finished(is_on(sender));
}

pub(super) fn restore_content_changed(sender: &NSSwitch) {
    set_restore_content(is_on(sender));
}

pub(super) fn prevent_sleep_changed(sender: &NSSwitch) {
    set_prevent_sleep(is_on(sender));
}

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
