// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The row of space icons at the bottom of the sidebar: every space of every profile, grouped by
//! profile, and after it a button for a new space fixed at the sidebar's edge. Clicking an icon
//! makes its space current; the row scrolls sideways when it does not fit and keeps the current
//! space in view. Its context menus switch between the one-space and all-spaces views.

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSBox, NSBoxType, NSButton, NSColor, NSLayoutConstraint,
    NSLayoutConstraintOrientation, NSMenu, NSMenuItem, NSScrollView, NSStackView, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow,
};
use objc2_foundation::{NSSize, NSString};

use std::cell::RefCell;
use std::collections::HashSet;

use super::tab_activity::{self, Dot};
use super::{TabId, WindowController, all_controllers};
use crate::cocoa::{TargetAction, menu_item};
use crate::space::{self, ColorStyle, Space, SpaceId};
use crate::ui::{self, secondary_symbol_button, symbol_image};

const SPACE_STRIP_HEIGHT: f64 = 30.0;
const ITEM_SIZE: f64 = 28.0;
const ITEM_CORNER_RADIUS: f64 = 7.0;
const ITEM_SPACING: f64 = 2.0;
const SEPARATOR_HEIGHT: f64 = 16.0;
/// Space between the row and New Space after it.
const NEW_SPACE_GAP: f64 = 4.0;
/// From the sidebar's trailing edge to New Space's center, which lines it up with the headers' "+".
const NEW_SPACE_CENTER_INSET: f64 = 24.0;
/// Fill behind the current space's icon (light and dark).
const CURRENT_FILL_ALPHA: f64 = 0.10;
const CURRENT_DARK_FILL_ALPHA: f64 = 0.18;

thread_local! {
    /// Spaces with site notifications posted while no watched window showed them; not saved.
    static UNREAD: RefCell<HashSet<SpaceId>> = RefCell::new(HashSet::new());
}

pub(crate) fn refresh_all_space_marks() {
    for controller in all_controllers() {
        controller.refresh_space_strip_marks();
    }
}

struct Item {
    space: SpaceId,
    background: Retained<NSBox>,
    button: Retained<NSButton>,
    dot: Retained<NSBox>,
    /// The tooltip last set, which names the mark.
    description: RefCell<String>,
}

pub(crate) struct SpaceStrip {
    scroll: Retained<NSScrollView>,
    stack: Retained<NSStackView>,
    /// New Space, outside the row; hidden in the narrow sidebar.
    add: Retained<NSButton>,
    /// Ends the row before `add`; active while that shows.
    beside_add: Retained<NSLayoutConstraint>,
    items: std::cell::RefCell<Vec<Item>>,
    /// Space IDs, with `None` between profiles, of the items shown.
    arranged: std::cell::RefCell<Vec<Option<SpaceId>>>,
    /// The space last scrolled into view, and the row's width then.
    revealed: std::cell::RefCell<(Option<SpaceId>, f64)>,
}

/// The items for `spaces`: their IDs in order, `None` where the profile changes.
fn arrangement(spaces: &[Space]) -> Vec<Option<SpaceId>> {
    let mut arranged = Vec::new();
    for (index, space) in spaces.iter().enumerate() {
        if index > 0 && spaces[index - 1].profile != space.profile {
            arranged.push(None);
        }
        arranged.push(Some(space.id.clone()));
    }
    arranged
}

impl WindowController {
    /// Built once per window in `sidebar`, its bottom `gap` above `below`.
    pub(crate) fn add_space_strip(
        &self,
        sidebar: &NSView,
        below: &NSView,
        gap: f64,
    ) -> Retained<NSScrollView> {
        let mtm = self.mtm();
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(ITEM_SPACING);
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
        let label = tr!("spaces-new-space");
        let add = secondary_symbol_button(mtm, "plus", &label, self, sel!(newSpace:));
        add.setToolTip(Some(&NSString::from_str(&label)));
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
            add.widthAnchor().constraintEqualToConstant(ITEM_SIZE),
            add.heightAnchor().constraintEqualToConstant(ITEM_SIZE),
            add.centerYAnchor()
                .constraintEqualToAnchor(&scroll.centerYAnchor()),
            add.centerXAnchor().constraintEqualToAnchor_constant(
                &sidebar.trailingAnchor(),
                -NEW_SPACE_CENTER_INSET,
            ),
        ] {
            constraint.setActive(true);
        }
        let _ = self.ivars().space_strip.set(SpaceStrip {
            scroll: scroll.clone(),
            stack,
            add,
            beside_add,
            items: std::cell::RefCell::default(),
            arranged: std::cell::RefCell::default(),
            revealed: std::cell::RefCell::default(),
        });
        scroll
    }

    fn make_space_strip_item(&self, space: &SpaceId) -> Item {
        let mtm = self.mtm();
        let background = NSBox::new(mtm);
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(ITEM_CORNER_RADIUS);
        background.setContentViewMargins(NSSize::new(0.0, 0.0));
        background.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = background.contentView().expect("NSBox has a content view");
        let button =
            secondary_symbol_button(mtm, "square.stack", "", self, sel!(spaceStripPressed:));
        content.addSubview(&button);
        let dot = tab_activity::make_corner_dot(&content, &content);
        for constraint in [
            background
                .widthAnchor()
                .constraintEqualToConstant(ITEM_SIZE),
            background
                .heightAnchor()
                .constraintEqualToConstant(ITEM_SIZE),
            button
                .leadingAnchor()
                .constraintEqualToAnchor(&content.leadingAnchor()),
            button
                .trailingAnchor()
                .constraintEqualToAnchor(&content.trailingAnchor()),
            button
                .topAnchor()
                .constraintEqualToAnchor(&content.topAnchor()),
            button
                .bottomAnchor()
                .constraintEqualToAnchor(&content.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        background.setContentCompressionResistancePriority_forOrientation(
            1000.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        Item {
            space: space.clone(),
            background,
            button,
            dot,
            description: RefCell::default(),
        }
    }

    /// Rebuilds the row when spaces change and updates each icon's state.
    pub(crate) fn refresh_space_strip(&self) {
        self.note_space_seen();
        let Some(strip) = self.ivars().space_strip.get() else {
            return;
        };
        let spaces = space::all();
        let arranged = arrangement(&spaces);
        if *strip.arranged.borrow() != arranged {
            self.arrange_space_strip(strip, &arranged);
        }
        // The narrow sidebar has room for the current space's icon only.
        let shows_add = !self.is_private() && !self.ivars().sidebar_compact.get();
        strip.add.setHidden(!shows_add);
        strip.beside_add.setActive(shows_add);
        let current = self.current_space();
        let tags = spaces.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        for item in strip.items.borrow().iter() {
            let Some(space) = spaces.iter().find(|s| s.id == item.space) else {
                continue;
            };
            let is_current = current.as_ref() == Some(&space.id);
            let index = tags.iter().position(|id| *id == space.id).unwrap_or(0);
            self.refresh_strip_item(item, space, index, is_current);
        }
        // Only when the current space or the row's width changes, so it does not undo scrolling.
        let width = strip.scroll.frame().size.width;
        let revealed = (current, width);
        if width > 0.0 && *strip.revealed.borrow() != revealed {
            strip.revealed.replace(revealed);
            self.reveal_current_in_strip(strip);
        }
    }

    fn arrange_space_strip(&self, strip: &SpaceStrip, arranged: &[Option<SpaceId>]) {
        let mtm = self.mtm();
        for view in strip.stack.arrangedSubviews() {
            strip.stack.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let mut old: Vec<Item> = strip.items.borrow_mut().drain(..).collect();
        let mut items = Vec::new();
        for entry in arranged {
            if let Some(space) = entry {
                let item = match old.iter().position(|i| i.space == *space) {
                    Some(index) => old.remove(index),
                    None => self.make_space_strip_item(space),
                };
                strip.stack.addArrangedSubview(&item.background);
                items.push(item);
            } else {
                let separator = NSBox::new(mtm);
                separator.setBoxType(NSBoxType::Separator);
                separator.setTranslatesAutoresizingMaskIntoConstraints(false);
                separator
                    .heightAnchor()
                    .constraintEqualToConstant(SEPARATOR_HEIGHT)
                    .setActive(true);
                strip.stack.addArrangedSubview(&separator);
            }
        }
        strip.items.replace(items);
        strip.arranged.replace(arranged.to_vec());
        strip.revealed.replace((None, 0.0));
    }

    fn refresh_strip_item(&self, item: &Item, space: &Space, index: usize, is_current: bool) {
        let label = space::space_label(space);
        item.button.setImage(
            symbol_image(&space.symbol, &label)
                .or_else(|| symbol_image("square.stack", &label))
                .as_deref(),
        );
        item.button.setContentTintColor(Some(&space.color.color()));
        item.button
            .setTag(isize::try_from(index).unwrap_or(isize::MAX));
        item.button.setAccessibilitySelected(is_current);
        let menu = self.space_context_menu(index);
        menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
        menu.addItem(&self.show_all_spaces_item());
        // SAFETY: The button retains the menu; item targets reference the controller weakly.
        unsafe {
            item.button.setMenu(Some(&menu));
        }
        let fill = if is_current {
            ui::label_fill_color(CURRENT_FILL_ALPHA, CURRENT_DARK_FILL_ALPHA)
        } else {
            NSColor::clearColor()
        };
        item.background.setFillColor(&fill);
        self.show_strip_mark(item, &label);
    }

    /// The icon's dot and the name VoiceOver reads, which includes the mark.
    fn show_strip_mark(&self, item: &Item, label: &str) {
        let dot = self.space_mark(&item.space);
        let mark = match dot {
            Dot::Hidden => "none",
            Dot::Busy => "busy",
            Dot::Attention => "attention",
            Dot::Unread => "unread",
        };
        let description = tr!("spaces-strip-item", name = label, mark = mark);
        if *item.description.borrow() == description {
            return;
        }
        item.button
            .setToolTip(Some(&NSString::from_str(&description)));
        item.button
            .setAccessibilityLabel(Some(&NSString::from_str(&description)));
        tab_activity::show_dot(&item.dot, dot);
        item.description.replace(description);
    }

    /// Needing attention (a terminal, or an agent waiting for confirmation), else working (the
    /// space's terminals or any of its tabs), else unread site notifications.
    fn space_mark(&self, space: &SpaceId) -> Dot {
        let tabs = self.ivars().tabs.borrow();
        let in_space = || tabs.iter().filter(|t| t.scope.space() == Some(space));
        if crate::agent::awaits_approval(space)
            || self.space_terminals_need_attention(space)
            || (super::settings::terminal_enabled()
                && in_space().any(|t| t.terminal.as_ref().is_some_and(|v| v.needs_attention())))
        {
            Dot::Attention
        } else if self.space_terminals_working(space) || in_space().any(tab_activity::tab_busy) {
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

    /// Updates the icons' marks and the names that include them.
    pub(crate) fn refresh_space_strip_marks(&self) {
        let Some(strip) = self.ivars().space_strip.get() else {
            return;
        };
        let spaces = space::all();
        for item in strip.items.borrow().iter() {
            if let Some(space) = spaces.iter().find(|s| s.id == item.space) {
                self.show_strip_mark(item, &space::space_label(space));
            }
        }
    }

    /// Checked in the all-spaces view by `validate_space_item`, like View > Show All Spaces.
    fn show_all_spaces_item(&self) -> Retained<NSMenuItem> {
        let item = menu_item(self.mtm(), &tr!("menu-show-all-spaces"), None, "");
        item.set_target_action(self, sel!(toggleSidebarMode:));
        item
    }

    /// The menu of the row's empty part and of New Space.
    fn space_strip_menu(&self) -> Retained<NSMenu> {
        let menu = NSMenu::new(self.mtm());
        let new_space = menu_item(self.mtm(), &tr!("spaces-new-space"), None, "");
        new_space.set_target_action(self, sel!(newSpace:));
        menu.addItem(&new_space);
        menu.addItem(&self.show_all_spaces_item());
        menu
    }

    fn reveal_current_in_strip(&self, strip: &SpaceStrip) {
        let current = self.current_space();
        let items = strip.items.borrow();
        let Some(item) = items.iter().find(|i| Some(&i.space) == current.as_ref()) else {
            return;
        };
        if let Some(document) = strip.scroll.documentView() {
            document.layoutSubtreeIfNeeded();
        }
        item.background
            .scrollRectToVisible(item.background.bounds());
    }

    /// An icon was clicked: its space becomes current, and in the all-spaces view the list
    /// scrolls to its header.
    pub(crate) fn space_strip_pressed(&self, index: usize) {
        let Some(target) = space::all().into_iter().nth(index) else {
            return;
        };
        self.switch_space_with_slide(&target.id);
        if !self.shows_all_spaces() {
            return;
        }
        let headers = self.ivars().space_headers.borrow();
        if let Some(header) = headers.iter().find(|h| h.id == target.id) {
            if let Some(document) = self.ivars().tab_list_document.get() {
                document.layoutSubtreeIfNeeded();
            }
            header.view.scrollRectToVisible(header.view.bounds());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{ProfileId, SpaceColor};

    fn space(id: &str, profile: &str) -> Space {
        Space {
            id: SpaceId::new(id),
            profile: ProfileId::new(profile),
            name: id.into(),
            key: id.into(),
            symbol: "person".into(),
            color: SpaceColor::Blue,
        }
    }

    #[test]
    fn profiles_are_separated() {
        let spaces = [space("a", "p"), space("b", "p"), space("c", "q")];
        let id = |s: &str| Some(SpaceId::new(s));
        assert_eq!(arrangement(&spaces), [id("a"), id("b"), None, id("c")]);
        assert_eq!(arrangement(&[]), Vec::<Option<SpaceId>>::new());
    }
}
