// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Screenshots taken by the user (File > Take Screenshot): a selected area, the visible area or the
//! whole page. Each is copied to the clipboard and saved as PNG to the download folder.

use std::cell::Cell;
use std::path::PathBuf;

use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBezierPath, NSColor, NSCursor, NSEvent, NSPasteboard,
    NSPasteboardTypePNG, NSView, NSWindingRule,
};
use objc2_foundation::{
    NSData, NSDate, NSDateFormatter, NSLocale, NSPoint, NSRect, NSSize, NSString,
};
use objc2_web_kit::WKWebView;

use super::WindowController;
use crate::agent::capture::{Area, capture_png};

/// Darkening over the page while selecting an area.
const DIM_ALPHA: f64 = 0.3;

const SELECTION_LINE_WIDTH: f64 = 1.0;

/// Smaller drags count as a click and cancel the selection.
const MIN_SELECTION: f64 = 4.0;

/// Formats of the date and time in file names.
const FILE_DATE_FORMAT: &str = "yyyy-MM-dd";
const FILE_TIME_FORMAT: &str = "HH.mm.ss";

pub(crate) struct SelectorIvars {
    controller: Weak<WindowController>,
    web_view: Weak<WKWebView>,
    start: Cell<Option<NSPoint>>,
    selection: Cell<Option<NSRect>>,
    finished: Cell<bool>,
}

define_class!(
    /// Covers a web view while the user drags out the area to capture; Esc cancels.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisAreaSelector"]
    #[ivars = SelectorIvars]
    pub(crate) struct AreaSelector;

    impl AreaSelector {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::crosshairCursor());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let point = self.convertPoint_fromView(event.locationInWindow(), None);
            self.ivars().start.set(Some(point));
            self.ivars().selection.set(None);
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(start) = self.ivars().start.get() {
                let point = self.convertPoint_fromView(event.locationInWindow(), None);
                self.ivars().selection.set(Some(rect_between(start, point)));
                self.setNeedsDisplay(true);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            let selection = self
                .ivars()
                .selection
                .get()
                .filter(|r| r.size.width >= MIN_SELECTION && r.size.height >= MIN_SELECTION);
            self.finish(selection);
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel_operation(&self, _sender: Option<&AnyObject>) {
            self.finish(None);
        }

        /// Losing focus (another selection starts, the tab or window changes) cancels, so no
        /// overlay is left behind where Esc cannot reach it.
        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // Removed after AppKit finishes moving focus, which must not be changed meanwhile.
            if !self.ivars().finished.replace(true) {
                let this = self.retain();
                crate::cocoa::after(0.0, move || this.removeFromSuperview());
            }
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _rect: NSRect) {
            let path = NSBezierPath::bezierPathWithRect(self.bounds());
            let selection = self.ivars().selection.get();
            if let Some(selection) = selection {
                path.appendBezierPathWithRect(selection);
                path.setWindingRule(NSWindingRule::EvenOdd);
            }
            NSColor::colorWithWhite_alpha(0.0, DIM_ALPHA).setFill();
            path.fill();
            if let Some(selection) = selection {
                let outline = NSBezierPath::bezierPathWithRect(selection);
                outline.setLineWidth(SELECTION_LINE_WIDTH);
                NSColor::whiteColor().setStroke();
                outline.stroke();
            }
        }
    }
);

impl AreaSelector {
    fn new(controller: &WindowController, web_view: &WKWebView) -> Retained<Self> {
        let this = Self::alloc(controller.mtm()).set_ivars(SelectorIvars {
            controller: Weak::from(controller),
            web_view: Weak::from(web_view),
            start: Cell::new(None),
            selection: Cell::new(None),
            finished: Cell::new(false),
        });
        // SAFETY: NSView's designated initializer with a valid frame.
        let this: Retained<Self> =
            unsafe { msg_send![super(this), initWithFrame: web_view.bounds()] };
        this.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this
    }

    /// Removes the overlay and captures `selection` (in the overlay's coordinates), if any.
    fn finish(&self, selection: Option<NSRect>) {
        if self.ivars().finished.replace(true) {
            return;
        }
        let web_view = self.ivars().web_view.load();
        self.removeFromSuperview();
        let Some(web_view) = web_view else {
            return;
        };
        if let Some(window) = web_view.window() {
            window.makeFirstResponder(Some(&web_view));
        }
        if let (Some(selection), Some(controller)) = (selection, self.ivars().controller.load()) {
            let rect = self.convertRect_toView(selection, Some(&web_view));
            controller.take_screenshot(&web_view, Area::Rect(rect));
        }
    }
}

fn rect_between(a: NSPoint, b: NSPoint) -> NSRect {
    NSRect::new(
        NSPoint::new(a.x.min(b.x), a.y.min(b.y)),
        NSSize::new((a.x - b.x).abs(), (a.y - b.y).abs()),
    )
}

impl WindowController {
    /// Lets the user drag out an area of the page to capture.
    pub(crate) fn screenshot_area(&self) {
        let Some(web_view) = self.active_web_view() else {
            return;
        };
        let selector = AreaSelector::new(self, &web_view);
        web_view.addSubview(&selector);
        if let Some(window) = web_view.window() {
            window.makeFirstResponder(Some(&selector));
        }
        self.show_notice(
            super::copy_notice::Notice::Hint,
            &tr!("screenshot-select-hint"),
        );
    }

    pub(crate) fn screenshot_visible(&self) {
        if let Some(web_view) = self.active_web_view() {
            self.take_screenshot(&web_view, Area::Visible);
        }
    }

    pub(crate) fn screenshot_page(&self) {
        if let Some(web_view) = self.active_web_view() {
            self.take_screenshot(&web_view, Area::WholePage);
        }
    }

    fn take_screenshot(&self, web_view: &WKWebView, area: Area) {
        let this = self.retain();
        capture_png(web_view, area, move |result| match result {
            Ok(png) => this.deliver_screenshot(&png),
            Err(message) => {
                eprintln!("noctis: screenshot failed: {message}");
                this.show_notice(
                    super::copy_notice::Notice::Failed,
                    &tr!("screenshot-failed"),
                );
            }
        });
    }

    /// Copies the PNG to the clipboard and saves it to the download folder.
    fn deliver_screenshot(&self, png: &[u8]) {
        let data = NSData::with_bytes(png);
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: Reads an AppKit constant; stores PNG data under the PNG type.
        unsafe { pasteboard.setData_forType(Some(&data), NSPasteboardTypePNG) };
        let folder = super::settings::download_folder();
        let saved = std::fs::create_dir_all(&folder).and_then(|()| {
            let path = unique_path(&folder, &file_stem());
            std::fs::write(&path, png).map(|()| path)
        });
        match saved {
            Ok(_) => {
                let name = folder
                    .file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned());
                self.show_copy_notice(&tr!("screenshot-saved", folder = name));
            }
            Err(error) => {
                eprintln!("noctis: could not save the screenshot: {error}");
                self.show_copy_notice(&tr!("screenshot-copied"));
            }
        }
    }
}

/// "Screenshot <date> at <time>" in the user's language.
fn file_stem() -> String {
    let format = |pattern: &str| {
        let formatter = NSDateFormatter::new();
        formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(
            &NSString::from_str("en_US_POSIX"),
        )));
        formatter.setDateFormat(Some(&NSString::from_str(pattern)));
        formatter.stringFromDate(&NSDate::now()).to_string()
    };
    tr!(
        "screenshot-file-name",
        date = format(FILE_DATE_FORMAT),
        time = format(FILE_TIME_FORMAT)
    )
}

/// `<folder>/<stem>.png`, or `<stem> 2.png` and so on when taken.
fn unique_path(folder: &std::path::Path, stem: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{stem}.png")
        } else {
            format!("{stem} {n}.png")
        };
        let path = folder.join(name);
        if !path.exists() {
            return path;
        }
        n += 1;
    }
}
