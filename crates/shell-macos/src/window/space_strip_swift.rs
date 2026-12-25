// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The row of space dots drawn in Swift (`NOCTIS_SWIFT_UI=1`). Rust decides what it shows,
//! switches and moves spaces and opens the menus; Swift lays out the dots, scrolls them and
//! follows drags.

use std::cell::RefCell;

use noctis_core::space_nav::StripEntry;
use objc2::rc::{Retained, Weak};
use objc2::{DefinedClass, Message};
use objc2_app_kit::{NSLayoutConstraint, NSMenu, NSView};
use objc2_foundation::NSPoint;

use super::command::Command;
use super::sidebar_swift::swift_dot;
use super::space_strip::{
    PROFILE_NAME_HEIGHT, SPACE_STRIP_HEIGHT, dot_description, entry_has, profile_label,
    shown_entries,
};
use super::{WindowController, space_order};
use crate::space::{self, SpaceId};
use crate::swift_ui::contract::{Action, SpaceStrip, SpaceStripAction, StripDot, StripTarget};
use crate::swift_ui::{CommandOwner, SwiftView};

pub(crate) struct SpaceStripSwift {
    view: SwiftView,
    height: Retained<NSLayoutConstraint>,
    /// What each dot stands for, by position.
    entries: RefCell<Vec<StripEntry>>,
}

impl WindowController {
    /// Puts the Swift row in `sidebar`, its bottom `gap` above `below`; None without
    /// `NOCTIS_SWIFT_UI=1` or if it could not be made.
    pub(crate) fn add_swift_space_strip(
        &self,
        sidebar: &NSView,
        below: &NSView,
        gap: f64,
    ) -> Option<Retained<NSView>> {
        if !crate::swift_ui::enabled() {
            return None;
        }
        let (strip, entries) = self.swift_space_strip();
        let window = Weak::from(self);
        let view = crate::swift_ui::make_space_strip_view(
            CommandOwner::window(self),
            &strip,
            move |action| {
                if let (Some(window), Action::SpaceStrip { action }) = (window.load(), action) {
                    window.perform_space_strip(action);
                }
            },
        )?;
        let ns_view = view.view.clone();
        sidebar.addSubview(&ns_view);
        let height = ns_view
            .heightAnchor()
            .constraintEqualToConstant(self.swift_strip_height(&strip));
        for constraint in [
            ns_view
                .leadingAnchor()
                .constraintEqualToAnchor(&sidebar.leadingAnchor()),
            ns_view
                .trailingAnchor()
                .constraintEqualToAnchor(&sidebar.trailingAnchor()),
            ns_view
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&below.topAnchor(), -gap),
            height.clone(),
        ] {
            constraint.setActive(true);
        }
        ns_view.setHidden(!strip.shown);
        let _ = self.ivars().space_strip_swift.set(SpaceStripSwift {
            view,
            height,
            entries: RefCell::new(entries),
        });
        Some(ns_view)
    }

    /// Sends the row to Swift; false when it is not drawn in Swift.
    pub(super) fn refresh_swift_space_strip(&self) -> bool {
        let Some(swift) = self.ivars().space_strip_swift.get() else {
            return false;
        };
        let (strip, entries) = self.swift_space_strip();
        swift.height.setConstant(self.swift_strip_height(&strip));
        swift.view.view.setHidden(!strip.shown);
        swift.view.update(&strip);
        swift.entries.replace(entries);
        true
    }

    /// The row keeps its room in the narrow sidebar, where it hides, as the AppKit row does.
    fn swift_strip_height(&self, strip: &SpaceStrip) -> f64 {
        if self.is_private() {
            0.0
        } else if strip.profile.is_some() {
            SPACE_STRIP_HEIGHT + PROFILE_NAME_HEIGHT
        } else {
            SPACE_STRIP_HEIGHT
        }
    }

    /// What the dot at `position` stands for.
    pub(super) fn strip_entry(&self, position: usize) -> Option<StripEntry> {
        if let Some(swift) = self.ivars().space_strip_swift.get() {
            return swift.entries.borrow().get(position).cloned();
        }
        let strip = self.ivars().space_strip.get()?;
        strip.items.borrow().get(position).map(|i| i.entry.clone())
    }

    fn swift_space_strip(&self) -> (SpaceStrip, Vec<StripEntry>) {
        let spaces = space::all();
        let current = self.current_space();
        let mut dots = Vec::new();
        let mut entries = Vec::new();
        let mut gap = false;
        for entry in shown_entries(space::strip_entries()) {
            let (key, group, profile_dot, label) = match &entry {
                StripEntry::Separator => {
                    gap = true;
                    continue;
                }
                StripEntry::Space(id) => {
                    let Some(space) = spaces.iter().find(|s| s.id == *id) else {
                        continue;
                    };
                    (
                        id.as_str().to_owned(),
                        space.profile.as_str().to_owned(),
                        false,
                        space::space_label(space),
                    )
                }
                StripEntry::Profile(profile) => {
                    if !spaces.iter().any(|s| s.profile == *profile) {
                        continue;
                    }
                    let key = profile.as_str().to_owned();
                    (key.clone(), key, true, profile_label(profile, &spaces))
                }
            };
            let mark = self.entry_mark(&entry);
            let drags = !profile_dot
                && spaces
                    .iter()
                    .filter(|s| s.profile.as_str() == group)
                    .nth(1)
                    .is_some();
            dots.push(StripDot {
                key,
                group,
                profile_dot,
                label: dot_description(&label, mark),
                current: current.as_ref().is_some_and(|c| entry_has(&entry, c)),
                mark: swift_dot(mark),
                gap: std::mem::take(&mut gap) && !entries.is_empty(),
                drags,
            });
            entries.push(entry);
        }
        let shown = !self.is_private() && !self.ivars().sidebar_compact.get();
        let profile = current
            .as_ref()
            .and_then(space::profile_of)
            .filter(|_| shown && space::has_several_profiles())
            .map(|profile| space::profile_name(&profile));
        let profile_label = profile.as_deref().map_or_else(String::new, |name| {
            tr!("spaces-profile-name-accessibility", name = name)
        });
        let strip = SpaceStrip {
            dots,
            profile,
            profile_label,
            shows_add: shown,
            shown,
        };
        (strip, entries)
    }

    fn perform_space_strip(&self, action: SpaceStripAction) {
        match action {
            SpaceStripAction::Press { position } => {
                if let Ok(position) = usize::try_from(position) {
                    self.space_strip_pressed(position);
                }
            }
            SpaceStripAction::Menu { target, x, y } => {
                if let Some(menu) = self.space_strip_target_menu(&target) {
                    self.pop_up_space_strip_menu(&menu, x, y);
                }
            }
            SpaceStripAction::NewSpace => self.perform(Command::NewSpace { space: None }),
            SpaceStripAction::MoveSpace {
                space,
                position,
                order,
            } => {
                if let Ok(position) = usize::try_from(position) {
                    space_order::move_space_in_order(&SpaceId::new(space), position, &order);
                }
            }
        }
    }

    fn space_strip_target_menu(&self, target: &StripTarget) -> Option<Retained<NSMenu>> {
        match target {
            StripTarget::Dot { position } => {
                match self.strip_entry(usize::try_from(*position).ok()?)? {
                    StripEntry::Space(space) => self.space_context_menu(&space, true),
                    StripEntry::Profile(profile) => self.profile_context_menu(&profile),
                    StripEntry::Separator => None,
                }
            }
            StripTarget::Profile => {
                let profile = self.current_space().as_ref().and_then(space::profile_of)?;
                self.profile_context_menu(&profile)
            }
            StripTarget::Empty => Some(self.space_strip_menu()),
        }
    }

    /// Opens `menu` at `x`, `y` (top-left origin) in the row's view.
    fn pop_up_space_strip_menu(&self, menu: &NSMenu, x: f64, y: f64) {
        let Some(view) = self
            .ivars()
            .space_strip_swift
            .get()
            .map(|s| s.view.view.retain())
        else {
            return;
        };
        let y = if view.isFlipped() {
            y
        } else {
            view.bounds().size.height - y
        };
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(x, y), Some(&view));
    }
}
