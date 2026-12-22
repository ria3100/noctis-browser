// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Space headers in the sidebar, and creating, editing and deleting spaces.

use std::cell::RefCell;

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
    NSView, NSWorkspace,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};

use crate::cocoa::{TargetAction, menu_item};
use crate::library;
use crate::space::{self, ColorStyle as _, ProfileId, SYMBOLS, Scope, Space, SpaceColor, SpaceId};
use crate::ui::{is_same_object, secondary_symbol_button, symbol_image};
use crate::window::sidebar::{FAVICON_SIZE, TabRow};
use crate::window::tabs::Teardown;
use crate::window::{Tab, tab_groups};
use crate::window::{TabId, WindowController, all_controllers, controller_for_view};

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

/// Space between the note under the key field and the next row.
const EDITOR_KEY_NOTE_GAP: f64 = 4.0;

const SHARE_PROFILE_ENV: &str = "NOCTIS_DEBUG_SHARE_PROFILE";

/// Controls of an open create/edit sheet.
struct Editor {
    confirm: Weak<NSButton>,
    name: Weak<NSTextField>,
    key: Weak<NSTextField>,
    note: Weak<NSTextField>,
    /// The edited space; `None` when creating.
    space: Option<Space>,
    /// The profile the space is in; `None` while creating one with a new profile.
    profile: Option<ProfileId>,
    /// While creating, the key follows the name until the key is edited.
    key_follows_name: bool,
}

impl Editor {
    /// The key is accepted if unchanged, or valid and unused in the profile. A changed key of an
    /// existing space must not name an existing folder, which the rename would refuse.
    fn key_problem(&self, key: &str) -> Option<String> {
        if self.space.as_ref().is_some_and(|s| s.key == key) {
            None
        } else if !space::is_valid_key(key) {
            Some(tr!("spaces-editor-key-note"))
        } else if space::key_taken(
            self.profile.as_ref(),
            key,
            self.space.as_ref().map(|s| &s.id),
        ) {
            Some(tr!("spaces-editor-key-taken"))
        } else if self.space.as_ref().is_some_and(|s| {
            space::working_folder_with_key(&s.id, key).is_some_and(|dir| dir.exists())
        }) {
            Some(tr!("spaces-editor-key-folder-exists"))
        } else {
            None
        }
    }

    fn refresh(&self) {
        let (Some(name), Some(key)) = (self.name.load(), self.key.load()) else {
            return;
        };
        let problem = self.key_problem(&key.stringValue().to_string());
        let blank = name.stringValue().to_string().trim().is_empty();
        if let Some(button) = self.confirm.load() {
            button.setEnabled(!blank && problem.is_none());
        }
        if let Some(note) = self.note.load() {
            let text = problem
                .clone()
                .unwrap_or_else(|| tr!("spaces-editor-key-note"));
            note.setStringValue(&NSString::from_str(&text));
            let color = if problem.is_some() && !key.stringValue().is_empty() {
                NSColor::systemRedColor()
            } else {
                NSColor::secondaryLabelColor()
            };
            note.setTextColor(Some(&color));
        }
    }
}

fn is_field(field: &Weak<NSTextField>, control: &NSControl) -> bool {
    field.load().is_some_and(|f| is_same_object(&*f, control))
}

thread_local! {
    /// One per open create/edit sheet (each window can show one).
    static EDITORS: RefCell<Vec<Editor>> = const { RefCell::new(Vec::new()) };
}

/// Called on text changes in controls of a window's sheets; updates the create/edit sheet whose
/// name or key field is `control`.
pub(super) fn editor_text_changed(control: &NSControl) {
    EDITORS.with_borrow_mut(|editors| {
        for editor in editors.iter_mut() {
            if is_field(&editor.key, control) {
                editor.key_follows_name = false;
            } else if is_field(&editor.name, control) {
                if editor.key_follows_name
                    && let Some(key) = editor.key.load()
                {
                    let name = control.stringValue().to_string();
                    let suggested =
                        space::suggested_key(editor.profile.as_ref(), &name).unwrap_or_default();
                    key.setStringValue(&NSString::from_str(&suggested));
                }
            } else {
                continue;
            }
            editor.refresh();
        }
    });
}

/// Removes and returns the editor of the sheet whose name field is `field`.
fn take_editor(field: &NSTextField) -> Option<Editor> {
    EDITORS.with_borrow_mut(|editors| {
        let index = editors.iter().position(|e| is_field(&e.name, field))?;
        Some(editors.remove(index))
    })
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
    pub(crate) id: SpaceId,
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
    fn make_space_header(&self, id: &SpaceId) -> SpaceHeader {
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
            title.leadingAnchor().constraintEqualToAnchor_constant(
                &icon.trailingAnchor(),
                super::sidebar::ROW_TITLE_GAP,
            ),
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

    fn space_dot(&self, space_id: &SpaceId) -> super::tab_activity::Dot {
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
        let collapsed = self.ivars().tabs.borrow().is_collapsed(&space.id);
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
            (tr!("spaces-show-working-folder"), sel!(showWorkingFolder:)),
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
            let mut tabs = self.ivars().tabs.borrow_mut();
            let collapsed = tabs.is_collapsed(&id);
            tabs.set_collapsed(&id, !collapsed);
        }
        self.refresh_tab_list();
        crate::app::save_all_sessions();
        true
    }

    /// Rebuilds the sidebar as space headers followed by their tab rows; rows follow the order of `tabs`.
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
            for (index, (space, header)) in spaces.iter().zip(headers.iter()).enumerate() {
                self.refresh_space_header(header, space, index);
                order.push(Retained::into_super(Retained::into_super(
                    header.view.clone(),
                )));
                let hidden = tabs.is_collapsed(&space.id);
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
                title.leadingAnchor().constraintEqualToAnchor_constant(
                    &icon.trailingAnchor(),
                    super::sidebar::ROW_TITLE_GAP,
                ),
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
        self.ivars()
            .tabs
            .borrow_mut()
            .set_collapsed(&space.id, false);
        self.add_tab(Scope::Space(space.id.clone()), None);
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
            None,
            "briefcase",
            color,
            move |name, key, symbol, color| {
                let profile = shared_profile_for_debugging(&this);
                let Ok(created) = space::add(profile.as_ref(), name, key, symbol, color) else {
                    return;
                };
                spaces_changed();
                this.new_tab_in_space(&created);
            },
        );
    }

    pub(crate) fn present_edit_space(&self, space: &Space) {
        let original = space.clone();
        let this = self.retain();
        self.present_space_editor(
            &tr!("spaces-edit-title"),
            &tr!("spaces-save"),
            Some(space),
            &space.symbol,
            space.color,
            move |name, key, symbol, color| {
                let _ = space::update(&Space {
                    name: name.to_owned(),
                    symbol: symbol.to_owned(),
                    color,
                    ..original.clone()
                });
                if key != original.key {
                    let owner = crate::user_profile::KeyOwner::Space(&original.id);
                    if let Err(error) = crate::user_profile::change_key(&owner, key) {
                        this.show_key_change_error(&error);
                    }
                }
                spaces_changed();
            },
        );
    }

    pub(crate) fn show_working_folder_of(&self, space: &SpaceId) {
        let Some(folder) = crate::window::space_terminal::prepare_space_folder(space) else {
            let alert = NSAlert::new(self.mtm());
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.setMessageText(&NSString::from_str(&tr!("spaces-working-folder-failed")));
            self.present_alert_sheet(&alert, |_| {});
            return;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
        NSWorkspace::sharedWorkspace().openURL(&url);
    }

    /// Tells the user why a key was not changed. Shown after the editor sheet closes.
    fn show_key_change_error(&self, error: &crate::user_profile::KeyChangeError) {
        eprintln!("noctis: could not change the key: {error:?}");
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&tr!("spaces-key-change-failed")));
        alert.setInformativeText(&NSString::from_str(&error.message()));
        let this = self.retain();
        crate::cocoa::after(0.0, move || this.present_alert_sheet(&alert, |_| {}));
    }

    /// Sheet for name, key, icon and color of `space` (a new one if `None`); `done` is called
    /// only with a non-empty name and an accepted key.
    fn present_space_editor(
        &self,
        title: &str,
        confirm: &str,
        space: Option<&Space>,
        symbol: &str,
        color: SpaceColor,
        done: impl Fn(&str, &str, &str, SpaceColor) + 'static,
    ) {
        let name = space.map_or("", |s| s.name.as_str());
        let key = space.map_or_default(|s| s.key.clone());
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(&tr!("spaces-editor-description")));
        let confirm = alert.addButtonWithTitle(&NSString::from_str(confirm));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("spaces-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));

        let (note, note_height) = key_note(mtm);
        let height = EDITOR_ROW_HEIGHT * 4.0 + note_height;
        let width = EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH;
        let form = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
        );
        // Rows below the key field sit under its note.
        let row_y = |row: f64| {
            let note = if row >= 2.0 { note_height } else { 0.0 };
            height - EDITOR_ROW_HEIGHT * (row + 1.0) - note + 4.0
        };
        for (row, text) in [
            (0.0, tr!("spaces-editor-name")),
            (1.0, tr!("spaces-editor-key")),
            (2.0, tr!("spaces-editor-icon")),
            (3.0, tr!("spaces-editor-color")),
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
        // Pop-up buttons extend past their visible bezel, so they get a slightly larger frame.
        let place = |view: &NSView, row: f64, popup: bool| {
            let (inset, height) = if popup { (3.0, 26.0) } else { (0.0, 24.0) };
            view.setFrame(NSRect::new(
                NSPoint::new(field_x - inset, row_y(row) - inset * 2.0 / 3.0),
                NSSize::new(EDITOR_FIELD_WIDTH + inset * 2.0, height),
            ));
            form.addSubview(view);
        };
        let field = self.editor_name_field(name);
        place(&field, 0.0, false);
        let key_field = self.editor_key_field(&key);
        place(&key_field, 1.0, false);
        note.setFrame(NSRect::new(
            NSPoint::new(field_x, row_y(1.0) - note_height),
            NSSize::new(EDITOR_FIELD_WIDTH, note_height - 2.0),
        ));
        form.addSubview(&note);
        let editor = Editor {
            confirm: Weak::from_retained(&confirm),
            name: Weak::from_retained(&field),
            key: Weak::from_retained(&key_field),
            note: Weak::from_retained(&note),
            space: space.cloned(),
            profile: space
                .map(|s| s.profile.clone())
                .or_else(|| shared_profile_for_debugging(self)),
            key_follows_name: space.is_none(),
        };
        editor.refresh();
        EDITORS.with_borrow_mut(|editors| editors.push(editor));

        let symbols = symbol_popup(mtm, symbol);
        place(&symbols, 2.0, true);
        let colors = color_popup(mtm, color);
        place(&colors, 3.0, true);

        alert.setAccessoryView(Some(&form));
        alert.layout();
        alert.window().setInitialFirstResponder(Some(&field));
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let editor = take_editor(&field);
            if response != NSAlertFirstButtonReturn {
                return;
            }
            let name = field.stringValue().to_string();
            let name = name.trim();
            let key = key_field.stringValue().to_string();
            if name.is_empty() || editor.is_none_or(|e| e.key_problem(&key).is_some()) {
                return;
            }
            let index =
                |popup: &NSPopUpButton| usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            let symbol = SYMBOLS.get(index(&symbols)).copied().unwrap_or("person");
            let color = SpaceColor::ALL
                .get(index(&colors))
                .copied()
                .unwrap_or(SpaceColor::Blue);
            done(name, &key, symbol, color);
        });
    }

    /// Key field of the create/edit sheet; its text changes reach `editor_text_changed`.
    fn editor_key_field(&self, key: &str) -> Retained<NSTextField> {
        let field = NSTextField::textFieldWithString(&NSString::from_str(key), self.mtm());
        // SAFETY: The controller outlives its sheets; the delegate is weak.
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        field
    }

    /// Name field of the create/edit sheet; its text changes reach `editor_text_changed`.
    fn editor_name_field(&self, name: &str) -> Retained<NSTextField> {
        let field = NSTextField::textFieldWithString(&NSString::from_str(name), self.mtm());
        field.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "spaces-editor-name-placeholder"
        ))));
        // SAFETY: The controller outlives its sheets; the delegate is weak.
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        field
    }

    /// After confirmation, deletes the space, and its profile's site data, history and bookmarks if
    /// no other space uses the profile.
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
        let description = if space::is_last_of_profile(&target.id) {
            tr!("spaces-delete-description")
        } else {
            tr!("spaces-delete-description-keep-data")
        };
        alert.setInformativeText(&NSString::from_str(&description));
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

    /// Closes the tabs of space `id`, opening one in `fallback` if no shown tab would be left.
    fn remove_space_tabs(&self, id: &SpaceId, fallback: &SpaceId) {
        let doomed: Vec<TabId> = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| t.scope.space() == Some(id))
            .map(|t| t.id)
            .collect();
        self.ivars().tabs.borrow_mut().set_collapsed(id, false);
        self.ivars()
            .closed_tabs
            .borrow_mut()
            .retain(|closed| closed.saved.space.as_ref() != Some(id));
        if doomed.is_empty() {
            self.refresh_tab_list();
            return;
        }
        // Hidden agent tabs do not count: activating one would show it in the sidebar.
        let shown = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| !t.hidden)
            .count();
        let doomed_shown = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|t| !t.hidden && doomed.contains(&t.id))
            .count();
        if doomed_shown == shown {
            self.add_tab(Scope::Space(fallback.clone()), None);
        }
        for id in doomed {
            if let Some((_, tab)) = self.take_tab(id) {
                self.release_tab(&tab, Teardown::SpaceDeleted);
            }
        }
        if self.active_tab().is_none() {
            let first = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .find(|t| !t.hidden)
                .map(|t| t.id);
            if let Some(first) = first {
                self.activate_tab(first);
            }
        }
        self.sync_tab_panels();
        self.refresh_tab_list();
    }
}

/// Debug aid until profiles can be chosen: with `NOCTIS_DEBUG_SHARE_PROFILE` set, a new space shares
/// the profile of the window's current space.
fn shared_profile_for_debugging(controller: &WindowController) -> Option<ProfileId> {
    std::env::var_os(SHARE_PROFILE_ENV)?;
    space::profile_of(controller.current_scope().space()?)
}

pub(crate) fn spaces_changed() {
    for controller in all_controllers() {
        controller.sync_spaces();
        controller.refresh_tab_list();
    }
    library::spaces_changed();
    crate::site_permissions_window::spaces_changed();
    crate::app::save_all_sessions();
}

/// Deletes a space: closes its tabs and removes what belongs to it. A profile left without spaces
/// goes too, with its site data, history and bookmarks.
///
/// Tabs and terminals close while the space is still registered, so what they save on closing goes
/// to its own profile and is deleted with it; later writes find no profile and are dropped.
fn delete_space(mtm: MainThreadMarker, target: &Space) {
    let Some(fallback) = space::other_than(&target.id) else {
        return;
    };
    for controller in all_controllers() {
        controller.discard_space_terminals(&target.id);
        controller.remove_space_tabs(&target.id, &fallback);
    }
    let Some(removed) = space::remove(&target.id) else {
        return;
    };
    library::space_removed(&target.id, &target.profile);
    super::recently_closed::forget(Some(&target.id));
    crate::user_profile::remove_space(&target.id);
    super::recipes::recipes_changed();
    if let Some(profile) = removed.profile {
        crate::user_profile::remove_profile(mtm, &profile.id);
    }
    spaces_changed();
}

/// Sidebar order: the right tab of a Split View (second of `split`) moves right after the left tab
/// and is returned paired with it, so it lands in the same section (pinned or folder).
fn split_ordered<'a>(
    tabs: &'a super::tab_list::TabList,
    rows: &'a [TabRow],
    space: &SpaceId,
    split: Option<(TabId, TabId)>,
) -> Vec<(&'a Tab, &'a TabRow)> {
    let mut entries: Vec<(&Tab, &TabRow)> = tabs
        .iter()
        .zip(rows.iter())
        .filter(|(tab, _)| tab.scope.space() == Some(space))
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

/// The note under the key field of the create/edit sheet, and the height it needs: its rules text
/// at the field width plus the gap to the next row (the text's length varies by language).
fn key_note(mtm: MainThreadMarker) -> (Retained<NSTextField>, f64) {
    let note = NSTextField::wrappingLabelWithString(
        &NSString::from_str(&tr!("spaces-editor-key-note")),
        mtm,
    );
    note.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    let bounds = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(EDITOR_FIELD_WIDTH, f64::MAX),
    );
    let text_height = note
        .cell()
        .map_or(0.0, |cell| cell.cellSizeForBounds(bounds).height);
    (note, text_height.ceil() + EDITOR_KEY_NOTE_GAP)
}

/// Icon choices of the create/edit sheet with `symbol` selected.
fn symbol_popup(mtm: MainThreadMarker, symbol: &str) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    for name in SYMBOLS {
        let description = space::symbol_description(name);
        popup.addItemWithTitle(&NSString::from_str(&description));
        if let Some(item) = popup.lastItem() {
            item.setImage(symbol_image(name, &description).as_deref());
        }
    }
    let selected = SYMBOLS.iter().position(|n| *n == symbol).unwrap_or(0);
    popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
    popup
}

/// Color choices of the create/edit sheet with `color` selected.
fn color_popup(mtm: MainThreadMarker, color: SpaceColor) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    for option in SpaceColor::ALL {
        let title = option.title();
        popup.addItemWithTitle(&NSString::from_str(&title));
        if let Some(item) = popup.lastItem() {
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
    popup.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
    popup
}
