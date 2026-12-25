// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! "Add to noctis" in the address bar on Chrome Web Store extension pages.

use objc2::{DefinedClass, MainThreadOnly, Message};

use super::WindowController;
use crate::cocoa::WebViewExt;
use crate::extensions::install;

pub(crate) const STORE_SYMBOL: &str = "puzzlepiece.extension.fill";

impl WindowController {
    /// The store's extension ID when the active tab shows a store extension page.
    fn active_store_id(&self) -> Option<String> {
        if self.settings_visible() {
            return None;
        }
        let url = self.active_web_view()?.url()?.absoluteString()?.to_string();
        install::store_id(&url)
    }

    pub(crate) fn refresh_store_button(&self) {
        let shown = self.store_button_shown();
        self.draw_store_button(shown);
        self.note_toolbar_drawn(|s| s.store = shown);
    }

    pub(super) fn store_button_shown(&self) -> bool {
        self.active_store_id().is_some()
    }

    pub(super) fn draw_store_button(&self, shown: bool) {
        if let Some(button) = self.ivars().store_button.get() {
            button.setHidden(!shown);
        }
    }

    /// Downloads the extension of the store page shown and asks whether to install it.
    pub(crate) fn install_extension_from_page(&self) {
        let Some(id) = self.active_store_id() else {
            return;
        };
        let this = self.retain();
        install::from_store(self.mtm(), &id, move |result| {
            this.confirm_install(result);
        });
    }
}
