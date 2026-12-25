// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The row of space dots at the bottom of the sidebar: a dot for every space of every profile,
//! grouped by profile, with one dot for a profile that lists all its spaces, and after it a button
//! for a new space fixed at the sidebar's edge. Clicking a dot makes its space (or its profile's
//! last used space) current. The dots spread over the row while they fit at full size, then shrink
//! (all but the current one); when even that does not fit the row scrolls sideways and keeps the
//! current dot in view. Its context menus switch between the one-space and all-spaces views.
//! While there are several profiles, the current space's profile is named in a line above it.

use noctis_core::space_nav::StripEntry;
use objc2::rc::{Retained, Weak};

use super::command::{Command, set_control_command};
use super::spaces::MenuLine;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLineBreakMode, NSMenu, NSScrollView, NSStackView, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow,
};
use objc2_foundation::NSString;

use std::cell::RefCell;
use std::collections::HashSet;

use super::space_dot::SpaceDot;
use super::tab_activity::{self, Dot};
use super::{TabId, WindowController, all_controllers};
use crate::space::{self, ProfileId, Space, SpaceId};
use crate::ui::icon_button::IconButton;
use crate::ui::tokens::spacing;

pub(super) const SPACE_STRIP_HEIGHT: f64 = 30.0;
/// Side of New Space.
const ADD_SIZE: f64 = 28.0;
/// Space between the row and New Space after it.
const NEW_SPACE_GAP: f64 = spacing::SMALL;
/// From the sidebar's trailing edge to New Space's center, which lines it up with the headers' "…".
const NEW_SPACE_CENTER_INSET: f64 = 24.0;
/// Narrowest width per dot at which all dots keep their full size.
const LARGE_MIN_CELL: f64 = 32.0;
/// Narrowest width per dot; below it the row scrolls.
const SMALL_MIN_CELL: f64 = 17.0;
/// Extra space between the dots of two profiles.
pub(super) const PROFILE_GAP: f64 = spacing::STANDARD;
/// Height of the line naming the current profile above the row.
pub(super) const PROFILE_NAME_HEIGHT: f64 = 16.0;

thread_local! {
    /// Spaces with site notifications posted while no watched window showed them; not saved.
    static UNREAD: RefCell<HashSet<SpaceId>> = RefCell::new(HashSet::new());
}

pub(crate) fn refresh_all_space_marks() {
    for controller in all_controllers() {
        controller.refresh_space_strip_marks();
    }
}

pub(super) struct Item {
    /// A space or a profile.
    pub(super) entry: StripEntry,
    pub(super) dot: SpaceDot,
    width: Retained<NSLayoutConstraint>,
    /// The tooltip last set, which names the mark.
    description: RefCell<String>,
    /// The look last drawn.
    shown: RefCell<Option<DotLook>>,
    /// Made when it opens, since it lists the space's recipes and depends on the profiles.
    _menu: Option<crate::ui::live_menu::LiveMenu>,
}

/// What a dot shows apart from its mark.
#[derive(Clone, PartialEq)]
struct DotLook {
    /// Its position in the row, the buttons' tag.
    position: usize,
    current: bool,
    /// `DotLayout::cell`, compared by bits.
    cell: u64,
    large: bool,
    label: String,
}

pub(crate) struct SpaceStrip {
    /// Holds the row.
    sidebar: Retained<NSView>,
    pub(super) scroll: Retained<NSScrollView>,
    pub(super) stack: Retained<NSStackView>,
    /// New Space, outside the row; hidden in the narrow sidebar.
    add: Retained<IconButton>,
    /// Watches the row scroll, to clear the background under the pointer.
    _scrolled: Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>,
    /// Ends the row before `add`; active while that shows.
    beside_add: Retained<NSLayoutConstraint>,
    pub(super) items: std::cell::RefCell<Vec<Item>>,
    /// What the row shows.
    pub(super) arranged: std::cell::RefCell<Vec<StripEntry>>,
    /// The space last scrolled into view, and the row's width then.
    revealed: std::cell::RefCell<(Option<SpaceId>, f64)>,
    profile: ProfileLine,
}

/// The line naming the current space's profile, and its height (zero while hidden).
struct ProfileLine {
    view: Retained<NSView>,
    name: Retained<NSTextField>,
    height: Retained<NSLayoutConstraint>,
}

/// How the row lays out its dots.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DotLayout {
    /// Width of each dot's button.
    cell: f64,
    /// Whether every dot has its full size, not only the current one.
    large: bool,
}

/// The layout of `dots` dots, with `gaps` gaps between profiles, in a row `width` wide.
fn dot_layout(width: f64, dots: usize, gaps: usize) -> DotLayout {
    let count = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    let room = PROFILE_GAP.mul_add(-count(gaps), width).max(0.0);
    let cell = (room / count(dots.max(1))).floor();
    if cell >= LARGE_MIN_CELL {
        DotLayout { cell, large: true }
    } else {
        DotLayout {
            cell: cell.max(SMALL_MIN_CELL),
            large: false,
        }
    }
}

/// The entries the row shows: none when there would be a single dot.
pub(super) fn shown_entries(entries: Vec<StripEntry>) -> Vec<StripEntry> {
    let dots = entries
        .iter()
        .filter(|e| **e != StripEntry::Separator)
        .count();
    if dots > 1 { entries } else { Vec::new() }
}

/// Whether the item for `entry` stands for `space`.
pub(super) fn entry_has(entry: &StripEntry, space: &SpaceId) -> bool {
    match entry {
        StripEntry::Space(id) => id == space,
        StripEntry::Profile(profile) => space::profile_of(space).as_ref() == Some(profile),
        StripEntry::Separator => false,
    }
}

/// "Personal (Main and Work)": the profile's name and its spaces'.
pub(super) fn profile_label(profile: &ProfileId, spaces: &[Space]) -> String {
    let names: Vec<String> = spaces
        .iter()
        .filter(|s| s.profile == *profile)
        .map(|s| s.name.clone())
        .collect();
    tr!(
        "spaces-strip-profile",
        profile = space::profile_name(profile),
        spaces = space::list_text(&names)
    )
}

/// Which of two marks a profile's dot shows: needing attention, else working, else unread.
fn stronger(a: Dot, b: Dot) -> Dot {
    let rank = |dot: Dot| match dot {
        Dot::Hidden => 0,
        Dot::Unread => 1,
        Dot::Busy => 2,
        Dot::Attention => 3,
    };
    if rank(b) > rank(a) { b } else { a }
}

impl WindowController {
    /// Built once per window in `sidebar`, its bottom `gap` above `below`; returns the view at its
    /// top.
    pub(crate) fn add_space_strip(
        &self,
        sidebar: &NSView,
        below: &NSView,
        gap: f64,
    ) -> Retained<NSView> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(0.0);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let document = NSView::new(mtm);
        document.setTranslatesAutoresizingMaskIntoConstraints(false);
        document.addSubview(&stack);
        let scroll = NSScrollView::new(mtm);
        scroll.setDrawsBackground(false);
        scroll.setHasHorizontalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setHorizontalScrollElasticity(objc2_app_kit::NSScrollElasticity::Allowed);
        scroll.setDocumentView(Some(&document));
        scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
        scroll.setAccessibilityLabel(Some(&NSString::from_str(&tr!("spaces-strip"))));
        let add = self.new_space_button();
        let menu = self.space_strip_menu();
        // SAFETY: The views retain the menu; item targets reference the controller weakly.
        unsafe {
            scroll.setMenu(Some(&menu));
            document.setMenu(Some(&menu));
            add.setMenu(Some(&menu));
        }
        // Private windows have no spaces to switch between.
        scroll.setHidden(self.is_private());
        add.setHidden(self.is_private());
        sidebar.addSubview(&scroll);
        sidebar.addSubview(&add);
        let height = if self.is_private() {
            0.0
        } else {
            SPACE_STRIP_HEIGHT
        };
        let clip = scroll.contentView();
        // Gives way to ending before New Space (`beside_add`) while that shows.
        let trailing = scroll.trailingAnchor().constraintEqualToAnchor_constant(
            &sidebar.trailingAnchor(),
            -super::sidebar::SIDEBAR_PADDING,
        );
        trailing.setPriority(750.0);
        trailing.setActive(true);
        let beside_add = scroll
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&add.leadingAnchor(), -NEW_SPACE_GAP);
        for constraint in [
            scroll.leadingAnchor().constraintEqualToAnchor_constant(
                &sidebar.leadingAnchor(),
                super::sidebar::SIDEBAR_PADDING,
            ),
            scroll
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&below.topAnchor(), -gap),
            scroll.heightAnchor().constraintEqualToConstant(height),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
            document
                .bottomAnchor()
                .constraintEqualToAnchor(&clip.bottomAnchor()),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .widthAnchor()
                .constraintGreaterThanOrEqualToAnchor(&clip.widthAnchor()),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor(&document.leadingAnchor()),
            stack
                .trailingAnchor()
                .constraintEqualToAnchor(&document.trailingAnchor()),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&document.centerYAnchor()),
            add.widthAnchor().constraintEqualToConstant(ADD_SIZE),
            add.heightAnchor().constraintEqualToConstant(ADD_SIZE),
            add.centerYAnchor()
                .constraintEqualToAnchor(&scroll.centerYAnchor()),
            add.centerXAnchor().constraintEqualToAnchor_constant(
                &sidebar.trailingAnchor(),
                -NEW_SPACE_CENTER_INSET,
            ),
        ] {
            constraint.setActive(true);
        }
        let profile = self.add_profile_line(sidebar, &scroll);
        let top = profile.view.clone();
        let _ = self.ivars().space_strip.set(SpaceStrip {
            scroll: scroll.clone(),
            stack,
            add,
            _scrolled: self.observe_strip_scroll(&clip),
            sidebar: sidebar.retain(),
            beside_add,
            items: std::cell::RefCell::default(),
            arranged: std::cell::RefCell::default(),
            revealed: std::cell::RefCell::default(),
            profile,
        });
        top
    }

    /// The line above `strip`, its text lined up with the space headers' names.
    fn add_profile_line(&self, sidebar: &NSView, strip: &NSView) -> ProfileLine {
        let mtm = self.mtm();
        let line = NSView::new(mtm);
        line.setTranslatesAutoresizingMaskIntoConstraints(false);
        line.setHidden(true);
        let name = crate::ui::caption_label(mtm, "");
        name.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        name.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        name.setTranslatesAutoresizingMaskIntoConstraints(false);
        name.setAccessibilityElement(false);
        line.setAccessibilityElement(true);
        // SAFETY: Reads a constant defined by AppKit.
        line.setAccessibilityRole(Some(unsafe {
            objc2_app_kit::NSAccessibilityStaticTextRole
        }));
        line.addSubview(&name);
        sidebar.addSubview(&line);
        let height = line.heightAnchor().constraintEqualToConstant(0.0);
        let leading = super::sidebar::SIDEBAR_PADDING + super::spaces::HEADER_LEADING;
        for constraint in [
            height.clone(),
            line.bottomAnchor()
                .constraintEqualToAnchor(&strip.topAnchor()),
            line.leadingAnchor()
                .constraintEqualToAnchor(&sidebar.leadingAnchor()),
            line.trailingAnchor()
                .constraintEqualToAnchor(&sidebar.trailingAnchor()),
            name.leadingAnchor()
                .constraintEqualToAnchor_constant(&line.leadingAnchor(), leading),
            name.trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&line.trailingAnchor(), -leading),
            name.centerYAnchor()
                .constraintEqualToAnchor(&line.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        ProfileLine {
            view: line,
            name,
            height,
        }
    }

    /// Names the current space's profile while there are several, except in the narrow sidebar;
    /// hidden, the line takes no room.
    fn refresh_profile_line(&self, strip: &SpaceStrip, spaces: &[Space]) {
        let current = self.current_space().and_then(|id| {
            spaces
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.profile.clone())
        });
        let shown = !self.is_private()
            && !self.ivars().sidebar_compact.get()
            && space::has_several_profiles();
        let profile = current.filter(|_| shown);
        strip.profile.view.setHidden(profile.is_none());
        strip.profile.height.setConstant(if profile.is_some() {
            PROFILE_NAME_HEIGHT
        } else {
            0.0
        });
        let Some(profile) = profile else {
            return;
        };
        let name = space::profile_name(&profile);
        strip
            .profile
            .name
            .setStringValue(&NSString::from_str(&name));
        strip
            .profile
            .view
            .setToolTip(Some(&NSString::from_str(&name)));
        strip
            .profile
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&tr!(
                "spaces-profile-name-accessibility",
                name = name.as_str()
            ))));
        let Some(menu) = self.profile_context_menu(&profile) else {
            return;
        };
        // SAFETY: The views retain the menu; item targets reference the controller weakly.
        unsafe {
            strip.profile.view.setMenu(Some(&menu));
            strip.profile.name.setMenu(Some(&menu));
        }
    }

    fn make_space_strip_item(&self, entry: &StripEntry) -> Item {
        let dot = SpaceDot::new(self.mtm(), self, sel!(spaceStripPressed:));
        dot.button
            .set_press_handler(Some(super::space_order::press_space_dot));
        let width = dot
            .button
            .widthAnchor()
            .constraintEqualToConstant(LARGE_MIN_CELL);
        width.setActive(true);
        dot.button
            .heightAnchor()
            .constraintEqualToConstant(SPACE_STRIP_HEIGHT)
            .setActive(true);
        let menu = match entry {
            StripEntry::Space(id) => Some(self.live_space_menu(id, true)),
            StripEntry::Profile(profile) => {
                let this = Weak::from(self);
                let profile = profile.clone();
                Some(crate::ui::live_menu::LiveMenu::new(self.mtm(), move || {
                    this.load()?.profile_context_menu(&profile)
                }))
            }
            StripEntry::Separator => None,
        };
        if let Some(menu) = &menu {
            // SAFETY: The button retains the menu; item targets reference the controller weakly.
            unsafe { dot.button.setMenu(Some(&menu.menu)) };
        }
        Item {
            entry: entry.clone(),
            dot,
            width,
            description: RefCell::default(),
            shown: RefCell::default(),
            _menu: menu,
        }
    }

    /// Rebuilds the row when spaces change and updates each dot's state.
    pub(crate) fn refresh_space_strip(&self) {
        self.note_space_seen();
        if self.refresh_swift_space_strip() {
            return;
        }
        let Some(strip) = self.ivars().space_strip.get() else {
            return;
        };
        let spaces = space::all();
        let arranged = shown_entries(space::strip_entries());
        let rearranged = *strip.arranged.borrow() != arranged;
        if rearranged {
            self.arrange_space_strip(strip, &arranged);
        }
        // The narrow sidebar has no room for the row; its headers show the marks.
        let compact = self.ivars().sidebar_compact.get();
        let shows_add = !self.is_private() && !compact;
        strip.add.setHidden(!shows_add);
        strip.beside_add.setActive(shows_add);
        strip.scroll.setHidden(self.is_private() || compact);
        self.refresh_profile_line(strip, &spaces);
        // The width after a pending change of the sidebar's width.
        strip.sidebar.layoutSubtreeIfNeeded();
        let width = strip.scroll.frame().size.width;
        let gaps = arranged
            .iter()
            .filter(|e| **e == StripEntry::Separator)
            .count();
        let layout = dot_layout(width, strip.items.borrow().len(), gaps);
        let current = self.current_space();
        for (position, item) in strip.items.borrow().iter().enumerate() {
            let is_current = current
                .as_ref()
                .is_some_and(|current| entry_has(&item.entry, current));
            let look = dot_look(&item.entry, &spaces, position, is_current, layout);
            if item.shown.borrow().as_ref() != look.as_ref()
                && let Some(look) = look
            {
                self.draw_dot(item, &look);
                item.shown.replace(Some(look));
            }
        }
        // Only when the current space or the row's width changes, so it does not undo scrolling.
        let revealed = (current, width);
        if width > 0.0 && *strip.revealed.borrow() != revealed {
            strip.revealed.replace(revealed);
            self.reveal_current_in_strip(strip);
        }
        if rearranged {
            if let Some(document) = strip.scroll.documentView() {
                document.layoutSubtreeIfNeeded();
            }
            self.sync_space_strip_hover();
        }
    }

    fn arrange_space_strip(&self, strip: &SpaceStrip, arranged: &[StripEntry]) {
        for view in strip.stack.arrangedSubviews() {
            strip.stack.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let mut old: Vec<Item> = strip.items.borrow_mut().drain(..).collect();
        let mut items: Vec<Item> = Vec::new();
        for entry in arranged {
            if *entry == StripEntry::Separator {
                if let Some(last) = items.last() {
                    strip
                        .stack
                        .setCustomSpacing_afterView(PROFILE_GAP, &last.dot.button);
                }
                continue;
            }
            let item = match old.iter().position(|i| i.entry == *entry) {
                Some(index) => old.remove(index),
                None => self.make_space_strip_item(entry),
            };
            strip.stack.addArrangedSubview(&item.dot.button);
            items.push(item);
        }
        strip.items.replace(items);
        strip.arranged.replace(arranged.to_vec());
        strip.revealed.replace((None, 0.0));
        for item in &old {
            item.dot.button.sync_hover();
        }
    }

    /// Keeps the background under the pointer right while the row scrolls.
    fn observe_strip_scroll(
        &self,
        clip: &NSView,
    ) -> Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>> {
        clip.setPostsBoundsChangedNotifications(true);
        let this = objc2::rc::Weak::from(self);
        let block = block2::RcBlock::new(
            move |_: std::ptr::NonNull<objc2_foundation::NSNotification>| {
                if let Some(this) = this.load() {
                    this.sync_space_strip_hover();
                }
            },
        );
        // SAFETY: The clip view posts this on the main thread, and without a queue the block runs
        // there synchronously; it holds the controller weakly, and the strip keeps the observer.
        unsafe {
            objc2_foundation::NSNotificationCenter::defaultCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(objc2_app_kit::NSViewBoundsDidChangeNotification),
                    Some(clip),
                    None,
                    &block,
                )
        }
    }

    /// Clears or shows the background under the pointer after the row moved under it or the
    /// window's key state changed.
    pub(crate) fn sync_space_strip_hover(&self) {
        let Some(strip) = self.ivars().space_strip.get() else {
            return;
        };
        strip.add.sync_hover();
        for item in strip.items.borrow().iter() {
            item.dot.button.sync_hover();
        }
    }

    fn draw_dot(&self, item: &Item, look: &DotLook) {
        item.width.setConstant(f64::from_bits(look.cell));
        item.dot
            .button
            .setTag(isize::try_from(look.position).unwrap_or(isize::MAX));
        self.finish_strip_item(
            item,
            look.current,
            DotLayout {
                cell: f64::from_bits(look.cell),
                large: look.large,
            },
            &look.label,
        );
    }

    /// The menu of a profile's dot and name; its items act on the profile's first space.
    pub(crate) fn profile_context_menu(&self, profile: &ProfileId) -> Option<Retained<NSMenu>> {
        let first = space::spaces_of(profile).into_iter().next()?;
        let space = || Some(first.id.as_str().to_owned());
        let item = |title: String, command: Command| MenuLine::Command { title, command };
        Some(self.menu_from_lines(&[
            item(tr!("menu-new-space"), Command::NewSpace { space: space() }),
            item(
                tr!("menu-show-all-spaces"),
                Command::ToggleAllSpaces { space: space() },
            ),
            MenuLine::Separator,
            item(
                tr!("menu-edit-profile"),
                Command::EditProfile { space: space() },
            ),
            MenuLine::Separator,
            item(
                tr!("menu-delete-profile"),
                Command::DeleteProfile { space: space() },
            ),
        ]))
    }

    fn finish_strip_item(&self, item: &Item, is_current: bool, layout: DotLayout, label: &str) {
        item.dot.button.setAccessibilitySelected(is_current);
        item.dot.set_look((is_current, layout.large));
        self.show_strip_mark(item, label);
    }

    /// The dot's mark and the name VoiceOver reads, which includes it.
    fn show_strip_mark(&self, item: &Item, label: &str) {
        let dot = self.entry_mark(&item.entry);
        item.dot.set_mark(dot);
        let description = dot_description(label, dot);
        if *item.description.borrow() == description {
            return;
        }
        item.dot
            .button
            .setToolTip(Some(&NSString::from_str(&description)));
        item.dot
            .button
            .setAccessibilityLabel(Some(&NSString::from_str(&description)));
        item.description.replace(description);
    }

    /// The mark of a space's dot, or the strongest of a profile's spaces.
    pub(super) fn entry_mark(&self, entry: &StripEntry) -> Dot {
        match entry {
            StripEntry::Space(space) => self.space_mark(space),
            StripEntry::Profile(profile) => space::spaces_of(profile)
                .iter()
                .map(|s| self.space_mark(&s.id))
                .fold(Dot::Hidden, stronger),
            StripEntry::Separator => Dot::Hidden,
        }
    }

    /// Needing attention (a terminal, or an agent waiting for confirmation), else working (the
    /// space's terminals or any of its tabs), else unread site notifications.
    pub(super) fn space_mark(&self, space: &SpaceId) -> Dot {
        let tabs = self.ivars().tabs.borrow();
        let in_space = || tabs.iter().filter(|t| t.scope.space() == Some(space));
        if crate::agent::awaits_approval(space) || self.terminals_need_attention(space) {
            Dot::Attention
        } else if self.terminals_working(space) || in_space().any(tab_activity::tab_busy) {
            Dot::Busy
        } else if UNREAD.with(|unread| unread.borrow().contains(space)) {
            Dot::Unread
        } else {
            Dot::Hidden
        }
    }

    /// Key in the frontmost app.
    fn is_watched(&self) -> bool {
        NSApplication::sharedApplication(self.mtm()).isActive()
            && self.window().is_some_and(NSWindow::isKeyWindow)
    }

    /// Clears the current space's unread mark once this window is watched.
    pub(crate) fn note_space_seen(&self) {
        if !self.is_watched() {
            return;
        }
        let Some(space) = self.current_space() else {
            return;
        };
        if UNREAD.with(|unread| unread.borrow_mut().remove(&space)) {
            refresh_all_space_marks();
        }
    }

    /// A site notification came from `tab`: its space is marked unread unless a watched window
    /// shows it.
    pub(crate) fn site_notification_posted(&self, tab: TabId) {
        let space = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == tab)
            .and_then(|t| t.scope.space().cloned());
        let Some(space) = space else {
            return;
        };
        let watched = all_controllers()
            .iter()
            .any(|c| c.is_watched() && c.current_space().as_ref() == Some(&space));
        if !watched && UNREAD.with(|unread| unread.borrow_mut().insert(space)) {
            refresh_all_space_marks();
        }
    }

    /// Updates the dots' marks and the names that include them.
    pub(crate) fn refresh_space_strip_marks(&self) {
        self.refresh_space_header_marks();
        if self.refresh_swift_space_strip() {
            return;
        }
        let Some(strip) = self.ivars().space_strip.get() else {
            return;
        };
        let spaces = space::all();
        for item in strip.items.borrow().iter() {
            match &item.entry {
                StripEntry::Space(id) => {
                    if let Some(space) = spaces.iter().find(|s| s.id == *id) {
                        self.show_strip_mark(item, &space::space_label(space));
                    }
                }
                StripEntry::Profile(profile) => {
                    self.show_strip_mark(item, &profile_label(profile, &spaces));
                }
                StripEntry::Separator => {}
            }
        }
    }

    fn new_space_button(&self) -> Retained<IconButton> {
        let label = tr!("menu-new-space");
        let add = IconButton::new(self.mtm(), &label, self, sel!(performCommand:));
        set_control_command(&add, self, &Command::NewSpace { space: None });
        add.setImage(crate::ui::symbol_image("plus", &label).as_deref());
        add
    }

    /// The menu of the row's empty part and of New Space.
    pub(super) fn space_strip_menu(&self) -> Retained<NSMenu> {
        self.menu_from_lines(&[
            MenuLine::Command {
                title: tr!("menu-new-space"),
                command: Command::NewSpace { space: None },
            },
            MenuLine::Command {
                title: tr!("menu-show-all-spaces"),
                command: Command::ToggleAllSpaces { space: None },
            },
        ])
    }

    fn reveal_current_in_strip(&self, strip: &SpaceStrip) {
        let Some(current) = self.current_space() else {
            return;
        };
        let items = strip.items.borrow();
        let Some(item) = items.iter().find(|i| entry_has(&i.entry, &current)) else {
            return;
        };
        if let Some(document) = strip.scroll.documentView() {
            document.layoutSubtreeIfNeeded();
        }
        item.dot
            .button
            .scrollRectToVisible(item.dot.button.bounds());
    }

    /// The dot at `position` was clicked: its space becomes current, or for a profile's dot the
    /// current space if it is in the profile, else the profile's last used space. In the
    /// all-spaces view the list then scrolls to that space's header.
    pub(crate) fn space_strip_pressed(&self, position: usize) {
        let entry = self
            .ivars()
            .space_strip
            .get()
            .and_then(|strip| strip.items.borrow().get(position).map(|i| i.entry.clone()));
        if let Some(entry) = entry {
            self.strip_entry_pressed(entry);
        }
    }

    /// A dot was clicked: see [`Self::space_strip_pressed`].
    pub(super) fn strip_entry_pressed(&self, entry: StripEntry) {
        let current = self.current_space();
        let target = match entry {
            StripEntry::Space(space) => Some(space),
            StripEntry::Profile(profile) => current
                .filter(|c| space::profile_of(c).as_ref() == Some(&profile))
                .or_else(|| {
                    let recent = self.ivars().tabs.borrow().layout().recent_spaces();
                    space::space_in_profile(&profile, &recent)
                }),
            StripEntry::Separator => None,
        };
        let Some(target) = target else {
            return;
        };
        self.switch_space_with_slide(&target);
        if !self.shows_all_spaces() {
            return;
        }
        if self.sidebar_in_swift() {
            self.update_swift_sidebar(&crate::swift_ui::contract::SidebarUpdate::RevealSpace {
                space: target.as_str().to_owned(),
            });
            return;
        }
        let headers = self.ivars().space_headers.borrow();
        if let Some(header) = headers.iter().find(|h| h.id == target) {
            if let Some(document) = self.ivars().tab_list_document.get() {
                document.layoutSubtreeIfNeeded();
            }
            header.view.scrollRectToVisible(header.view.bounds());
        }
    }
}

/// The tooltip and VoiceOver name of a dot labeled `label`, which names its mark.
pub(super) fn dot_description(label: &str, dot: Dot) -> String {
    let mark = match dot {
        Dot::Hidden => "none",
        Dot::Busy => "busy",
        Dot::Attention => "attention",
        Dot::Unread => "unread",
    };
    tr!("spaces-strip-item", name = label, mark = mark)
}

/// The look of the dot for `entry`; `None` for a separator or an entry no longer there.
fn dot_look(
    entry: &StripEntry,
    spaces: &[Space],
    position: usize,
    current: bool,
    layout: DotLayout,
) -> Option<DotLook> {
    let label = match entry {
        StripEntry::Space(id) => space::space_label(spaces.iter().find(|s| s.id == *id)?),
        StripEntry::Profile(profile) => {
            spaces.iter().find(|s| s.profile == *profile)?;
            profile_label(profile, spaces)
        }
        StripEntry::Separator => return None,
    };
    Some(DotLook {
        position,
        current,
        cell: layout.cell.to_bits(),
        large: layout.large,
        label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_keep_their_size_while_they_fit_then_shrink_then_scroll() {
        assert_eq!(
            dot_layout(190.0, 4, 0),
            DotLayout {
                cell: 47.0,
                large: true
            }
        );
        assert_eq!(
            dot_layout(190.0, 7, 0),
            DotLayout {
                cell: 27.0,
                large: false
            }
        );
        // Profile gaps take room first.
        assert_eq!(dot_layout(190.0, 5, 1).cell, 36.0);
        assert_eq!(
            dot_layout(190.0, 15, 0),
            DotLayout {
                cell: SMALL_MIN_CELL,
                large: false
            }
        );
        assert!(!dot_layout(0.0, 3, 0).large);
    }

    #[test]
    fn a_single_dot_is_not_shown() {
        let one = vec![StripEntry::Profile(ProfileId::new("p"))];
        assert_eq!(shown_entries(one), Vec::<StripEntry>::new());
        let two = vec![
            StripEntry::Space(SpaceId::new("a")),
            StripEntry::Separator,
            StripEntry::Space(SpaceId::new("b")),
        ];
        assert_eq!(shown_entries(two.clone()), two);
    }

    #[test]
    fn the_strongest_mark_wins() {
        let marks = [Dot::Unread, Dot::Busy, Dot::Hidden];
        assert!(marks.into_iter().fold(Dot::Hidden, stronger) == Dot::Busy);
        assert!(stronger(Dot::Attention, Dot::Busy) == Dot::Attention);
    }
}
