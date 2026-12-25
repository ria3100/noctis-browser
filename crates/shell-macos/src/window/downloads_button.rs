// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The downloads toolbar button and its panel.
//!
//! The button shows while downloads are running or one ended within the last hour, with a ring
//! for overall progress. Clicking it shows a popover with recent downloads and a button that
//! opens the downloads page.

mod swift;

use std::cell::Cell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBezierPath, NSBox, NSBoxType, NSButton, NSFont, NSImageView,
    NSLayoutAttribute, NSLayoutConstraintOrientation, NSLineBreakMode, NSPopover,
    NSPopoverBehavior, NSProgressIndicator, NSProgressIndicatorStyle, NSStackView,
    NSStackViewDistribution, NSTextField, NSToolbarItem, NSUserInterfaceItemIdentification,
    NSUserInterfaceLayoutOrientation, NSView, NSViewController, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSRectEdge, NSSize, NSString};

use super::WindowController;
use super::toolbar::toolbar_symbol;
use super::toolbar_button::{ButtonToolbarItem, toolbar_button};
use crate::downloads::{self, Entry};
use crate::swift_ui::SwiftView;
use crate::ui::button::{Kind as ButtonKind, button as ui_button};
use crate::ui::tokens::{color, spacing};

pub(crate) const ITEM_DOWNLOADS: &str = "noctis.downloads";

/// Shown when nothing is running.
const IDLE_SYMBOL: &str = "arrow.down.circle";

/// Shown inside the progress ring.
const RUNNING_SYMBOL: &str = "arrow.down";

const RING_DIAMETER: f64 = 19.0;

const RING_LINE_WIDTH: f64 = 2.0;

const RING_TRACK_ALPHA: f64 = 0.25;

/// Arc drawn while the total size is unknown.
const UNKNOWN_FRACTION: f64 = 0.25;

const PANEL_WIDTH: f64 = 340.0;

const PANEL_PADDING: f64 = spacing::MEDIUM;

const PANEL_ROW_SPACING: f64 = spacing::STANDARD;

const PANEL_ICON_SIZE: f64 = 32.0;

/// Icon opacity for downloads whose file is gone or never finished.
const UNAVAILABLE_ALPHA: f64 = 0.5;

/// Identifiers of the row buttons; the tag is the download ID.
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
    content: Content,
}

#[derive(Clone)]
enum Content {
    AppKit(Retained<NSStackView>),
    Swift(Rc<SwiftView>),
}

define_class!(
    /// Progress ring drawn over the toolbar button; lets clicks through.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisDownloadRing"]
    #[ivars = Cell<Option<f64>>]
    pub(crate) struct DownloadRing;

    impl DownloadRing {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _rect: NSRect) {
            if let Some(fraction) = self.ivars().get() {
                let bounds = self.bounds();
                let center = NSPoint::new(
                    bounds.origin.x + bounds.size.width / 2.0,
                    bounds.origin.y + bounds.size.height / 2.0,
                );
                let radius = (RING_DIAMETER - RING_LINE_WIDTH) / 2.0;
                let track = NSBezierPath::bezierPath();
                track.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                    center, radius, 0.0, 360.0,
                );
                track.setLineWidth(RING_LINE_WIDTH);
                color::secondary_text()
                    .colorWithAlphaComponent(RING_TRACK_ALPHA)
                    .setStroke();
                track.stroke();
                let arc = NSBezierPath::bezierPath();
                arc.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(
                    center,
                    radius,
                    90.0,
                    90.0 - 360.0 * fraction,
                    true,
                );
                arc.setLineWidth(RING_LINE_WIDTH);
                color::text().setStroke();
                arc.stroke();
            }
        }
    }
);

impl DownloadRing {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(None));
        let frame = NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(RING_DIAMETER, RING_DIAMETER),
        );
        // SAFETY: Calls NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this
    }

    fn set_fraction(&self, fraction: Option<f64>) {
        if self.ivars().get() != fraction {
            self.ivars().set(fraction);
            self.setNeedsDisplay(true);
        }
    }
}

impl WindowController {
    pub(crate) fn make_downloads_item(&self, identifier: &NSString) -> Retained<NSToolbarItem> {
        let mtm = self.mtm();
        let label = tr!("downloads-toolbar");
        let image = toolbar_symbol(IDLE_SYMBOL, &label);
        let button = toolbar_button(
            mtm,
            ITEM_DOWNLOADS,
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
            let _ = self.ivars().downloads_ring_swift.set(view);
        }
        let item = ButtonToolbarItem::new(mtm, identifier, &button);
        item.setLabel(&NSString::from_str(&label));
        let ivars = self.ivars();
        let _ = ivars.downloads_button.set(button);
        let _ = ivars.downloads_ring.set(ring);
        let _ = ivars.downloads_item.set(Retained::into_super(item.clone()));
        self.refresh_downloads_button();
        Retained::into_super(item)
    }

    /// Shows or hides the button, updates its ring, and refreshes the open panel.
    pub(crate) fn refresh_downloads_button(&self) {
        let ivars = self.ivars();
        let (Some(item), Some(button), Some(ring)) = (
            ivars.downloads_item.get(),
            ivars.downloads_button.get(),
            ivars.downloads_ring.get(),
        ) else {
            return;
        };
        let state = downloads::manager(self.mtm()).toolbar_state(self.is_private());
        item.setHidden(state.is_none());
        let running = state.as_ref().is_some_and(|s| s.running);
        let label = tr!("downloads-toolbar");
        let symbol = if running { RUNNING_SYMBOL } else { IDLE_SYMBOL };
        button.setImage(toolbar_symbol(symbol, &label).as_deref());
        let fraction = state
            .filter(|s| s.running)
            .map(|s| s.fraction.unwrap_or(UNKNOWN_FRACTION));
        if let Some(swift) = ivars.downloads_ring_swift.get() {
            swift::update_ring(swift, fraction);
        } else {
            ring.set_fraction(fraction);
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
        let popover = NSPopover::new(self.mtm());
        popover.setBehavior(NSPopoverBehavior::Transient);
        let controller = NSViewController::new(self.mtm());
        popover.setContentViewController(Some(&controller));
        let content = if let Some(swift) = self.make_swift_downloads_panel() {
            let size = swift.view.frame().size;
            let background = popover_background(self.mtm());
            background.setFrameSize(size);
            swift.view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            background.addSubview(&swift.view);
            controller.setView(&background);
            popover.setContentSize(size);
            Content::Swift(Rc::new(swift))
        } else {
            Content::AppKit(self.make_appkit_downloads_panel(&controller))
        };
        let panel = Panel {
            popover: popover.clone(),
            content,
        };
        self.ivars().downloads_panel.replace(Some(panel.clone()));
        if let Content::AppKit(content) = &panel.content {
            self.fill_downloads_panel(&popover, content);
        }
        popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), button, NSRectEdge::MaxY);
    }

    fn make_appkit_downloads_panel(&self, controller: &NSViewController) -> Retained<NSStackView> {
        let mtm = self.mtm();
        let content = NSStackView::new(mtm);
        content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        content.setAlignment(NSLayoutAttribute::Leading);
        content.setSpacing(PANEL_ROW_SPACING);
        content.setEdgeInsets(NSEdgeInsets {
            top: PANEL_PADDING,
            left: PANEL_PADDING,
            bottom: PANEL_PADDING,
            right: PANEL_PADDING,
        });
        content
            .widthAnchor()
            .constraintEqualToConstant(PANEL_WIDTH)
            .setActive(true);
        let background = popover_background(mtm);
        content.setTranslatesAutoresizingMaskIntoConstraints(false);
        background.addSubview(&content);
        for constraint in [
            content
                .leadingAnchor()
                .constraintEqualToAnchor(&background.leadingAnchor()),
            content
                .trailingAnchor()
                .constraintEqualToAnchor(&background.trailingAnchor()),
            content
                .topAnchor()
                .constraintEqualToAnchor(&background.topAnchor()),
            content
                .bottomAnchor()
                .constraintEqualToAnchor(&background.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        controller.setView(&background);
        content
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
        match &panel.content {
            Content::AppKit(content) => self.fill_downloads_panel(&panel.popover, content),
            Content::Swift(swift) => self.update_swift_downloads_panel(swift),
        }
    }

    fn fill_downloads_panel(&self, popover: &NSPopover, content: &NSStackView) {
        for view in &content.arrangedSubviews() {
            content.removeView(&view);
        }
        let mtm = self.mtm();
        let title =
            NSTextField::labelWithString(&NSString::from_str(&tr!("downloads-recent")), mtm);
        title.setFont(Some(
            &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
        ));
        content.addArrangedSubview(&title);
        let entries = downloads::manager(mtm).recent_entries(self.is_private());
        if entries.is_empty() {
            let empty = NSTextField::labelWithString(
                &NSString::from_str(&tr!("downloads-recent-empty")),
                mtm,
            );
            empty.setTextColor(Some(&color::secondary_text()));
            content.addArrangedSubview(&empty);
        }
        for entry in &entries {
            let row = self.downloads_panel_row_view(entry);
            content.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToConstant(PANEL_WIDTH - PANEL_PADDING * 2.0)
                .setActive(true);
        }
        let separator = NSBox::new(mtm);
        separator.setBoxType(NSBoxType::Separator);
        content.addArrangedSubview(&separator);
        separator
            .widthAnchor()
            .constraintEqualToConstant(PANEL_WIDTH - PANEL_PADDING * 2.0)
            .setActive(true);
        let all = ui_button(
            mtm,
            ButtonKind::Normal,
            &tr!("downloads-show-all"),
            self,
            sel!(showAllDownloads:),
        );
        content.addArrangedSubview(&all);
        popover.setContentSize(content.fittingSize());
    }

    fn downloads_panel_row_view(&self, entry: &Entry) -> Retained<NSView> {
        let mtm = self.mtm();
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setAlignment(NSLayoutAttribute::CenterY);
        row.setSpacing(PANEL_ROW_SPACING);
        row.setDistribution(NSStackViewDistribution::Fill);

        let icon = NSImageView::imageViewWithImage(&entry.icon(), mtm);
        for constraint in [
            icon.widthAnchor()
                .constraintEqualToConstant(PANEL_ICON_SIZE),
            icon.heightAnchor()
                .constraintEqualToConstant(PANEL_ICON_SIZE),
        ] {
            constraint.setActive(true);
        }
        if entry.existing_file().is_none() && !entry.is_running() && !entry.is_paused() {
            icon.setAlphaValue(UNAVAILABLE_ALPHA);
        }
        row.addArrangedSubview(&icon);

        let text = NSStackView::new(mtm);
        text.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        text.setAlignment(NSLayoutAttribute::Leading);
        text.setSpacing(spacing::TIGHT);
        let name = crate::cocoa::button(mtm, &entry.name, self, sel!(downloadsPanelRow:));
        name.setBordered(false);
        name.setAlignment(objc2_app_kit::NSTextAlignment::Left);
        name.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        name.setTag(row_tag(entry.id));
        name.setIdentifier(Some(&NSString::from_str(ROW_OPEN)));
        name.setEnabled(entry.existing_file().is_some());
        name.setToolTip(Some(&NSString::from_str(&entry.name)));
        name.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        text.addArrangedSubview(&name);
        if entry.is_running() {
            let bar = NSProgressIndicator::new(mtm);
            bar.setStyle(NSProgressIndicatorStyle::Bar);
            bar.setControlSize(objc2_app_kit::NSControlSize::Small);
            bar.setMinValue(0.0);
            bar.setMaxValue(1.0);
            if let Some(fraction) = entry.fraction() {
                bar.setIndeterminate(false);
                bar.setDoubleValue(fraction);
            } else {
                bar.setIndeterminate(true);
                // SAFETY: Starts the indeterminate animation; takes no arguments.
                unsafe { bar.startAnimation(None) };
            }
            text.addArrangedSubview(&bar);
            bar.widthAnchor()
                .constraintEqualToAnchor(&text.widthAnchor())
                .setActive(true);
        }
        let status = crate::ui::caption_label(mtm, &entry.status_text());
        text.addArrangedSubview(&status);
        text.setContentHuggingPriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        row.addArrangedSubview(&text);

        for (identifier, symbol, label) in row_actions(entry) {
            let button = crate::ui::secondary_symbol_button(
                mtm,
                symbol,
                &label,
                self,
                sel!(downloadsPanelRow:),
            );
            button.setTag(row_tag(entry.id));
            button.setIdentifier(Some(&NSString::from_str(identifier)));
            button.setToolTip(Some(&NSString::from_str(&label)));
            row.addArrangedSubview(&button);
        }
        Retained::into_super(row)
    }

    /// A row's name or one of its buttons was clicked.
    pub(crate) fn downloads_panel_row_pressed(&self, sender: &AnyObject) {
        let Some(button) = sender.downcast_ref::<NSButton>() else {
            return;
        };
        let Ok(id) = u64::try_from(button.tag()) else {
            return;
        };
        if let Some(identifier) = button.identifier() {
            self.act_on_download(&identifier.to_string(), id);
        }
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

fn row_tag(id: u64) -> isize {
    isize::try_from(id).unwrap_or(-1)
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
