// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The downloads toolbar button and its panel.
//!
//! The button shows while downloads are running or one ended within the last hour, with a ring
//! for overall progress. Clicking it shows a popover with recent downloads and a button that
//! opens the downloads page.

mod swift;

use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSPopover, NSPopoverBehavior, NSToolbarItem, NSView,
    NSViewController, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{NSPoint, NSRect, NSRectEdge, NSSize, NSString};

use super::WindowController;
use super::toolbar::toolbar_symbol;
use super::toolbar_button::toolbar_button;
use super::toolbar_fit::Dropped;
use crate::downloads::{self, Entry};
use crate::swift_ui::SwiftView;

pub(crate) const ITEM_DOWNLOADS: &str = "noctis.downloads";

/// Shown when nothing is running.
const IDLE_SYMBOL: &str = "arrow.down.circle";

/// Shown inside the progress ring.
const RUNNING_SYMBOL: &str = "arrow.down";

const RING_DIAMETER: f64 = 19.0;

/// Arc drawn while the total size is unknown.
const UNKNOWN_FRACTION: f64 = 0.25;

const PANEL_WIDTH: f64 = 340.0;

/// What the row buttons do.
const ROW_OPEN: &str = "open";
const ROW_REVEAL: &str = "reveal";
const ROW_CANCEL: &str = "cancel";
const ROW_PAUSE: &str = "pause";
const ROW_RESUME: &str = "resume";
const ROW_RETRY: &str = "retry";

/// The open downloads popover.
#[derive(Clone)]
pub(crate) struct Panel {
    popover: Retained<NSPopover>,
    content: Rc<SwiftView>,
}

define_class!(
    /// Holds the progress ring over the toolbar button; lets clicks through.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDownloadRing"]
    pub(crate) struct DownloadRing;

    impl DownloadRing {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

impl DownloadRing {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let frame = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(RING_DIAMETER, RING_DIAMETER),
        );
        // SAFETY: Calls NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame] };
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this
    }
}

impl WindowController {
    pub(crate) fn make_downloads_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let label = tr!("downloads-toolbar");
        let image = toolbar_symbol(IDLE_SYMBOL, &label);
        let button = toolbar_button(
            mtm,
            image.as_deref(),
            &label,
            self,
            sel!(showDownloadsPanel:),
        );
        let ring = DownloadRing::new(mtm);
        button.addSubview(&ring);
        for constraint in [
            ring.centerXAnchor()
                .constraintEqualToAnchor(&button.centerXAnchor()),
            ring.centerYAnchor()
                .constraintEqualToAnchor(&button.centerYAnchor()),
            ring.widthAnchor().constraintEqualToConstant(RING_DIAMETER),
            ring.heightAnchor().constraintEqualToConstant(RING_DIAMETER),
        ] {
            constraint.setActive(true);
        }
        if let Some(view) = swift::make_ring() {
            view.view.setFrame(ring.bounds());
            ring.addSubview(&view.view);
            let _ = self.ivars().downloads_ring.set(view);
        }
        let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), identifier);
        item.setView(Some(&button));
        item.setLabel(&NSString::from_str(&label));
        let ivars = self.ivars();
        let _ = ivars.downloads_button.set(button);
        let _ = ivars.downloads_item.set(item.clone());
        self.refresh_downloads_button();
        item
    }

    /// Shows or hides the button, updates its ring, and refreshes the open panel.
    pub(crate) fn refresh_downloads_button(&self) {
        let ivars = self.ivars();
        let (Some(item), Some(button)) = (ivars.downloads_item.get(), ivars.downloads_button.get())
        else {
            return;
        };
        let state = downloads::manager(self.mtm()).toolbar_state(self.is_private());
        if self.note_downloads(state.is_some()) {
            self.fit_toolbar();
            self.refresh_toolbar_overflow();
        }
        item.setHidden(state.is_none() || self.toolbar_drops(Dropped::Downloads));
        let running = state.as_ref().is_some_and(|s| s.running);
        let label = tr!("downloads-toolbar");
        let symbol = if running { RUNNING_SYMBOL } else { IDLE_SYMBOL };
        button.setImage(toolbar_symbol(symbol, &label).as_deref());
        let fraction = state
            .filter(|s| s.running)
            .map(|s| s.fraction.unwrap_or(UNKNOWN_FRACTION));
        if let Some(ring) = ivars.downloads_ring.get() {
            swift::update_ring(ring, fraction);
        }
        if item.isHidden() {
            self.close_downloads_panel();
        } else {
            self.refresh_downloads_panel();
        }
    }

    pub(crate) fn toggle_downloads_panel(&self) {
        // A transient popover also closes by itself (click outside, Esc).
        let shown = self
            .ivars()
            .downloads_panel
            .borrow()
            .as_ref()
            .map(|panel| panel.popover.isShown());
        if shown.is_some() {
            self.close_downloads_panel();
            if shown == Some(true) {
                return;
            }
        }
        let Some(button) = self.ivars().downloads_button.get() else {
            return;
        };
        let Some(content) = self.make_swift_downloads_panel() else {
            return;
        };
        let popover = NSPopover::new(self.mtm());
        popover.setBehavior(NSPopoverBehavior::Transient);
        let controller = NSViewController::new(self.mtm());
        popover.setContentViewController(Some(&controller));
        let size = content.view.frame().size;
        let background = popover_background(self.mtm());
        background.setFrameSize(size);
        content.view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        background.addSubview(&content.view);
        controller.setView(&background);
        popover.setContentSize(size);
        self.ivars().downloads_panel.replace(Some(Panel {
            popover: popover.clone(),
            content: Rc::new(content),
        }));
        popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), button, NSRectEdge::MaxY);
    }

    pub(crate) fn close_downloads_panel(&self) {
        let panel = self.ivars().downloads_panel.take();
        if let Some(panel) = panel {
            // SAFETY: Closes the popover; takes no arguments.
            unsafe { panel.popover.performClose(None) };
        }
    }

    fn refresh_downloads_panel(&self) {
        let panel = self.ivars().downloads_panel.borrow().clone();
        let Some(panel) = panel.filter(|panel| panel.popover.isShown()) else {
            return;
        };
        self.update_swift_downloads_panel(&panel.content);
    }

    /// Does what the panel's button `identifier` does to download `id`.
    fn act_on_download(&self, identifier: &str, id: u64) {
        let manager = downloads::manager(self.mtm());
        match identifier {
            ROW_OPEN => {
                self.close_downloads_panel();
                manager.open(id);
            }
            ROW_REVEAL => {
                self.close_downloads_panel();
                manager.reveal(id);
            }
            ROW_CANCEL => manager.cancel(id),
            ROW_PAUSE => manager.pause(id),
            ROW_RESUME => manager.resume(id),
            ROW_RETRY => manager.retry(id),
            _ => {}
        }
    }
}

/// Popover material, always drawn as active, keeps the text readable over any page.
pub(super) fn popover_background(mtm: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let background = NSVisualEffectView::new(mtm);
    background.setMaterial(NSVisualEffectMaterial::Popover);
    background.setState(NSVisualEffectState::Active);
    background
}

/// Buttons at the end of a row: identifier, SF Symbol and label.
fn row_actions(entry: &Entry) -> Vec<(&'static str, &'static str, String)> {
    let cancel = (ROW_CANCEL, "xmark.circle.fill", tr!("downloads-cancel"));
    if entry.is_running() {
        vec![
            (ROW_PAUSE, "pause.circle.fill", tr!("downloads-pause")),
            cancel,
        ]
    } else if entry.is_paused() {
        vec![
            (ROW_RESUME, "play.circle.fill", tr!("downloads-resume")),
            cancel,
        ]
    } else if entry.can_retry() {
        vec![(
            ROW_RETRY,
            "arrow.clockwise.circle.fill",
            tr!("downloads-retry"),
        )]
    } else if entry.existing_file().is_some() {
        vec![(
            ROW_REVEAL,
            "magnifyingglass.circle.fill",
            tr!("downloads-show-in-finder"),
        )]
    } else {
        Vec::new()
    }
}

/// Whether the row of `entry` has the button `identifier`.
fn offers(entry: &Entry, identifier: &str) -> bool {
    if identifier == ROW_OPEN {
        entry.existing_file().is_some()
    } else {
        row_actions(entry)
            .iter()
            .any(|action| action.0 == identifier)
    }
}

impl WindowController {
    /// For windowShouldClose: closing the last private window ends its unfinished downloads, so
    /// it asks first; on confirm it discards them and closes again.
    pub(crate) fn private_downloads_may_close(&self) -> bool {
        if !self.is_private() || other_private_window_open(self) {
            return true;
        }
        let mtm = self.mtm();
        let count = downloads::manager(mtm).unfinished_private_count();
        if count == 0 {
            return true;
        }
        let this = self.retain();
        self.confirm(&close_private_confirmation(count), move |reply| {
            if reply.confirmed {
                downloads::manager(this.mtm()).discard_private(|| {});
                if let Some(window) = this.ivars().window.get() {
                    window.performClose(None);
                }
            }
        });
        false
    }

    /// After the last private window closed: nothing of its session stays listed or kept.
    pub(crate) fn forget_private_session(&self) {
        downloads::manager(self.mtm()).discard_private(|| {});
        crate::content_blocker::forget_private();
    }
}

pub(super) fn other_private_window_open(this: &WindowController) -> bool {
    super::registry::all_controllers()
        .iter()
        .any(|c| c.is_private() && !std::ptr::eq(&raw const **c, this))
}

/// Closing the last private window while its downloads are not finished.
fn close_private_confirmation(count: usize) -> crate::sheet::Confirmation {
    crate::sheet::Confirmation::new(
        crate::sheet::Kind::Destructive,
        tr!("downloads-close-private-title"),
        tr!("downloads-close-private"),
        tr!("downloads-quit-cancel"),
    )
    .message(tr!("downloads-quit-private", count = count))
}

#[cfg(test)]
mod tests {
    use crate::downloads::{Entry, Status};

    fn entry(status: Status, url: &str) -> Entry {
        Entry {
            id: 1,
            name: "file.zip".into(),
            url: url.into(),
            path: None,
            status,
            started: 0,
            ended: None,
        }
    }

    fn offered(status: Status, url: &str) -> Vec<&'static str> {
        super::row_actions(&entry(status, url))
            .into_iter()
            .map(|(identifier, _, _)| identifier)
            .collect()
    }

    #[test]
    fn rows_offer_only_what_their_download_can_do() {
        let running = Status::Running {
            completed: 1,
            total: 2,
        };
        let paused = Status::Paused {
            completed: 1,
            total: 2,
            retrying: false,
        };
        let url = "https://example.com/file.zip";
        assert_eq!(offered(running, url), [super::ROW_PAUSE, super::ROW_CANCEL]);
        assert_eq!(offered(paused, url), [super::ROW_RESUME, super::ROW_CANCEL]);
        assert_eq!(offered(Status::Failed, url), [super::ROW_RETRY]);
        assert_eq!(offered(Status::Failed, ""), [] as [&str; 0]);
        assert_eq!(offered(Status::Cancelled, url), [] as [&str; 0]);
        let gone = Status::Finished {
            bytes: 2,
            exists: false,
        };
        assert_eq!(offered(gone, url), [] as [&str; 0]);
    }

    #[test]
    fn a_press_counts_only_for_a_button_the_row_has() {
        let failed = entry(Status::Failed, "https://example.com/file.zip");
        assert!(super::offers(&failed, super::ROW_RETRY));
        assert!(!super::offers(&failed, super::ROW_OPEN));
        assert!(!super::offers(&failed, super::ROW_REVEAL));
        assert!(!super::offers(&failed, super::ROW_CANCEL));
    }

    #[test]
    fn closing_private_downloads_is_irreversible_and_counts_them() {
        let c = super::close_private_confirmation(3);
        assert_eq!(c.kind, crate::sheet::Kind::Destructive);
        assert!(c.message.contains('3'), "{}", c.message);
    }
}
