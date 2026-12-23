// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Keeps the background of the sidebar's clickable rows under the pointer: tab rows, space headers
//! that switch spaces, folder and site group headers, and the New Tab rows. Small buttons use
//! `HoverButton` instead.
//!
//! Rows are checked against the pointer whenever one reports it entered or left, the list is
//! rearranged or scrolled, a menu closes or the window's key state changes, so a background never
//! stays on a row that moved away from the pointer or under another window.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::DefinedClass;
use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSView, NSViewBoundsDidChangeNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol};

use super::WindowController;
use crate::ui::hover::pointer_over;
use crate::ui::row;

impl WindowController {
    /// Refreshes the backgrounds whenever `clip` scrolls; the returned observer must be kept.
    pub(crate) fn observe_tab_list_scroll(
        &self,
        clip: &NSView,
    ) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
        clip.setPostsBoundsChangedNotifications(true);
        let this = Weak::from(self);
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            if let Some(this) = this.load() {
                this.refresh_sidebar_hover();
            }
        });
        // SAFETY: The clip view posts this on the main thread, and without a queue the block runs
        // there synchronously; it holds the controller weakly, and the window keeps the observer.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSViewBoundsDidChangeNotification),
                Some(clip),
                None,
                &block,
            )
        }
    }

    /// Matches every row's and button's background in the sidebar to the pointer.
    pub(crate) fn refresh_sidebar_hover(&self) {
        let ivars = self.ivars();
        self.hover_tab_row_under_pointer();
        for header in ivars.space_headers.borrow().iter() {
            header.refresh_hover();
        }
        for header in ivars.folder_headers.borrow().iter() {
            header
                .view
                .setFillColor(&row::fill(pointer_over(&header.view)));
        }
        for view in self.stack_header_views() {
            view.setFillColor(&row::fill(pointer_over(&view)));
        }
        for row in ivars.new_tab_rows.borrow().iter() {
            row.refresh_hover();
        }
        if let Some(row) = ivars.private_new_tab_row.get() {
            row.refresh_hover();
        }
        for row in ivars.tab_rows.borrow().iter() {
            row.close.sync_hover();
            row.audio.sync_hover();
            row.compact_close_button.sync_hover();
        }
        self.sync_space_strip_hover();
    }
}
