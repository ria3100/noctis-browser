// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The switcher's list, drawn in Swift. The keys and the order stay in the switcher.

use objc2::{DefinedClass, Message};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::{MAX_ROWS, PADDING, SWITCH, WIDTH};
use crate::swift_ui::contract::{SwitcherRow, SwitcherSnapshot};
use crate::window::{TabId, WindowController};

/// A row of the Swift list (`Sizing.row`).
const ROW_HEIGHT: f64 = 32.0;
const FAVICON_PIXELS: f64 = 32.0;

fn height(rows: usize) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "at most MAX_ROWS")]
    let shown = rows.min(MAX_ROWS) as f64;
    shown * ROW_HEIGHT + PADDING * 2.0
}

fn rows(controller: &WindowController, order: &[TabId]) -> Vec<SwitcherRow> {
    let tabs = controller.ivars().tabs.borrow();
    order
        .iter()
        .filter_map(|id| {
            let tab = tabs.iter().find(|t| t.id == *id)?;
            let title = crate::window::tabs::tab_title(tab);
            Some(SwitcherRow {
                id: id.0,
                title: crate::ui::display_text(&title).into_owned(),
                icon: tab
                    .favicon
                    .as_deref()
                    .and_then(|image| crate::cocoa::png_data(image, FAVICON_PIXELS))
                    .map(|png| crate::swift_ui::base64(&png)),
            })
        })
        .collect()
}

/// Makes the list at the first call of a switch and updates it at later ones. The switch is not
/// borrowed while Swift is called.
pub(super) fn show() {
    let Some((controller, order, index, mut kept, shown)) = SWITCH.with_borrow_mut(|s| {
        s.as_mut().map(|s| {
            (
                s.controller.retain(),
                s.order.clone(),
                s.index,
                std::mem::take(&mut s.swift_rows),
                s.swift.is_some(),
            )
        })
    }) else {
        return;
    };
    if shown {
        // Tabs closed since the start leave the list.
        let tabs = controller.ivars().tabs.borrow();
        kept.retain(|row| tabs.iter().any(|t| t.id.0 == row.id));
    } else {
        kept = rows(&controller, &order);
    }
    let Some(selected) = order.get(index).map(|id| id.0) else {
        return;
    };
    let snapshot = SwitcherSnapshot {
        rows: kept,
        selected,
        max_rows: u32::try_from(MAX_ROWS).unwrap_or(u32::MAX),
    };
    let height = height(snapshot.rows.len());
    let page = controller.page_area();
    let frame = NSRect::new(
        NSPoint::new(
            page.origin.x + (page.size.width - WIDTH) / 2.0,
            page.origin.y + (page.size.height - height) / 2.0,
        ),
        NSSize::new(WIDTH, height),
    );
    let made = if shown {
        None
    } else {
        let Some(swift) = crate::swift_ui::make_switcher_view(&snapshot) else {
            eprintln!("noctis: could not make the tab switcher");
            return;
        };
        if let Some(root) = controller
            .ivars()
            .window
            .get()
            .and_then(|w| w.contentView())
        {
            swift
                .view
                .setTranslatesAutoresizingMaskIntoConstraints(true);
            root.addSubview(&swift.view);
        }
        Some(swift)
    };
    // Taken out of the switch while Swift is called, and then put back.
    let swift =
        made.or_else(|| SWITCH.with_borrow_mut(|s| s.as_mut().and_then(|s| s.swift.take())));
    let Some(swift) = swift else { return };
    if shown {
        swift.update(&snapshot);
    }
    swift.view.setFrame(frame);
    let ended = SWITCH.with_borrow_mut(|s| match s {
        Some(s) => {
            s.swift = Some(swift);
            s.swift_rows = snapshot.rows;
            None
        }
        None => Some(swift),
    });
    if let Some(swift) = ended {
        swift.view.removeFromSuperview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_stops_growing_at_the_rows_shown() {
        assert!((height(2) - 80.0).abs() < f64::EPSILON);
        assert!((height(MAX_ROWS) - height(200)).abs() < f64::EPSILON);
    }
}
