// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Terminal settings. They are applied as Ghostty configuration on top of the user's Ghostty
//! config files; values left at "Ghostty config" keep what those files say.

use objc2_foundation::{NSString, NSUserDefaults};

const DEFAULTS_THEME: &str = "TerminalTheme";
const DEFAULTS_THEME_NAME: &str = "TerminalThemeName";
const DEFAULTS_FONT_FAMILY: &str = "TerminalFontFamily";
/// Points; 0 keeps the Ghostty config.
const DEFAULTS_FONT_SIZE: &str = "TerminalFontSize";
/// Megabytes; 0 keeps the Ghostty config.
const DEFAULTS_SCROLLBACK: &str = "TerminalScrollbackMegabytes";
const DEFAULTS_OPTION_AS_META: &str = "TerminalOptionAsMeta";
/// Absent means on.
const DEFAULTS_NOTIFY: &str = "TerminalNotifyFinished";
const DEFAULTS_PREVENT_SLEEP: &str = "TerminalPreventSleep";
const DEFAULTS_RESTORE_CONTENT: &str = "TerminalRestoreContent";

/// Ghostty themes used when no theme name is set and the colors must suit a light background.
const DEFAULT_LIGHT_THEME: &str = "Builtin Light";
const DEFAULT_DARK_THEME: &str = "Builtin Dark";

/// Font size choices in points; 0 keeps the Ghostty config.
pub(crate) const FONT_SIZES: [u32; 11] = [0, 10, 11, 12, 13, 14, 15, 16, 18, 20, 24];

/// Scrollback choices in megabytes; 0 keeps the Ghostty config.
pub(crate) const SCROLLBACK_SIZES: [u32; 5] = [0, 1, 10, 50, 100];

const BYTES_PER_MEGABYTE: u64 = 1_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Theme {
    Dark,
    Light,
    /// Follows the app's appearance.
    System,
}

impl Theme {
    pub(crate) const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::System];

    fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    pub(crate) fn title(self) -> String {
        match self {
            Self::Dark => tr!("settings-terminal-theme-dark"),
            Self::Light => tr!("settings-terminal-theme-light"),
            Self::System => tr!("settings-terminal-theme-system"),
        }
    }
}

fn string(key: &str) -> String {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(key))
        .map_or_default(|s| s.to_string().trim().to_owned())
}

fn set_string(key: &str, value: &str) {
    // SAFETY: Stores an NSString, a valid property list value.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(value.trim())),
            &NSString::from_str(key),
        );
    }
}

fn number(key: &str) -> u32 {
    u32::try_from(NSUserDefaults::standardUserDefaults().integerForKey(&NSString::from_str(key)))
        .unwrap_or(0)
}

fn set_number(key: &str, value: u32) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(
        isize::try_from(value).unwrap_or(0),
        &NSString::from_str(key),
    );
}

/// Dark by default: the terminal was always dark before this setting existed.
pub(crate) fn theme() -> Theme {
    let key = string(DEFAULTS_THEME);
    Theme::ALL
        .into_iter()
        .find(|t| t.key() == key)
        .unwrap_or(Theme::Dark)
}

pub(crate) fn set_theme(theme: Theme) {
    set_string(DEFAULTS_THEME, theme.key());
}

pub(crate) fn theme_name() -> String {
    string(DEFAULTS_THEME_NAME)
}

pub(crate) fn set_theme_name(name: &str) {
    set_string(DEFAULTS_THEME_NAME, name);
}

pub(crate) fn font_family() -> String {
    string(DEFAULTS_FONT_FAMILY)
}

pub(crate) fn set_font_family(family: &str) {
    set_string(DEFAULTS_FONT_FAMILY, family);
}

pub(crate) fn font_size() -> u32 {
    number(DEFAULTS_FONT_SIZE)
}

pub(crate) fn set_font_size(points: u32) {
    set_number(DEFAULTS_FONT_SIZE, points);
}

pub(crate) fn scrollback_megabytes() -> u32 {
    number(DEFAULTS_SCROLLBACK)
}

pub(crate) fn set_scrollback_megabytes(megabytes: u32) {
    set_number(DEFAULTS_SCROLLBACK, megabytes);
}

pub(crate) fn option_as_meta() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(DEFAULTS_OPTION_AS_META))
}

pub(crate) fn set_option_as_meta(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_OPTION_AS_META));
}

pub(crate) fn notify_finished() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_NOTIFY);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_notify_finished(on: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, &NSString::from_str(DEFAULTS_NOTIFY));
}

/// On by default.
pub(crate) fn prevent_sleep() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_PREVENT_SLEEP);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

/// Whether terminal text is saved at quit and shown again at the next launch; otherwise only the
/// folder is kept.
pub(crate) fn restore_content() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(DEFAULTS_RESTORE_CONTENT);
    defaults.objectForKey(&key).is_none() || defaults.boolForKey(&key)
}

pub(crate) fn set_restore_content(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_RESTORE_CONTENT));
}

pub(crate) fn set_prevent_sleep(on: bool) {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(on, &NSString::from_str(DEFAULTS_PREVENT_SLEEP));
}

/// Ghostty configuration lines for the current settings, loaded after the user's config files.
pub(crate) fn config_overrides() -> String {
    overrides(&Values {
        theme: theme(),
        theme_name: theme_name(),
        font_family: font_family(),
        font_size: font_size(),
        scrollback_megabytes: scrollback_megabytes(),
        option_as_meta: option_as_meta(),
    })
}

struct Values {
    theme: Theme,
    theme_name: String,
    font_family: String,
    font_size: u32,
    scrollback_megabytes: u32,
    option_as_meta: bool,
}

fn overrides(values: &Values) -> String {
    // Transparent background, so the blur behind it shows through. ⌃⇥ / ⌃⇧⇥ go to the program
    // in the terminal instead of switching Ghostty's own tabs.
    let mut lines = vec![
        "background-opacity = 0".to_owned(),
        "keybind = ctrl+tab=unbind".to_owned(),
        "keybind = ctrl+shift+tab=unbind".to_owned(),
    ];
    let theme = if values.theme_name.is_empty() {
        match values.theme {
            Theme::Dark => None,
            Theme::Light => Some(DEFAULT_LIGHT_THEME.to_owned()),
            Theme::System => Some(format!(
                "light:{DEFAULT_LIGHT_THEME},dark:{DEFAULT_DARK_THEME}"
            )),
        }
    } else {
        Some(values.theme_name.clone())
    };
    if let Some(theme) = theme {
        lines.push(format!("theme = {theme}"));
    }
    if !values.font_family.is_empty() {
        // An empty value first clears families set by the config files.
        lines.push("font-family = \"\"".to_owned());
        lines.push(format!(
            "font-family = \"{}\"",
            values.font_family.replace('"', "")
        ));
    }
    if values.font_size > 0 {
        lines.push(format!("font-size = {}", values.font_size));
    }
    if values.scrollback_megabytes > 0 {
        lines.push(format!(
            "scrollback-limit = {}",
            u64::from(values.scrollback_megabytes) * BYTES_PER_MEGABYTE
        ));
    }
    if values.option_as_meta {
        lines.push("macos-option-as-alt = true".to_owned());
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        Values {
            theme: Theme::Dark,
            theme_name: String::new(),
            font_family: String::new(),
            font_size: 0,
            scrollback_megabytes: 0,
            option_as_meta: false,
        }
    }

    #[test]
    fn defaults_make_the_background_transparent_and_pass_control_tab() {
        assert_eq!(
            overrides(&values()),
            "background-opacity = 0\nkeybind = ctrl+tab=unbind\nkeybind = ctrl+shift+tab=unbind\n"
        );
    }

    #[test]
    fn light_and_system_pick_matching_themes_unless_named() {
        let light = Values {
            theme: Theme::Light,
            ..values()
        };
        assert!(overrides(&light).contains("theme = Builtin Light\n"));
        let system = Values {
            theme: Theme::System,
            ..values()
        };
        assert!(overrides(&system).contains("theme = light:Builtin Light,dark:Builtin Dark\n"));
        let named = Values {
            theme: Theme::Light,
            theme_name: "Nord".to_owned(),
            ..values()
        };
        assert!(overrides(&named).contains("theme = Nord\n"));
    }

    #[test]
    fn writes_set_values() {
        let text = overrides(&Values {
            font_family: "JetBrains Mono".to_owned(),
            font_size: 14,
            scrollback_megabytes: 50,
            option_as_meta: true,
            ..values()
        });
        assert!(text.contains("font-family = \"\"\nfont-family = \"JetBrains Mono\"\n"));
        assert!(text.contains("font-size = 14\n"));
        assert!(text.contains("scrollback-limit = 50000000\n"));
        assert!(text.contains("macos-option-as-alt = true\n"));
    }
}
