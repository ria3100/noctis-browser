// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Strip along the top of the bottom terminal that switches between the current space's
//! terminals.

use objc2::DefinedClass;
use objc2_app_kit::NSView;
use objc2_foundation::NSRect;

use super::WindowController;

mod swift;

pub(crate) const STRIP_HEIGHT: f64 = 24.0;

struct ItemSpec {
    /// `TerminalView::id`, which actions name.
    terminal: u64,
    title: String,
    tooltip: String,
    selected: bool,
    working: bool,
    attention: bool,
}

impl WindowController {
    /// Called once when building the panel. Private windows have no spaces, so they get no strip.
    pub(crate) fn make_terminal_strip(&self, panel: &NSView) {
        if !self.is_private() {
            self.add_swift_terminal_strip(panel);
        }
    }

    /// `false` without a strip.
    pub(crate) fn layout_terminal_strip(&self, frame: NSRect) -> bool {
        match self.ivars().terminal_strip.get() {
            Some(strip) => {
                strip.setFrame(frame);
                true
            }
            None => false,
        }
    }

    fn strip_items(&self) -> Vec<ItemSpec> {
        let Some(space_id) = self.terminal_space() else {
            return Vec::new();
        };
        let space = crate::space::get(&space_id);
        let space_name = space.as_ref().map_or_else(String::new, |s| s.name.clone());
        let (views, selected) = self
            .ivars()
            .terminals
            .borrow()
            .get(&space_id)
            .map_or((Vec::new(), None), |e| {
                (e.views.clone(), e.panel.shown(e.views.len()))
            });
        let mut items = Vec::new();
        let folder = space
            .as_ref()
            .and_then(|s| crate::space::working_folder(&s.id));
        let count = views.len();
        for (index, view) in views.iter().enumerate() {
            items.push(ItemSpec {
                terminal: view.id(),
                title: view.shell_title().unwrap_or_else(|| {
                    if count > 1 {
                        format!("{space_name} {}", index + 1)
                    } else {
                        space_name.clone()
                    }
                }),
                tooltip: view
                    .shell_directory()
                    .or_else(|| folder.clone())
                    .map_or_else(String::new, |f| f.display().to_string()),
                selected: selected == Some(index),
                working: view.is_working(),
                attention: view.needs_attention(),
            });
        }
        items
    }
}
