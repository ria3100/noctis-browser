// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What each settings pane shows, as sections of rows.

use block2::RcBlock;
use objc2::{MainThreadOnly, Message};
use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel};
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle, NSString, NSURL};

use super::WindowController;
use super::settings_window::Pane;

impl WindowController {
    /// Removes `domain`'s exception in `profile`, if it still has one.
    pub(crate) fn block_again(profile: &str, domain: &str) {
        let profile = crate::space::ProfileId::new(profile);
        if crate::content_blocker::exceptions_of(&profile)
            .iter()
            .any(|d| d == domain)
        {
            let scope = crate::space::DataScope::Profile(profile);
            crate::content_blocker::toggle_exception(&scope, domain);
            for controller in super::all_controllers() {
                controller.refresh_blocker_button();
                controller.refresh_settings_pane(Pane::Privacy);
            }
        }
    }

    /// Lets the user pick the folder downloads are saved to.
    pub(crate) fn choose_download_folder(&self) {
        let Some(window) = self.settings_window() else {
            return;
        };
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(false);
        panel.setCanChooseDirectories(true);
        panel.setCanCreateDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setPrompt(Some(&NSString::from_str(&tr!(
            "settings-download-folder-select"
        ))));
        let folder = super::settings::download_folder();
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(
            &folder.to_string_lossy(),
        ))));
        let this = self.retain();
        let chosen = panel.clone();
        let handler = RcBlock::new(move |response: NSModalResponse| {
            if response != NSModalResponseOK {
                return;
            }
            if let Some(path) = chosen.URL().and_then(|u| u.path()) {
                super::settings::set_download_folder(std::path::Path::new(&path.to_string()));
                this.refresh_settings_pane(Pane::Browsing);
            }
        });
        panel.beginSheetModalForWindow_completionHandler(&window, &handler);
    }
}

/// When a filter list was updated (UNIX seconds), as the settings show it in the UI language.
pub(crate) fn filter_list_date(seconds: i64) -> String {
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::MediumStyle);
    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    formatter.setLocale(Some(&crate::i18n::locale()));
    #[expect(clippy::cast_precision_loss, reason = "UNIX seconds")]
    let date = NSDate::dateWithTimeIntervalSince1970(seconds as f64);
    formatter.stringFromDate(&date).to_string()
}
