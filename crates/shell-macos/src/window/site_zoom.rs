// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Page zoom remembered per host, and the default zoom for other pages. Private windows neither
//! read nor save per-host zoom. Kept in memory only for temporary profiles.

use std::cell::RefCell;
use std::collections::BTreeMap;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_foundation::NSString;
use objc2_web_kit::WKWebView;

use super::settings_window::{Pane, Row};
use super::{WindowController, all_controllers};
use crate::cocoa::WebViewExt;

/// JSON object of host to zoom factor.
const DEFAULTS_SITES: &str = "SiteZoom";
const DEFAULTS_DEFAULT: &str = "DefaultZoom";

/// Zoom factors closer than this are the same level.
const TOLERANCE: f64 = 0.001;

thread_local! {
    static SITES: RefCell<Option<BTreeMap<String, f64>>> = const { RefCell::new(None) };
}

fn with_sites<R>(f: impl FnOnce(&mut BTreeMap<String, f64>) -> R) -> R {
    SITES.with(|cell| {
        let mut cell = cell.borrow_mut();
        let sites = cell.get_or_insert_with(load);
        f(sites)
    })
}

fn load() -> BTreeMap<String, f64> {
    if crate::profile::is_temporary() {
        return BTreeMap::new();
    }
    crate::defaults::store()
        .stringForKey(&NSString::from_str(DEFAULTS_SITES))
        .and_then(|json| serde_json::from_str(&json.to_string()).ok())
        .unwrap_or_default()
}

fn save(sites: &BTreeMap<String, f64>) {
    if crate::profile::is_temporary() {
        return;
    }
    if let Ok(json) = serde_json::to_string(sites) {
        // SAFETY: Stores an NSString, a valid property list value.
        unsafe {
            crate::defaults::store().setObject_forKey(
                Some(&NSString::from_str(&json)),
                &NSString::from_str(DEFAULTS_SITES),
            );
        }
    }
}

pub(crate) fn default_zoom() -> f64 {
    let defaults = crate::defaults::store();
    let key = NSString::from_str(DEFAULTS_DEFAULT);
    if defaults.objectForKey(&key).is_some() {
        let zoom = defaults.doubleForKey(&key);
        if zoom > 0.0 {
            return zoom;
        }
    }
    1.0
}

pub(crate) fn set_default_zoom(zoom: f64) {
    crate::defaults::store().setDouble_forKey(zoom, &NSString::from_str(DEFAULTS_DEFAULT));
    for controller in all_controllers() {
        controller.apply_zoom_to_all_tabs();
    }
}

/// Hosts with a remembered zoom, sorted.
pub(crate) fn sites() -> Vec<(String, f64)> {
    with_sites(|sites| sites.iter().map(|(h, z)| (h.clone(), *z)).collect())
}

pub(crate) fn forget_site(host: &str) {
    with_sites(|sites| {
        sites.remove(host);
        save(sites);
    });
    for controller in all_controllers() {
        controller.apply_zoom_to_all_tabs();
    }
}

fn host_of(web_view: &WKWebView) -> Option<String> {
    let url = url::Url::parse(&web_view.url()?.absoluteString()?.to_string()).ok()?;
    url.host_str().map(str::to_owned)
}

/// Rounded percentage, e.g. "125%".
pub(crate) fn percent(zoom: f64) -> String {
    format!("{:.0}%", zoom * 100.0)
}

impl WindowController {
    /// The zoom a page in this window should have: the host's in normal windows, else the default.
    fn zoom_for(&self, web_view: &WKWebView) -> f64 {
        let remembered = if self.is_private() {
            None
        } else {
            host_of(web_view).and_then(|host| with_sites(|sites| sites.get(&host).copied()))
        };
        remembered.unwrap_or_else(default_zoom)
    }

    /// Sets the page's zoom for its host; call when a navigation commits.
    pub(crate) fn apply_site_zoom(&self, web_view: &WKWebView) {
        let zoom = self.zoom_for(web_view);
        if (web_view.page_zoom() - zoom).abs() > TOLERANCE {
            web_view.set_page_zoom(zoom);
        }
        self.refresh_zoom_label();
    }

    fn apply_zoom_to_all_tabs(&self) {
        let web_views: Vec<_> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .map(|t| t.web_view.clone())
            .collect();
        for web_view in web_views {
            self.apply_site_zoom(&web_view);
        }
    }

    /// Remembers the page's current zoom for its host (forgotten when it equals the default),
    /// and applies it to the host's other tabs.
    pub(crate) fn remember_site_zoom(&self, web_view: &WKWebView) {
        if self.is_private() {
            return;
        }
        let Some(host) = host_of(web_view) else {
            return;
        };
        let zoom = web_view.page_zoom();
        with_sites(|sites| {
            if (zoom - default_zoom()).abs() <= TOLERANCE {
                sites.remove(&host);
            } else {
                sites.insert(host.clone(), zoom);
            }
            save(sites);
        });
        for controller in all_controllers() {
            if !controller.is_private() {
                controller.apply_zoom_to_all_tabs();
            }
            controller.refresh_settings_pane(Pane::Browsing);
        }
    }

    /// Default zoom and the per-site list, for the Browsing pane.
    pub(super) fn zoom_settings_rows(&self) -> Vec<Row> {
        let titles: Vec<String> = noctis_core::zoom::LEVELS
            .iter()
            .map(|&z| percent(z))
            .collect();
        let items: Vec<(&str, isize)> = titles.iter().map(|t| (t.as_str(), 0)).collect();
        let current = default_zoom();
        let selected = noctis_core::zoom::LEVELS
            .iter()
            .position(|&z| (z - current).abs() <= TOLERANCE)
            .unwrap_or(0);
        let mut rows = vec![Row {
            title: tr!("settings-default-zoom"),
            description: None,
            help: Some(tr!("settings-default-zoom-description")),
            reveal: false,
            control: self.settings_popup(&items, selected, sel!(defaultZoomChanged:)),
        }];
        for (host, zoom) in sites() {
            let button = crate::ui::button::button(
                self.mtm(),
                crate::ui::button::Kind::Normal,
                &tr!("settings-site-zoom-reset"),
                self,
                sel!(performCommand:),
            );
            super::command::set_control_command(
                &button,
                self,
                &super::command::Command::ResetSiteZoom { host: host.clone() },
            );
            rows.push(Row {
                title: host,
                description: Some(percent(zoom)),
                help: None,
                reveal: true,
                control: Retained::into_super(Retained::into_super(button)),
            });
        }
        rows
    }
}

/// Handles the reset button whose tag indexes `sites()`.
pub(crate) fn reset_site(host: &str) {
    if sites().iter().any(|(h, _)| h == host) {
        forget_site(host);
        for controller in all_controllers() {
            controller.refresh_settings_pane(Pane::Browsing);
        }
    }
}

/// Sets the default zoom to one of `noctis_core::zoom::LEVELS`; other values are ignored.
pub(crate) fn choose_default_zoom(zoom: f64) {
    if let Some(&level) = noctis_core::zoom::LEVELS
        .iter()
        .find(|&&level| (level - zoom).abs() <= TOLERANCE)
    {
        set_default_zoom(level);
    }
}

/// Handles the default zoom popup; the index is into `noctis_core::zoom::LEVELS`.
pub(crate) fn choose_default(index: isize) {
    if let Some(&zoom) = usize::try_from(index)
        .ok()
        .and_then(|i| noctis_core::zoom::LEVELS.get(i))
    {
        set_default_zoom(zoom);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_percentages() {
        assert_eq!(percent(1.0), "100%");
        assert_eq!(percent(1.25), "125%");
        assert_eq!(percent(0.63), "63%");
    }
}
