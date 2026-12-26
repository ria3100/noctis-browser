// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The smallest size of browser windows.

use objc2_app_kit::NSWindow;
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// Room for the standard sidebar and a page beside it.
const MIN_WIDTH: f64 = 500.0;
/// Room for a page and the smallest terminal below the toolbar.
const MIN_HEIGHT: f64 = 360.0;

/// Keeps the user from making `window` smaller.
pub(super) fn limit(window: &NSWindow) {
    window.setContentMinSize(NSSize::new(MIN_WIDTH, MIN_HEIGHT));
}

/// Enlarges a window placed smaller, which its limit does not prevent.
pub(super) fn grow(window: &NSWindow) {
    let frame = window.frame();
    let screen = window.screen().map(|screen| screen.visibleFrame());
    let grown = grown_frame(frame, screen);
    if grown != frame {
        window.setFrame_display(grown, false);
    }
}

/// `frame`, enlarged from its top left corner to the smallest size if needed and then moved into
/// `screen`.
fn grown_frame(frame: NSRect, screen: Option<NSRect>) -> NSRect {
    let NSSize { width, height } = frame.size;
    if width >= MIN_WIDTH && height >= MIN_HEIGHT {
        return frame;
    }
    let top = frame.origin.y + height;
    let (width, height) = (width.max(MIN_WIDTH), height.max(MIN_HEIGHT));
    let mut origin = NSPoint::new(frame.origin.x, top - height);
    if let Some(screen) = screen {
        let right = screen.origin.x + screen.size.width;
        let top = screen.origin.y + screen.size.height;
        origin.x = origin.x.min(right - width).max(screen.origin.x);
        // The toolbar stays reachable on a screen lower than the window.
        origin.y = origin.y.max(screen.origin.y).min(top - height);
    }
    NSRect::new(origin, NSSize::new(width, height))
}

#[cfg(test)]
mod tests {
    use super::grown_frame;
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    const SCREEN: NSRect = NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width: 1440.0,
            height: 870.0,
        },
    };

    #[test]
    fn a_small_window_grows_from_its_top_left_corner() {
        let grown = grown_frame(rect(100.0, 400.0, 300.0, 200.0), Some(SCREEN));
        assert_eq!(grown, rect(100.0, 240.0, 500.0, 360.0));
        let narrow = grown_frame(rect(100.0, 100.0, 300.0, 700.0), None);
        assert_eq!(narrow, rect(100.0, 100.0, 500.0, 700.0));
    }

    #[test]
    fn a_grown_window_stays_on_its_screen() {
        let corner = grown_frame(rect(1140.0, 0.0, 300.0, 200.0), Some(SCREEN));
        assert_eq!(corner, rect(940.0, 0.0, 500.0, 360.0));
    }

    #[test]
    fn a_large_enough_window_is_left_where_it_is() {
        let off_screen = rect(1300.0, -200.0, 500.0, 360.0);
        assert_eq!(grown_frame(off_screen, Some(SCREEN)), off_screen);
    }
}
