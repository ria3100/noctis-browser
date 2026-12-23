// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which Ghostty theme the terminal uses. Noctis ships only its own light and dark themes
//! (`terminal-themes/`); other names are found where Ghostty looks (the user's themes folder) or,
//! when Ghostty is installed, in Ghostty.app, which is passed to libghostty as an absolute path.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::terminal_settings::Theme;

const THEMES_DIR: &str = "terminal-themes";
const LIGHT_THEME: &str = "noctis-light";
const DARK_THEME: &str = "noctis-dark";
const GHOSTTY_APP_THEMES: &str = "/Applications/Ghostty.app/Contents/Resources/ghostty/themes";
/// Folder of Ghostty's config files in Application Support.
const GHOSTTY_BUNDLE_ID: &str = "com.mitchellh.ghostty";
/// Ghostty's config files in each folder, in the order it loads them.
const CONFIG_FILE_NAMES: [&str; 2] = ["config", "config.ghostty"];
/// Most config files read, counting `config-file` includes.
const MAX_CONFIG_FILES: usize = 64;
/// Characters that make libghostty read a theme value as a light/dark pair.
const PAIR_SEPARATORS: [char; 3] = [',', ':', '='];

/// The `theme` line for the terminal settings, or `None` to keep what the config files say.
pub(crate) fn theme_value(mode: Theme, name: &str) -> Option<String> {
    choose(
        mode,
        name,
        config_theme().as_deref(),
        default_themes().as_ref(),
        &find_theme,
    )
}

struct DefaultThemes {
    light: String,
    dark: String,
}

/// A name that cannot be found is treated as no name, so the colors fall back to the defaults.
fn choose(
    mode: Theme,
    name: &str,
    config_theme: Option<&str>,
    defaults: Option<&DefaultThemes>,
    find: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if let Some(value) = resolve(name, find) {
        return Some(value);
    }
    match mode {
        // Ghostty's default colors, or the config files' theme, rewritten only when libghostty
        // could not find it by itself.
        Theme::Dark => config_theme.and_then(|value| {
            resolve(value, find).filter(|resolved| resolved.as_str() != value.trim())
        }),
        Theme::Light => defaults.map(|d| d.light.clone()),
        Theme::System => defaults.map(|d| format!("light:{},dark:{}", d.light, d.dark)),
    }
}

/// A theme value (a name, a path or `light:A,dark:B`) with each theme replaced by what libghostty
/// can open, or `None` if a theme cannot be found or the value is malformed.
fn resolve(value: &str, find: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if !value.contains(PAIR_SEPARATORS) {
        return find(value);
    }
    let (mut light, mut dark) = (None, None);
    for part in value.split(',') {
        let (key, name) = part.split_once([':', '='])?;
        let theme = find(name.trim())?;
        match key.trim() {
            "light" => light = Some(theme),
            "dark" => dark = Some(theme),
            _ => return None,
        }
    }
    Some(format!("light:{},dark:{}", light?, dark?))
}

/// The name itself when libghostty finds it, the path in Ghostty.app, or `None`.
fn find_theme(name: &str) -> Option<String> {
    if let Some(rest) = name.strip_prefix("~/") {
        return home()?.join(rest).is_file().then(|| name.to_owned());
    }
    if name.starts_with('/') {
        return Path::new(name).is_file().then(|| name.to_owned());
    }
    if name.contains('/') {
        return None;
    }
    let ghostty_finds = [
        config_home().map(|dir| dir.join("ghostty/themes")),
        std::env::var_os("GHOSTTY_RESOURCES_DIR").map(|dir| PathBuf::from(dir).join("themes")),
    ]
    .into_iter()
    .flatten()
    .any(|dir| dir.join(name).is_file());
    if ghostty_finds {
        return Some(name.to_owned());
    }
    let path = Path::new(GHOSTTY_APP_THEMES).join(name);
    let path = path.to_str().filter(|p| !p.contains(PAIR_SEPARATORS))?;
    Path::new(path).is_file().then(|| path.to_owned())
}

/// Noctis's themes in the app, or in the source tree for debug builds run outside the app.
fn default_themes() -> Option<DefaultThemes> {
    let bundled = crate::terminal::app_resources().map(|dir| dir.join(THEMES_DIR));
    #[cfg(debug_assertions)]
    let source = Some(Path::new(env!("CARGO_MANIFEST_DIR")).join(THEMES_DIR));
    #[cfg(not(debug_assertions))]
    let source = None;
    let dir = [bundled, source]
        .into_iter()
        .flatten()
        .find(|dir| dir.join(LIGHT_THEME).is_file() && dir.join(DARK_THEME).is_file())?;
    let path = |name| {
        dir.join(name)
            .to_str()
            .filter(|p| !p.contains(PAIR_SEPARATORS))
            .map(str::to_owned)
    };
    Some(DefaultThemes {
        light: path(LIGHT_THEME)?,
        dark: path(DARK_THEME)?,
    })
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// `$XDG_CONFIG_HOME`, or `~/.config`.
fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| Path::new(dir).is_absolute())
        .map(PathBuf::from)
        .or_else(|| Some(home()?.join(".config")))
}

/// The `theme` set by Ghostty's config files (the last one wins), following `config-file`.
fn config_theme() -> Option<String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for dir in [
        config_home().map(|dir| dir.join("ghostty")),
        home().map(|home| {
            home.join("Library/Application Support")
                .join(GHOSTTY_BUNDLE_ID)
        }),
    ]
    .into_iter()
    .flatten()
    {
        files.extend(CONFIG_FILE_NAMES.iter().map(|name| dir.join(name)));
    }
    let mut seen = HashSet::new();
    let mut theme = None;
    let mut next = 0;
    while next < files.len() && next < MAX_CONFIG_FILES {
        let path = files[next].clone();
        next += 1;
        if !seen.insert(path.clone()) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (key, value) in config_entries(&text) {
            match key {
                "theme" => theme = (!value.is_empty()).then(|| value.to_owned()),
                "config-file" => files.extend(include_path(value, path.parent(), home())),
                _ => {}
            }
        }
    }
    theme
}

/// `key = value` lines of a Ghostty config file, with surrounding quotes removed from values.
fn config_entries(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let line = line.trim();
        if line.starts_with('#') {
            return None;
        }
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        Some((key.trim(), value))
    })
}

/// A `config-file` value: `?` marks it optional; relative paths are relative to the including file.
fn include_path(value: &str, dir: Option<&Path>, home: Option<PathBuf>) -> Option<PathBuf> {
    let value = value.strip_prefix('?').unwrap_or(value).trim();
    if value.is_empty() {
        return None;
    }
    if let Some(rest) = value.strip_prefix("~/") {
        return Some(home?.join(rest));
    }
    let path = Path::new(value);
    if path.is_absolute() {
        Some(path.to_owned())
    } else {
        Some(dir?.join(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "/Applications/Ghostty.app/Contents/Resources/ghostty/themes";

    /// "Mine" is in the user's folder; "Nord" and "Dawn" only in Ghostty.app.
    fn find(name: &str) -> Option<String> {
        match name {
            "Mine" | "/abs/theme" => Some(name.to_owned()),
            "Nord" | "Dawn" => Some(format!("{APP}/{name}")),
            _ => None,
        }
    }

    fn defaults() -> DefaultThemes {
        DefaultThemes {
            light: "/N/light".to_owned(),
            dark: "/N/dark".to_owned(),
        }
    }

    fn pick(mode: Theme, name: &str, config: Option<&str>) -> Option<String> {
        choose(mode, name, config, Some(&defaults()), &find)
    }

    #[test]
    fn modes_without_a_name_use_noctis_themes_or_ghostty_defaults() {
        assert_eq!(pick(Theme::Dark, "", None), None);
        assert_eq!(pick(Theme::Light, "", None).as_deref(), Some("/N/light"));
        assert_eq!(
            pick(Theme::System, "", None).as_deref(),
            Some("light:/N/light,dark:/N/dark")
        );
    }

    #[test]
    fn names_resolve_where_found() {
        assert_eq!(pick(Theme::Light, "Mine", None).as_deref(), Some("Mine"));
        assert_eq!(
            pick(Theme::Dark, " Nord ", None),
            Some(format!("{APP}/Nord"))
        );
        assert_eq!(
            pick(Theme::Dark, "dark:Nord, light = Mine", None),
            Some(format!("light:Mine,dark:{APP}/Nord"))
        );
    }

    #[test]
    fn unknown_or_malformed_names_fall_back_to_the_defaults() {
        assert_eq!(pick(Theme::Dark, "Missing", None), None);
        assert_eq!(
            pick(Theme::Light, "Missing", None).as_deref(),
            Some("/N/light")
        );
        assert_eq!(
            pick(Theme::System, "light:Mine,dark:Missing", None).as_deref(),
            Some("light:/N/light,dark:/N/dark")
        );
        assert_eq!(
            pick(Theme::Light, "light:Mine", None).as_deref(),
            Some("/N/light")
        );
        assert_eq!(choose(Theme::Light, "", None, None, &find), None);
    }

    #[test]
    fn the_config_theme_is_rewritten_only_when_ghostty_cannot_find_it() {
        assert_eq!(pick(Theme::Dark, "", Some("Mine")), None);
        assert_eq!(pick(Theme::Dark, "", Some("Missing")), None);
        assert_eq!(
            pick(Theme::Dark, "", Some("Nord")),
            Some(format!("{APP}/Nord"))
        );
        assert_eq!(
            pick(Theme::Dark, "", Some("light:Dawn,dark:Mine")),
            Some(format!("light:{APP}/Dawn,dark:Mine"))
        );
        assert_eq!(
            pick(Theme::Light, "", Some("Nord")).as_deref(),
            Some("/N/light")
        );
    }

    #[test]
    fn reads_config_lines() {
        let text = "# theme = Commented\n\ntheme = \"Rose Pine\"\nfont-size=13\n  config-file = ?extra\nbad line\n";
        let entries: Vec<_> = config_entries(text).collect();
        assert_eq!(
            entries,
            [
                ("theme", "Rose Pine"),
                ("font-size", "13"),
                ("config-file", "?extra")
            ]
        );
    }

    #[test]
    fn resolves_included_files() {
        let dir = Some(Path::new("/c/ghostty"));
        let home = || Some(PathBuf::from("/h"));
        assert_eq!(
            include_path("?extra", dir, home()),
            Some(PathBuf::from("/c/ghostty/extra"))
        );
        assert_eq!(
            include_path("~/x", dir, home()),
            Some(PathBuf::from("/h/x"))
        );
        assert_eq!(
            include_path("/abs", dir, home()),
            Some(PathBuf::from("/abs"))
        );
        assert_eq!(include_path("?", dir, home()), None);
    }
}
