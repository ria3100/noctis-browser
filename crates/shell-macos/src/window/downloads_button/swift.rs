// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The downloads button's ring and popover drawn in Swift (`NOCTIS_SWIFT_UI=1`). The button, the
//! popover and what may be done to a download stay in Rust.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use objc2::rc::Weak;
use objc2::{DefinedClass, MainThreadOnly, Message};
use objc2_foundation::NSSize;

use super::{
    Content, PANEL_WIDTH, ROW_CANCEL, ROW_OPEN, ROW_PAUSE, ROW_RESUME, ROW_RETRY, ROW_REVEAL,
    offers, row_actions,
};
use crate::downloads::{self, Entry};
use crate::swift_ui::SwiftView;
use crate::swift_ui::contract::{
    Action, DownloadControl, DownloadRingSnapshot, DownloadRow, DownloadsAction, DownloadsSnapshot,
};
use crate::window::WindowController;

/// The file icon is shown 32 points wide, on a screen of up to twice the density.
const ICON_PIXELS: f64 = 64.0;

/// Far above what the listed rows need.
const MAX_PANEL_HEIGHT: f64 = 2000.0;

/// The icons already encoded, by download ID, each with the saved file it was made for: the open
/// popover is redrawn as downloads progress, and making an icon is the costly part.
#[derive(Default)]
struct Icons(HashMap<u64, (Option<PathBuf>, Option<String>)>);

impl Icons {
    fn get(
        &mut self,
        id: u64,
        file: Option<&Path>,
        make: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        match self.0.get(&id) {
            Some((made_for, icon)) if made_for.as_deref() == file => icon.clone(),
            _ => {
                let icon = make();
                self.0
                    .insert(id, (file.map(Path::to_path_buf), icon.clone()));
                icon
            }
        }
    }
}

thread_local! {
    static ICONS: RefCell<Icons> = RefCell::default();
}

pub(super) fn make_ring() -> Option<SwiftView> {
    if !crate::swift_ui::enabled() {
        return None;
    }
    crate::swift_ui::make_download_ring_view(&DownloadRingSnapshot { fraction: None })
}

pub(super) fn update_ring(view: &SwiftView, fraction: Option<f64>) {
    view.update(&DownloadRingSnapshot { fraction });
}

impl WindowController {
    /// The Swift popover content, or `None` to use the AppKit one.
    pub(super) fn make_swift_downloads_panel(&self) -> Option<SwiftView> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let controller = Weak::from_retained(&self.retain());
        crate::swift_ui::make_downloads_view(&self.downloads_snapshot(), move |action| {
            if let (Some(controller), Action::Downloads { action }) = (controller.load(), action) {
                controller.perform_downloads(action);
            }
        })
    }

    pub(super) fn update_swift_downloads_panel(&self, view: &SwiftView) {
        view.update(&self.downloads_snapshot());
    }

    fn downloads_snapshot(&self) -> DownloadsSnapshot {
        let entries = downloads::manager(self.mtm()).recent_entries(self.is_private());
        DownloadsSnapshot {
            rows: entries.iter().map(row).collect(),
        }
    }

    fn perform_downloads(&self, action: DownloadsAction) {
        match action {
            DownloadsAction::Press { id, control } => {
                // The download may have changed, or left the list, since it was drawn.
                let entry = downloads::manager(self.mtm())
                    .recent_entries(self.is_private())
                    .into_iter()
                    .find(|entry| entry.id == id);
                let identifier = identifier(&control);
                if entry.is_some_and(|entry| offers(&entry, identifier)) {
                    self.act_on_download(identifier, id);
                }
            }
            DownloadsAction::ShowAll => {
                self.close_downloads_panel();
                self.show_downloads_page();
            }
            DownloadsAction::Resized { height } => {
                let panel = self.ivars().downloads_panel.borrow().clone();
                if let Some(panel) = panel
                    && matches!(panel.content, Content::Swift(_))
                    && is_panel_height(height)
                {
                    panel
                        .popover
                        .setContentSize(NSSize::new(PANEL_WIDTH, height));
                }
            }
        }
    }
}

/// AppKit raises on a window of an unusable size.
fn is_panel_height(height: f64) -> bool {
    height > 0.0 && height <= MAX_PANEL_HEIGHT
}

fn row(entry: &Entry) -> DownloadRow {
    let unavailable = entry.existing_file().is_none();
    DownloadRow {
        id: entry.id,
        name: entry.name.clone(),
        status: entry.status_text(),
        icon: ICONS.with_borrow_mut(|icons| {
            icons.get(entry.id, entry.existing_file(), || {
                crate::cocoa::png_data(&entry.icon(), ICON_PIXELS)
                    .map(|png| crate::swift_ui::base64(&png))
            })
        }),
        dimmed: unavailable && !entry.is_running() && !entry.is_paused(),
        can_open: !unavailable,
        running: entry.is_running(),
        fraction: entry.fraction(),
        controls: row_actions(entry)
            .iter()
            .filter_map(|action| control(action.0))
            .collect(),
    }
}

const CONTROLS: [(DownloadControl, &str); 6] = [
    (DownloadControl::Open, ROW_OPEN),
    (DownloadControl::Reveal, ROW_REVEAL),
    (DownloadControl::Cancel, ROW_CANCEL),
    (DownloadControl::Pause, ROW_PAUSE),
    (DownloadControl::Resume, ROW_RESUME),
    (DownloadControl::Retry, ROW_RETRY),
];

fn control(identifier: &str) -> Option<DownloadControl> {
    CONTROLS
        .iter()
        .find(|(_, name)| *name == identifier)
        .map(|(control, _)| control.clone())
}

fn identifier(control: &DownloadControl) -> &'static str {
    match control {
        DownloadControl::Open => ROW_OPEN,
        DownloadControl::Reveal => ROW_REVEAL,
        DownloadControl::Cancel => ROW_CANCEL,
        DownloadControl::Pause => ROW_PAUSE,
        DownloadControl::Resume => ROW_RESUME,
        DownloadControl::Retry => ROW_RETRY,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Icons, is_panel_height};

    #[test]
    fn only_usable_heights_resize_the_popover() {
        assert!(is_panel_height(300.0));
        for height in [0.0, -1.0, f64::INFINITY, f64::NAN, f64::MAX] {
            assert!(!is_panel_height(height), "{height}");
        }
    }

    #[test]
    fn an_icon_is_made_again_only_for_another_download_or_file() {
        let mut icons = Icons::default();
        let file = Path::new("/tmp/a.zip");
        let made = |name: &str| Some(name.to_owned());
        assert_eq!(icons.get(1, None, || made("type")), made("type"));
        assert_eq!(icons.get(1, None, || made("again")), made("type"));
        assert_eq!(icons.get(1, Some(file), || made("file")), made("file"));
        assert_eq!(icons.get(1, Some(file), || made("again")), made("file"));
        assert_eq!(icons.get(2, Some(file), || made("other")), made("other"));
    }
}
