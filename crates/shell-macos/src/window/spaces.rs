// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Space headers in the sidebar, and creating, editing and deleting spaces.

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::ProtocolObject;
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAlert, NSAlertFirstButtonReturn, NSAlertStyle,
    NSBox, NSBoxType, NSButton, NSColor, NSControl, NSEvent, NSFont, NSFontWeightSemibold,
    NSImageSymbolConfiguration, NSImageView, NSLayoutConstraintOrientation, NSLineBreakMode,
    NSMenu, NSModalResponse, NSPopUpButton, NSResponder, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{NSDate, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::WKWebsiteDataStore;

use crate::cocoa::{TargetAction, menu_item};
use crate::space::{self, SYMBOLS, Space, SpaceColor};
use crate::ui::{is_same_object, secondary_symbol_button, symbol_image};
use crate::window::sidebar::{FAVICON_SIZE, TabRow};
use crate::window::{Tab, tab_groups};
use crate::window::{TabId, WindowController, all_controllers, controller_for_view};
use crate::{library, webkit};

/// Height of a space header.
pub(crate) const SPACE_HEADER_HEIGHT: f64 = 28.0;

/// Space above each header except the first.
const SPACE_HEADER_TOP_GAP: f64 = 6.0;

/// Width of input fields in the create/edit sheet.
const EDITOR_FIELD_WIDTH: f64 = 220.0;

/// Width of field labels in the create/edit sheet.
const EDITOR_LABEL_WIDTH: f64 = 70.0;

/// Row height in the create/edit sheet.
const EDITOR_ROW_HEIGHT: f64 = 30.0;

/// Identifier of the name field in the create/edit sheet.
const EDITOR_NAME_IDENTIFIER: &str = "noctis.space-editor.name";

thread_local! {
    /// Confirm button of the open create/edit sheet, enabled only while the name is not blank.
    static EDITOR_CONFIRM: RefCell<Option<Weak<NSButton>>> = const { RefCell::new(None) };
}

/// Called on text changes in controls of a window's sheets; updates the create/edit sheet's
/// confirm button when `control` is its name field.
pub(super) fn editor_text_changed(control: &NSControl) {
    if control
        .identifier()
        .is_none_or(|id| id.to_string() != EDITOR_NAME_IDENTIFIER)
    {
        return;
    }
    let blank = control.stringValue().to_string().trim().is_empty();
    EDITOR_CONFIRM.with_borrow(|confirm| {
        if let Some(button) = confirm.as_ref().and_then(Weak::load) {
            button.setEnabled(!blank);
        }
    });
}

define_class!(
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSpaceHeaderView"]
    pub(crate) struct SpaceHeaderView;

    impl SpaceHeaderView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls the superclass hitTest: with the same argument; it returns a view or nil.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            // Everything except the + button (icon, name) is handled by the header.
            hit.map(|hit| {
                if hit.isKindOfClass(NSButton::class()) {
                    hit
                } else {
                    Retained::into_super(Retained::into_super(self.retain()))
                }
            })
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.toggle_space_header(self);
            }
        }

        // mouseUp: is not delivered unless mouseDown: is handled.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        /// Accessibility press (e.g. VoiceOver) toggles collapse like a click.
        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            controller_for_view(self).is_some_and(|app| app.toggle_space_header(self))
        }
    }
);

pub(crate) struct SpaceHeader {
    pub(crate) id: String,
    pub(crate) view: Retained<SpaceHeaderView>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    chevron: Retained<NSImageView>,
    add: Retained<NSButton>,
    /// Blinking yellow dot shown while the space's terminal is running.
    busy: Retained<NSBox>,
}

pub(crate) struct AddSpaceRow {
    view: Retained<NSView>,
    title: Retained<NSButton>,
}

impl WindowController {
    fn make_space_header(&self, id: &str) -> SpaceHeader {
        let mtm = self.mtm();
        // SAFETY: SpaceHeaderView is an NSBox subclass that is usable after init.
        let view: Retained<SpaceHeaderView> =
            unsafe { msg_send![SpaceHeaderView::alloc(mtm), init] };
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);

        let icon = NSImageView::new(mtm);
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::new(), mtm);
        // SAFETY: Reads a constant defined by AppKit.
        let weight = unsafe { NSFontWeightSemibold };
        title.setFont(Some(&NSFont::systemFontOfSize_weight(
            NSFont::smallSystemFontSize(),
            weight,
        )));
        title.setTextColor(Some(&NSColor::secondaryLabelColor()));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        let chevron = NSImageView::new(mtm);
        chevron.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
        chevron.setTranslatesAutoresizingMaskIntoConstraints(false);
        let add = secondary_symbol_button(
            mtm,
            "plus",
            &tr!("spaces-new-tab-in-space"),
            self,
            sel!(newTabInSpace:),
        );

        // VoiceOver treats the whole header as one button (its label is set in refresh).
        view.setAccessibilityElement(true);
        // SAFETY: Reads a constant defined by AppKit.
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
        icon.setAccessibilityElement(false);
        title.setAccessibilityElement(false);
        chevron.setAccessibilityElement(false);

        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&icon);
        content.addSubview(&title);
        content.addSubview(&chevron);
        content.addSubview(&add);
        let busy = super::tab_activity::make_header_busy_dot(&content, &chevron);
        let constraints = [
            view.heightAnchor()
                .constraintEqualToConstant(SPACE_HEADER_HEIGHT),
            // Same position as tab row favicons, so it stays centered in the narrow sidebar.
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 10.0),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), 8.0),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            title
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&busy.leadingAnchor(), -4.0),
            chevron
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            chevron
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&add.leadingAnchor(), -6.0),
            add.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            add.widthAnchor().constraintEqualToConstant(16.0),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        // In the narrow sidebar the name, chevron and + overflow to the right and are clipped.
        let add_trailing = add
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -8.0);
        add_trailing.setPriority(500.0);
        add_trailing.setActive(true);
        SpaceHeader {
            id: id.to_owned(),
            view,
            icon,
            title,
            chevron,
            add,
            busy,
        }
    }

    fn space_dot(&self, space_id: &str) -> super::tab_activity::Dot {
        if self.space_terminals_working(space_id) {
            super::tab_activity::Dot::Busy
        } else if self.space_terminals_need_attention(space_id) {
            super::tab_activity::Dot::Attention
        } else {
            super::tab_activity::Dot::Hidden
        }
    }

    pub(crate) fn refresh_space_busy_dots(&self) {
        for header in self.ivars().space_headers.borrow().iter() {
            super::tab_activity::show_dot(&header.busy, self.space_dot(&header.id));
        }
    }

    fn refresh_space_header(&self, header: &SpaceHeader, space: &Space, index: usize) {
        let collapsed = self.ivars().collapsed_spaces.borrow().contains(&space.id);
        let name = NSString::from_str(&space.name);
        header.title.setStringValue(&name);
        header.icon.setImage(
            symbol_image(&space.symbol, &space.name)
                .or_else(|| symbol_image("square.stack", &space.name))
                .as_deref(),
        );
        header.icon.setContentTintColor(Some(&space.color.color()));
        super::tab_activity::show_dot(&header.busy, self.space_dot(&space.id));
        let (symbol, state) = if collapsed {
            ("chevron.right", tr!("spaces-collapsed"))
        } else {
            ("chevron.down", tr!("spaces-expanded"))
        };
        header
            .chevron
            .setImage(symbol_image(symbol, &state).as_deref());
        // The + button and context menu receive the space's index via tag.
        let tag = isize::try_from(index).unwrap_or(isize::MAX);
        header.add.setTag(tag);
        header.add.setToolTip(Some(&NSString::from_str(&tr!(
            "spaces-new-tab-in-named-space",
            name = space.name.as_str()
        ))));
        header.view.setToolTip(Some(&name));
        header
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&tr!(
                "spaces-header-accessibility",
                name = space.name.as_str(),
                state = state
            ))));
        // SAFETY: The header retains the menu; item targets reference the controller weakly.
        unsafe {
            header.view.setMenu(Some(&self.space_context_menu(index)));
        };
    }

    /// Menu for empty space in the tab list. Rows and headers have their own menus.
    pub(crate) fn tab_list_context_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let mut items = vec![(tr!("sidebar-new-tab"), sel!(newTab:))];
        if !self.is_private() {
            items.push((tr!("sidebar-folder-new"), sel!(newFolderInCurrentSpace:)));
            items.push((tr!("spaces-new-space"), sel!(newSpace:)));
        }
        for (title, action) in items {
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, action);
            menu.addItem(&item);
        }
        menu
    }

    fn space_context_menu(&self, index: usize) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let tag = isize::try_from(index).unwrap_or(isize::MAX);
        for (title, action) in [
            (tr!("spaces-new-tab"), sel!(newTabInSpace:)),
            (tr!("spaces-edit-menu"), sel!(editSpace:)),
            (tr!("spaces-delete-menu"), sel!(deleteSpace:)),
            (tr!("spaces-new-space"), sel!(newSpace:)),
        ] {
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, action);
            item.setTag(tag);
            menu.addItem(&item);
        }
        if let Some(space) = space::all().into_iter().nth(index) {
            let recipes = NSMenu::new(mtm);
            super::recipes::fill_recipe_menu(&recipes, Some(&space.id), mtm);
            for item in recipes.itemArray() {
                if let Some(action) = item.action() {
                    item.set_target_action(self, action);
                }
            }
            let item = menu_item(mtm, &tr!("spaces-run-recipe"), None, "");
            item.setSubmenu(Some(&recipes));
            menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
            menu.addItem(&item);
        }
        menu
    }

    pub(crate) fn toggle_space_header(&self, view: &SpaceHeaderView) -> bool {
        let id = self
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| h.id.clone());
        let Some(id) = id else {
            return false;
        };
        {
            let mut collapsed = self.ivars().collapsed_spaces.borrow_mut();
            if !collapsed.remove(&id) {
                collapsed.insert(id);
            }
        }
        self.refresh_tab_list();
        crate::app::save_all_sessions();
        true
    }

    /// Rebuilds the sidebar as space headers followed by their tab rows; rows follow `tabs`, already ordered by space.
    pub(crate) fn arrange_tab_list(&self, tab_list: &NSStackView) {
        let ivars = self.ivars();
        let tabs = ivars.tabs.borrow();
        let rows = ivars.tab_rows.borrow();
        let mut order: Vec<Retained<NSView>> = Vec::new();
        let mut keep_folders = Vec::new();
        let mut keep_stacks = Vec::new();
        self.begin_site_stacks();
        let mut split_shown = false;
        let text_alpha = if ivars.sidebar_compact.get() {
            0.0
        } else {
            1.0
        };
        if self.is_private() {
            for row in rows.iter() {
                row.background.setHidden(false);
                order.push(Retained::into_super(Retained::into_super(
                    row.background.clone(),
                )));
            }
        } else {
            let spaces = space::all();
            self.sync_space_headers(&spaces);
            let headers = ivars.space_headers.borrow();
            let collapsed = ivars.collapsed_spaces.borrow();
            for (index, (space, header)) in spaces.iter().zip(headers.iter()).enumerate() {
                self.refresh_space_header(header, space, index);
                order.push(Retained::into_super(Retained::into_super(
                    header.view.clone(),
                )));
                let hidden = collapsed.contains(&space.id);
                let folders = tab_groups::folders(Some(&space.id));
                let in_space = split_ordered(&tabs, &rows, &space.id, ivars.split.get());
                let in_folder =
                    |tab: &Tab, id: &str| !tab.pinned && tab.folder.as_deref() == Some(id);
                let loose =
                    |tab: &Tab| !tab.pinned && !folders.iter().any(|f| in_folder(tab, &f.id));
                for (tab, row) in in_space.iter().filter(|(tab, _)| tab.pinned) {
                    self.push_tab_row(&mut order, (tab, row), hidden, &mut split_shown);
                }
                for folder in &folders {
                    let header = self.folder_header(tab_list, &space.id, folder, text_alpha);
                    header.setHidden(hidden);
                    order.push(Retained::into_super(Retained::into_super(header)));
                    for (tab, row) in in_space
                        .iter()
                        .filter(|(tab, _)| in_folder(tab, &folder.id))
                    {
                        self.push_tab_row(
                            &mut order,
                            (tab, row),
                            hidden || folder.collapsed,
                            &mut split_shown,
                        );
                    }
                    keep_folders.push((space.id.clone(), folder.id.clone()));
                }
                let loose_rows: Vec<(&Tab, &TabRow)> = in_space
                    .iter()
                    .filter(|(tab, _)| loose(tab))
                    .copied()
                    .collect();
                self.push_loose_rows(
                    tab_list,
                    &mut order,
                    &space.id,
                    &loose_rows,
                    hidden,
                    &mut split_shown,
                    text_alpha,
                    &mut keep_stacks,
                );
            }
        }
        self.prune_folder_headers(&keep_folders);
        self.prune_stack_headers(&keep_stacks);
        self.refresh_split_group(split_shown);
        if !self.is_private() {
            order.push(self.add_space_row().view.clone());
        }
        let current = tab_list.arrangedSubviews();
        let same = current.len() == order.len()
            && current
                .iter()
                .zip(order.iter())
                .all(|(a, b)| is_same_object(&*a, &**b));
        if !same {
            for view in &current {
                tab_list.removeArrangedSubview(&view);
            }
            for view in &order {
                tab_list.addArrangedSubview(view);
            }
        }
        if !self.is_private() {
            self.space_header_gaps(tab_list, &order);
        }
    }

    fn space_header_gaps(&self, tab_list: &NSStackView, order: &[Retained<NSView>]) {
        for (index, header) in self.ivars().space_headers.borrow().iter().enumerate() {
            let position = order
                .iter()
                .position(|v| is_same_object(&**v, &*header.view));
            if let Some(previous) = position
                .and_then(|p| p.checked_sub(1))
                .and_then(|p| order.get(p))
            {
                let gap = if index == 0 {
                    2.0
                } else {
                    SPACE_HEADER_TOP_GAP + 2.0
                };
                tab_list.setCustomSpacing_afterView(gap, previous);
            }
        }
    }

    fn add_space_row(&self) -> &AddSpaceRow {
        self.ivars().add_space_row.get_or_init(|| {
            let mtm = self.mtm();
            let view = NSView::new(mtm);
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
            let label = tr!("spaces-add");
            let icon = secondary_symbol_button(mtm, "plus", &label, self, sel!(newSpace:));
            icon.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
            icon.setToolTip(Some(&NSString::from_str(&label)));
            let title = crate::cocoa::button(mtm, &label, self, sel!(newSpace:));
            title.setBordered(false);
            title.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
            title.setFont(Some(&NSFont::systemFontOfSize(
                NSFont::smallSystemFontSize(),
            )));
            title.setTranslatesAutoresizingMaskIntoConstraints(false);
            // The + and the text do the same thing; expose only the text button to VoiceOver.
            icon.setAccessibilityElement(false);
            view.addSubview(&icon);
            view.addSubview(&title);
            let constraints = [
                view.heightAnchor()
                    .constraintEqualToConstant(SPACE_HEADER_HEIGHT),
                icon.leadingAnchor()
                    .constraintEqualToAnchor_constant(&view.leadingAnchor(), 10.0),
                icon.centerYAnchor()
                    .constraintEqualToAnchor(&view.centerYAnchor()),
                icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
                title
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&icon.trailingAnchor(), 8.0),
                title
                    .centerYAnchor()
                    .constraintEqualToAnchor(&view.centerYAnchor()),
                title
                    .trailingAnchor()
                    .constraintLessThanOrEqualToAnchor(&view.trailingAnchor()),
            ];
            for constraint in constraints {
                constraint.setActive(true);
            }
            AddSpaceRow { view, title }
        })
    }

    fn sync_space_headers(&self, spaces: &[Space]) {
        let mut headers = self.ivars().space_headers.borrow_mut();
        let mut old: Vec<SpaceHeader> = headers.drain(..).collect();
        for space in spaces {
            let header = match old.iter().position(|h| h.id == space.id) {
                Some(index) => old.remove(index),
                None => self.make_space_header(&space.id),
            };
            headers.push(header);
        }
        for header in old {
            header.view.removeFromSuperview();
        }
    }

    pub(crate) fn set_space_header_text_alpha(&self, alpha: f64) {
        if let Some(row) = self.ivars().add_space_row.get() {
            // Only the + remains in the narrow sidebar (the hidden text button is not clickable).
            row.title.setAlphaValue(alpha);
            row.title.setHidden(alpha == 0.0);
        }
        for header in self.ivars().space_headers.borrow().iter() {
            header.title.setAlphaValue(alpha);
            header.chevron.setAlphaValue(alpha);
            header.add.setAlphaValue(alpha);
        }
    }

    pub(crate) fn space_for_tag(&self, tag: Option<isize>) -> Option<Space> {
        match tag.and_then(|tag| usize::try_from(tag).ok()) {
            Some(index) => space::all().into_iter().nth(index),
            None => space::get(&self.library_space()),
        }
    }

    pub(crate) fn new_tab_in_space(&self, space: &Space) {
        self.ivars().collapsed_spaces.borrow_mut().remove(&space.id);
        self.add_tab(Some(space.id.clone()), None);
        self.select_address_bar();
    }

    pub(crate) fn present_new_space(&self) {
        let used: Vec<SpaceColor> = space::all().into_iter().map(|w| w.color).collect();
        let color = SpaceColor::ALL
            .into_iter()
            .find(|c| !used.contains(c))
            .unwrap_or(SpaceColor::Blue);
        let this = self.retain();
        self.present_space_editor(
            &tr!("spaces-new-title"),
            &tr!("spaces-create"),
            "",
            "briefcase",
            color,
            move |name, symbol, color| {
                let created = space::add(name, symbol, color);
                spaces_changed();
                this.new_tab_in_space(&created);
            },
        );
    }

    pub(crate) fn present_edit_space(&self, space: &Space) {
        let original = space.clone();
        self.present_space_editor(
            &tr!("spaces-edit-title"),
            &tr!("spaces-save"),
            &space.name,
            &space.symbol,
            space.color,
            move |name, symbol, color| {
                crate::window::space_terminal::rename_space_directory(
                    &original.id,
                    &original.name,
                    name,
                );
                space::update(&Space {
                    name: name.to_owned(),
                    symbol: symbol.to_owned(),
                    color,
                    ..original.clone()
                });
                spaces_changed();
            },
        );
    }

    /// Sheet for name, icon and color; `done` is called only with a non-empty name.
    fn present_space_editor(
        &self,
        title: &str,
        confirm: &str,
        name: &str,
        symbol: &str,
        color: SpaceColor,
        done: impl Fn(&str, &str, SpaceColor) + 'static,
    ) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(&tr!("spaces-editor-description")));
        let confirm = alert.addButtonWithTitle(&NSString::from_str(confirm));
        confirm.setEnabled(!name.trim().is_empty());
        EDITOR_CONFIRM.with_borrow_mut(|slot| *slot = Some(Weak::from_retained(&confirm)));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("spaces-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));

        let height = EDITOR_ROW_HEIGHT * 3.0;
        let width = EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH;
        let form = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
        );
        let row_y = |row: f64| height - EDITOR_ROW_HEIGHT * (row + 1.0) + 4.0;
        for (row, text) in [
            (0.0, tr!("spaces-editor-name")),
            (1.0, tr!("spaces-editor-icon")),
            (2.0, tr!("spaces-editor-color")),
        ] {
            let label = NSTextField::labelWithString(&NSString::from_str(&text), mtm);
            label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
            label.setFrame(NSRect::new(
                NSPoint::new(0.0, row_y(row) + 2.0),
                NSSize::new(EDITOR_LABEL_WIDTH, 20.0),
            ));
            form.addSubview(&label);
        }
        let field_x = EDITOR_LABEL_WIDTH + 8.0;
        let field = self.editor_name_field(name);
        field.setFrame(NSRect::new(
            NSPoint::new(field_x, row_y(0.0)),
            NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
        ));
        form.addSubview(&field);

        let symbols = NSPopUpButton::new(mtm);
        for name in SYMBOLS {
            let description = space::symbol_description(name);
            symbols.addItemWithTitle(&NSString::from_str(&description));
            if let Some(item) = symbols.lastItem() {
                item.setImage(symbol_image(name, &description).as_deref());
            }
        }
        let selected = SYMBOLS.iter().position(|n| *n == symbol).unwrap_or(0);
        symbols.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        symbols.setFrame(NSRect::new(
            NSPoint::new(field_x - 3.0, row_y(1.0) - 2.0),
            NSSize::new(EDITOR_FIELD_WIDTH + 6.0, 26.0),
        ));
        form.addSubview(&symbols);

        let colors = NSPopUpButton::new(mtm);
        for option in SpaceColor::ALL {
            let title = option.title();
            colors.addItemWithTitle(&NSString::from_str(&title));
            if let Some(item) = colors.lastItem() {
                let configuration =
                    NSImageSymbolConfiguration::configurationWithHierarchicalColor(&option.color());
                let swatch = symbol_image("circle.fill", &title)
                    .and_then(|image| image.imageWithSymbolConfiguration(&configuration));
                item.setImage(swatch.as_deref());
            }
        }
        let selected = SpaceColor::ALL
            .iter()
            .position(|c| *c == color)
            .unwrap_or(0);
        colors.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        colors.setFrame(NSRect::new(
            NSPoint::new(field_x - 3.0, row_y(2.0) - 2.0),
            NSSize::new(EDITOR_FIELD_WIDTH + 6.0, 26.0),
        ));
        form.addSubview(&colors);

        alert.setAccessoryView(Some(&form));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&field));
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let name = field.stringValue().to_string();
            let name = name.trim();
            if name.is_empty() {
                return;
            }
            let index =
                |popup: &NSPopUpButton| usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            let symbol = SYMBOLS.get(index(&symbols)).copied().unwrap_or("person");
            let color = SpaceColor::ALL
                .get(index(&colors))
                .copied()
                .unwrap_or(SpaceColor::Blue);
            done(name, symbol, color);
        });
    }

    /// Name field of the create/edit sheet; its text changes reach `editor_text_changed`.
    fn editor_name_field(&self, name: &str) -> Retained<NSTextField> {
        let field = NSTextField::textFieldWithString(&NSString::from_str(name), self.mtm());
        field.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "spaces-editor-name-placeholder"
        ))));
        field.setIdentifier(Some(&NSString::from_str(EDITOR_NAME_IDENTIFIER)));
        // SAFETY: The controller outlives its sheets; the delegate is weak.
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        field
    }

    /// After confirmation, deletes the space and its data (tabs, cookies, history, bookmarks).
    pub(crate) fn confirm_delete_space(&self, target: Space) {
        if space::all().len() <= 1 {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(&tr!("spaces-delete-last")));
            self.present_alert_sheet(&alert, |_| {});
            return;
        }
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&tr!(
            "spaces-delete-title",
            name = target.name.as_str()
        )));
        alert.setInformativeText(&NSString::from_str(&tr!("spaces-delete-description")));
        let delete = alert.addButtonWithTitle(&NSString::from_str(&tr!("spaces-delete")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("spaces-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &delete, &cancel);
        let mtm = self.mtm();
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let _ = &escape;
            if response == NSAlertFirstButtonReturn {
                delete_space(mtm, &target);
            }
        });
    }

    /// Closes the deleted space's tabs without adding them to the ⌘⇧T reopen list.
    /// If no tab would remain, first opens an empty tab in the first space.
    fn remove_space_tabs(&self, id: &str) {
        let doomed: Vec<TabId> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| t.space.as_deref() == Some(id))
            .map(|t| t.id)
            .collect();
        self.ivars().collapsed_spaces.borrow_mut().remove(id);
        self.ivars()
            .closed_tabs
            .borrow_mut()
            .retain(|closed| closed.saved.space.as_deref() != Some(id));
        if doomed.is_empty() {
            self.refresh_tab_list();
            return;
        }
        if doomed.len() == self.ivars().tabs.borrow().len() {
            self.add_tab(Some(space::first_id()), None);
        }
        for id in doomed {
            let removed = {
                let mut tabs = self.ivars().tabs.borrow_mut();
                tabs.iter()
                    .position(|t| t.id == id)
                    .map(|index| tabs.remove(index))
            };
            if let Some(tab) = removed {
                self.detach_web_view(&tab.web_view);
            }
            if self.ivars().active_tab.get() == Some(id) {
                self.ivars().active_tab.set(None);
            }
        }
        if self.ivars().active_tab.get().is_none() {
            let first = self.ivars().tabs.borrow().first().map(|t| t.id);
            if let Some(first) = first {
                self.activate_tab(first);
            }
        }
        self.refresh_tab_list();
    }
}

pub(crate) fn spaces_changed() {
    for controller in all_controllers() {
        controller.sort_tabs_by_space();
        controller.refresh_tab_list();
    }
    library::spaces_changed();
    crate::site_permissions_window::spaces_changed();
    crate::app::save_all_sessions();
}

/// Deletes a space: closes its tabs and removes its site data, history and bookmarks.
fn delete_space(mtm: MainThreadMarker, target: &Space) {
    if !space::remove(&target.id) {
        return;
    }
    for controller in all_controllers() {
        controller.discard_space_terminals(&target.id);
        controller.remove_space_tabs(&target.id);
    }
    webkit::forget_space_configuration(&target.id);
    crate::extensions::forget_space(&target.id);
    library::remove_space(&target.id);
    crate::site_permissions::remove_space(&target.id);
    crate::shortcuts::remove_space(&target.id);
    crate::favicon_cache::clear(Some(&target.id));
    crate::agent_recipes::space_removed(&target.id);
    super::recipes::recipes_changed();
    crate::content_blocker::remove_space(&target.id);
    crate::window::tab_groups::remove_space(&target.id);
    crate::agent::space_removed(&target.id);
    remove_site_data(mtm, &target.id);
    spaces_changed();
}

/// Removes a space's site data. Personal uses the default data store, so only its contents are removed.
fn remove_site_data(mtm: MainThreadMarker, id: &str) {
    if crate::profile::is_temporary() {
        return;
    }
    match webkit::space_store_id(id) {
        Some(store_id) => {
            let done = RcBlock::new(|error: *mut objc2_foundation::NSError| {
                // SAFETY: WebKit calls this on the main thread with an error or nil.
                if let Some(error) = unsafe { error.as_ref() } {
                    eprintln!("noctis: could not remove the space's data: {error:?}");
                }
            });
            // SAFETY: Removes the data store after its tabs are closed and configuration dropped; the completion handler runs on the main thread.
            unsafe {
                WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
                    &store_id, &done, mtm,
                );
            }
        }
        None => {
            // SAFETY: Removes all data types from the default data store.
            unsafe {
                let store = WKWebsiteDataStore::defaultDataStore(mtm);
                let done = RcBlock::new(|| {});
                store.removeDataOfTypes_modifiedSince_completionHandler(
                    &WKWebsiteDataStore::allWebsiteDataTypes(mtm),
                    &NSDate::distantPast(),
                    &done,
                );
            }
        }
    }
}

/// Sidebar order: the right tab of a Split View (second of `split`) moves right after the left tab
/// and is returned paired with it, so it lands in the same section (pinned or folder).
fn split_ordered<'a>(
    tabs: &'a [Tab],
    rows: &'a [TabRow],
    space: &str,
    split: Option<(TabId, TabId)>,
) -> Vec<(&'a Tab, &'a TabRow)> {
    let mut entries: Vec<(&Tab, &TabRow)> = tabs
        .iter()
        .zip(rows.iter())
        .filter(|(tab, _)| tab.space.as_deref() == Some(space))
        .collect();
    let Some((left, right)) = split else {
        return entries;
    };
    let (Some(l), Some(r)) = (
        entries.iter().position(|(t, _)| t.id == left),
        entries.iter().position(|(t, _)| t.id == right),
    ) else {
        return entries;
    };
    let (_, right_row) = entries.remove(r);
    let l = if r < l { l - 1 } else { l };
    let left_tab = entries[l].0;
    entries.insert(l + 1, (left_tab, right_row));
    entries
}
