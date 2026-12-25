// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The new tab page's content drawn in Swift (`NOCTIS_SWIFT_UI=1`). The backdrop, where the page
//! sits, opening, the shortcut sheet and the checks that a shortcut or closed tab is still there
//! stay here.

use objc2::rc::Weak;
use objc2::{DefinedClass, Message};
use objc2_app_kit::NSView;

use super::{MAX_RECENT, NewTabPage, RecentTab};
use crate::shortcuts::{self, MAX_SHORTCUTS};
use crate::space::SpaceId;
use crate::swift_ui::contract::{
    Action, NewTabAction, NewTabClosedTab, NewTabShortcut, NewTabSnapshot,
};

/// Favicons of closed tabs are sent this many pixels wide: 16 points at 2x.
const FAVICON_PIXELS: f64 = 32.0;

impl NewTabPage {
    /// Puts the Swift screen over `root`; false if it could not be made.
    pub(super) fn build_swift(&self, root: &NSView) -> bool {
        let page = Weak::from_retained(&self.retain());
        let Some(swift) =
            crate::swift_ui::make_new_tab_view(&self.swift_snapshot(&[]), move |action| {
                if let Some(page) = page.load() {
                    page.perform_swift(action);
                }
            })
        else {
            return false;
        };
        let view = &swift.view;
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(view);
        for constraint in [
            view.leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            view.trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            view.topAnchor().constraintEqualToAnchor(&root.topAnchor()),
            view.bottomAnchor()
                .constraintEqualToAnchor(&root.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = self.ivars().swift.set(swift);
        true
    }

    /// Sends the page's content unless it is what the screen already shows.
    pub(super) fn update_swift(&self, recent: &[RecentTab]) {
        let Some(swift) = self.ivars().swift.get() else {
            return;
        };
        let snapshot = self.swift_snapshot(recent);
        if self.ivars().sent.borrow().as_ref() == Some(&snapshot) {
            return;
        }
        swift.update(&snapshot);
        self.ivars().sent.replace(Some(snapshot));
    }

    fn swift_snapshot(&self, recent: &[RecentTab]) -> NewTabSnapshot {
        let space = self.ivars().space.borrow().clone();
        let shortcuts: Vec<NewTabShortcut> = space
            .as_ref()
            .map_or_else(Vec::new, shortcuts::list)
            .into_iter()
            .map(|shortcut| NewTabShortcut {
                title: crate::ui::display_text(&shortcut.title).into_owned(),
                url: shortcut.url,
                icon: shortcut
                    .icon
                    .map(|data| crate::swift_ui::base64(&data.to_vec())),
            })
            .collect();
        let closed = recent
            .iter()
            .take(MAX_RECENT)
            .map(|tab| NewTabClosedTab {
                position: u32::try_from(tab.position).unwrap_or(u32::MAX),
                title: crate::ui::display_text(if tab.title.trim().is_empty() {
                    &tab.url
                } else {
                    &tab.title
                })
                .into_owned(),
                url: crate::ui::display_text(&tab.url).into_owned(),
                time: self.closed_time(&tab.closed_at),
                icon: tab
                    .favicon
                    .as_ref()
                    .and_then(|image| crate::cocoa::png_data(image, FAVICON_PIXELS))
                    .map(|png| crate::swift_ui::base64(&png)),
            })
            .collect();
        NewTabSnapshot {
            engine: crate::window::search_engine().name().to_owned(),
            has_space: space.is_some(),
            can_add: space.is_some() && shortcuts.len() < MAX_SHORTCUTS,
            shortcuts,
            closed,
        }
    }

    fn perform_swift(&self, action: Action) {
        let Action::NewTab { action } = action else {
            return;
        };
        match action {
            NewTabAction::Search { text } => {
                self.submit(&text);
            }
            NewTabAction::OpenShortcut { index, url } => {
                if self.shortcut_at(index, &url).is_some() {
                    self.open_url(&url);
                }
            }
            NewTabAction::AddShortcut => self.edit(None),
            NewTabAction::EditShortcut { index, url } => {
                if let Some((_, index)) = self.shortcut_at(index, &url) {
                    self.edit(Some(index));
                }
            }
            NewTabAction::DeleteShortcut { index, url } => {
                if let Some((space, index)) = self.shortcut_at(index, &url) {
                    shortcuts::remove(&space, index);
                }
            }
            NewTabAction::ReopenClosedTab { index, position } => {
                let entry = usize::try_from(index)
                    .ok()
                    .and_then(|index| self.ivars().recent_tabs.borrow().get(index).cloned())
                    .filter(|(listed, _)| u32::try_from(*listed).ok() == Some(position));
                if let (Some((position, url)), Some(controller)) =
                    (entry, crate::window::controller_for_view(self.view()))
                {
                    controller.reopen_closed_tab_from_new_tab_page(position, &url);
                }
            }
        }
    }

    /// The space and index of the shortcut at `index` if it is still `url`.
    fn shortcut_at(&self, index: u32, url: &str) -> Option<(SpaceId, usize)> {
        let space = self.ivars().space.borrow().clone()?;
        let index = usize::try_from(index).ok()?;
        shortcuts::list(&space)
            .get(index)
            .is_some_and(|s| s.url == url)
            .then_some((space, index))
    }
}
