// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Space headers in the sidebar, and creating, editing and deleting spaces.

use std::cell::{Cell, RefCell};

use objc2::rc::{Retained, Weak};
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAccessibilityHeadingRole, NSAlert,
    NSAlertFirstButtonReturn, NSAlertStyle, NSBox, NSBoxType, NSButton, NSColor, NSControl,
    NSEvent, NSFont, NSFontWeightSemibold, NSLayoutConstraintOrientation, NSLineBreakMode, NSMenu,
    NSMenuItem, NSModalResponse, NSPopUpButton, NSResponder, NSStackView, NSTextField,
    NSTitlePosition, NSView, NSWorkspace,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};

use crate::cocoa::{TargetAction, menu_item};
use crate::library;
use crate::space::{
    self, NewSpaceProfile, NewTabChoice, Profile, ProfileId, Scope, Space, SpaceId,
};
use crate::ui::{is_same_object, secondary_symbol_button, symbol_image};
use crate::window::sidebar::FAVICON_SIZE;
use crate::window::tabs::Teardown;
use crate::window::{Tab, tab_groups};
use crate::window::{TabId, WindowController, all_controllers, controller_for_view};
use noctis_core::sidebar_rows::Row as SidebarRow;

/// Height of a space header.
pub(crate) const SPACE_HEADER_HEIGHT: f64 = 28.0;

/// Space above each header except the first.
const SPACE_HEADER_TOP_GAP: f64 = 6.0;
/// From the header's leading edge to its name, and to its initial in the narrow sidebar.
const HEADER_LEADING: f64 = 10.0;
const INITIAL_FONT_SIZE: f64 = 13.0;

/// Fill behind the current space's header in the all-spaces view (light and dark).
const CURRENT_HEADER_FILL_ALPHA: f64 = 0.05;
const CURRENT_HEADER_DARK_FILL_ALPHA: f64 = 0.09;

/// Width of input fields in the create/edit sheets.
const EDITOR_FIELD_WIDTH: f64 = 220.0;

/// Minimum width of field labels in the create/edit sheets (wider labels widen the column).
const EDITOR_LABEL_WIDTH: f64 = 70.0;

/// Row height in the create/edit sheets.
const EDITOR_ROW_HEIGHT: f64 = 30.0;

/// Space between the note under a key field and the next row.
const EDITOR_KEY_NOTE_GAP: f64 = 4.0;

/// Tag of the New Profile item in the profile pop-up of the New Space sheet.
const NEW_PROFILE_TAG: isize = -1;

/// Name and key fields; while creating, the key follows the name until the key is edited.
struct NamedKey {
    name: Retained<NSTextField>,
    key: Retained<NSTextField>,
    note: Retained<NSTextField>,
    key_follows_name: bool,
}

impl NamedKey {
    fn has(&self, control: &NSControl) -> bool {
        is_same_object(&*self.name, control) || is_same_object(&*self.key, control)
    }

    fn name(&self) -> String {
        self.name.stringValue().to_string().trim().to_owned()
    }

    fn key(&self) -> String {
        self.key.stringValue().to_string()
    }

    /// Shows `problem` in red under the key field, or the rules `note` when there is none.
    fn show(&self, problem: Option<&String>, note: &str) {
        self.note
            .setStringValue(&NSString::from_str(problem.map_or(note, String::as_str)));
        let color = if problem.is_some() && !self.key.stringValue().is_empty() {
            NSColor::systemRedColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.note.setTextColor(Some(&color));
    }
}

/// What an editor sheet edits.
#[derive(Clone)]
enum Edited {
    /// A new space, going into `profile`, or into a new profile when `None`.
    NewSpace {
        profile: Option<ProfileId>,
    },
    Space(Space),
    Profile(Profile),
}

/// Controls of an open create/edit sheet.
struct Editor {
    alert: Weak<NSAlert>,
    confirm: Weak<NSButton>,
    edited: Edited,
    /// Absent in the profile sheet.
    space_fields: Option<NamedKey>,
    /// The profile sheet's fields, or the New Space sheet's for a new profile.
    profile_fields: Option<NamedKey>,
    /// The New Space sheet's profile choice.
    popup: Option<Retained<NSPopUpButton>>,
    /// The space's choice of opening the agent in new tabs (`NewTabChoice::ALL` order).
    new_tab_agent: Option<Retained<NSPopUpButton>>,
    form: Form,
}

impl Editor {
    fn new_tab_agent_choice(&self) -> NewTabChoice {
        self.new_tab_agent
            .as_ref()
            .and_then(|popup| usize::try_from(popup.indexOfSelectedItem()).ok())
            .and_then(|index| NewTabChoice::ALL.get(index).copied())
            .unwrap_or_default()
    }

    /// The profile a space key must be unique in; `None` for a new profile, where any key fits.
    fn space_profile(&self) -> Option<&ProfileId> {
        match &self.edited {
            Edited::NewSpace { profile } => profile.as_ref(),
            Edited::Space(space) => Some(&space.profile),
            Edited::Profile(_) => None,
        }
    }

    fn uses_profile_fields(&self) -> bool {
        matches!(
            self.edited,
            Edited::Profile(_) | Edited::NewSpace { profile: None }
        )
    }

    /// The key is accepted if unchanged, or valid and unused in the profile. A changed key of an
    /// existing space must not name an existing folder, which the rename would refuse.
    fn space_key_problem(&self, key: &str) -> Option<String> {
        let edited = match &self.edited {
            Edited::Space(space) => Some(space),
            _ => None,
        };
        if edited.is_some_and(|s| s.key == key) {
            None
        } else if !space::is_valid_key(key) {
            Some(tr!("spaces-editor-key-note"))
        } else if space::key_taken(self.space_profile(), key, edited.map(|s| &s.id)) {
            Some(tr!("spaces-editor-key-taken"))
        } else if edited.is_some_and(|s| {
            space::working_folder_with_key(&s.id, key).is_some_and(|dir| dir.exists())
        }) {
            Some(tr!("spaces-editor-key-folder-exists"))
        } else {
            None
        }
    }

    /// As for spaces; a new or changed profile key must not name an existing folder either.
    fn profile_key_problem(&self, key: &str) -> Option<String> {
        let edited = match &self.edited {
            Edited::Profile(profile) => Some(profile),
            _ => None,
        };
        if edited.is_some_and(|p| p.key == key) {
            None
        } else if !space::is_valid_key(key) {
            Some(tr!("spaces-profile-key-note"))
        } else if space::profile_key_taken(key, edited.map(|p| &p.id)) {
            Some(tr!("spaces-profile-key-taken"))
        } else if space::profile_folder_with_key(key).is_some_and(|dir| dir.exists()) {
            Some(tr!("spaces-profile-key-folder-exists"))
        } else {
            None
        }
    }

    /// Whether the sheet can be confirmed as filled in.
    fn accepted(&self) -> bool {
        let space_ok = self.space_fields.as_ref().is_none_or(|fields| {
            !fields.name().is_empty() && self.space_key_problem(&fields.key()).is_none()
        });
        let profile_ok = !self.uses_profile_fields()
            || self.profile_fields.as_ref().is_some_and(|fields| {
                !fields.name().is_empty() && self.profile_key_problem(&fields.key()).is_none()
            });
        space_ok && profile_ok
    }

    fn refresh(&self) {
        if let Some(fields) = &self.space_fields {
            let problem = self.space_key_problem(&fields.key());
            fields.show(problem.as_ref(), &tr!("spaces-editor-key-note"));
        }
        if let Some(fields) = &self.profile_fields {
            let problem = self.profile_key_problem(&fields.key());
            fields.show(problem.as_ref(), &tr!("spaces-profile-key-note"));
        }
        if let Some(button) = self.confirm.load() {
            button.setEnabled(self.accepted());
        }
    }

    /// Fills in a following space key again, as the choice of profile changes which keys are free.
    fn suggest_space_key(&self) {
        if let Some(fields) = self.space_fields.as_ref().filter(|f| f.key_follows_name) {
            let suggested =
                space::suggested_key(self.space_profile(), &fields.name()).unwrap_or_default();
            fields.key.setStringValue(&NSString::from_str(&suggested));
        }
    }
}

/// What an editor sheet is built from.
struct EditorParts {
    rows: Vec<FormRow>,
    popup: Option<Retained<NSPopUpButton>>,
    profile_fields: Option<NamedKey>,
    space_fields: Option<NamedKey>,
    new_tab_agent: Option<Retained<NSPopUpButton>>,
}

/// How a form row's control is placed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowKind {
    Field,
    Popup,
    Text,
}

struct FormRow {
    label: Retained<NSTextField>,
    control: Retained<NSView>,
    kind: RowKind,
    /// A note under the control, and the height it adds.
    note: Option<(Retained<NSTextField>, f64)>,
    /// Shown only while a new profile is chosen.
    for_new_profile: bool,
}

impl FormRow {
    fn new(mtm: MainThreadMarker, label: &str, control: &NSView, kind: RowKind) -> FormRow {
        let label = NSTextField::labelWithString(&NSString::from_str(label), mtm);
        label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
        FormRow {
            label,
            control: control.retain(),
            kind,
            note: None,
            for_new_profile: false,
        }
    }
}

/// Labeled rows of a sheet, laid out top to bottom with right-aligned labels.
struct Form {
    view: Retained<NSView>,
    rows: Vec<FormRow>,
    label_width: f64,
}

impl Form {
    fn new(mtm: MainThreadMarker, rows: Vec<FormRow>) -> Form {
        let label_width = rows
            .iter()
            .map(|row| row.label.fittingSize().width.ceil())
            .fold(EDITOR_LABEL_WIDTH, f64::max);
        let view = NSView::new(mtm);
        for row in &rows {
            view.addSubview(&row.label);
            view.addSubview(&row.control);
            if let Some((note, _)) = &row.note {
                view.addSubview(note);
            }
        }
        Form {
            view,
            rows,
            label_width,
        }
    }

    /// Places the rows, hiding those for a new profile unless `new_profile`, and sizes the form.
    fn arrange(&self, new_profile: bool) {
        let shown = |row: &FormRow| !row.for_new_profile || new_profile;
        let height: f64 = self
            .rows
            .iter()
            .filter(|row| shown(row))
            .map(|row| EDITOR_ROW_HEIGHT + row.note.as_ref().map_or(0.0, |(_, h)| *h))
            .sum();
        let field_x = self.label_width + 8.0;
        self.view
            .setFrameSize(NSSize::new(field_x + EDITOR_FIELD_WIDTH, height));
        let mut top = height;
        for row in &self.rows {
            let visible = shown(row);
            row.label.setHidden(!visible);
            row.control.setHidden(!visible);
            if let Some((note, _)) = &row.note {
                note.setHidden(!visible);
            }
            if !visible {
                continue;
            }
            let y = top - EDITOR_ROW_HEIGHT + 4.0;
            row.label.setFrame(NSRect::new(
                NSPoint::new(0.0, y + 2.0),
                NSSize::new(self.label_width, 20.0),
            ));
            // Pop-up buttons extend past their visible bezel, so they get a slightly larger frame.
            let (inset, offset, height) = match row.kind {
                RowKind::Field => (0.0, 0.0, 24.0),
                RowKind::Popup => (3.0, -2.0, 26.0),
                RowKind::Text => (0.0, 2.0, 20.0),
            };
            row.control.setFrame(NSRect::new(
                NSPoint::new(field_x - inset, y + offset),
                NSSize::new(EDITOR_FIELD_WIDTH + inset * 2.0, height),
            ));
            top -= EDITOR_ROW_HEIGHT;
            if let Some((note, note_height)) = &row.note {
                note.setFrame(NSRect::new(
                    NSPoint::new(field_x, y - note_height),
                    NSSize::new(EDITOR_FIELD_WIDTH, note_height - 2.0),
                ));
                top -= note_height;
            }
        }
    }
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
            let profile = editor.space_profile().cloned();
            let mut changed = false;
            for (fields, is_space) in [
                (editor.space_fields.as_mut(), true),
                (editor.profile_fields.as_mut(), false),
            ] {
                let Some(fields) = fields.filter(|f| f.has(control)) else {
                    continue;
                };
                changed = true;
                if is_same_object(&*fields.key, control) {
                    fields.key_follows_name = false;
                } else if fields.key_follows_name {
                    let name = fields.name();
                    let suggested = if is_space {
                        space::suggested_key(profile.as_ref(), &name)
                    } else {
                        space::suggested_profile_key(&name)
                    };
                    fields
                        .key
                        .setStringValue(&NSString::from_str(&suggested.unwrap_or_default()));
                }
            }
            if changed {
                editor.refresh();
            }
        }
    });
}

/// The New Space sheet's profile choice changed: shows or hides the new profile's fields.
pub(super) fn editor_profile_changed(popup: &NSPopUpButton) {
    let changed = EDITORS.with_borrow_mut(|editors| {
        let editor = editors.iter_mut().find(|e| {
            e.popup
                .as_ref()
                .is_some_and(|p| is_same_object(&**p, popup))
        })?;
        let tag = popup
            .selectedItem()
            .map_or(NEW_PROFILE_TAG, |item| item.tag());
        let profile = usize::try_from(tag)
            .ok()
            .and_then(|index| space::profiles().into_iter().nth(index));
        let new_profile = profile.is_none();
        editor.edited = Edited::NewSpace { profile };
        editor.suggest_space_key();
        editor.form.arrange(new_profile);
        editor.refresh();
        let first = editor
            .profile_fields
            .as_ref()
            .filter(|_| new_profile)
            .map(|fields| fields.name.clone());
        Some((editor.alert.load(), first))
    });
    // Laid out outside the borrow, as AppKit may report text changes while doing so.
    if let Some((Some(alert), first)) = changed {
        alert.layout();
        if let Some(field) = first {
            alert.window().makeFirstResponder(Some(&field));
        }
    }
}

/// Removes and returns the editor of the sheet whose confirm button is `button`.
fn take_editor(button: &NSButton) -> Option<Editor> {
    EDITORS.with_borrow_mut(|editors| {
        let index = editors.iter().position(|e| {
            e.confirm
                .load()
                .is_some_and(|b| is_same_object(&*b, button))
        })?;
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
            // Everything except the + button (the name) is handled by the header.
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
                app.space_header_pressed(self);
            }
        }

        // mouseUp: is not delivered unless mouseDown: is handled.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        /// Accessibility press (e.g. VoiceOver) makes the space current like a click.
        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            controller_for_view(self).is_some_and(|app| app.space_header_pressed(self))
        }
    }
);

/// How a space's header is shown.
#[derive(Clone, Copy)]
enum HeaderRole {
    /// The one space the sidebar lists: named with its profile, without a collapse button.
    Only,
    /// One of the profile's spaces: collapsible, and emphasized when current.
    Listed { current: bool },
}

/// The profile's name above its spaces in the all-spaces view, while there are several profiles.
pub(crate) struct ProfileHeader {
    view: Retained<NSView>,
    title: Retained<NSTextField>,
}

pub(crate) struct SpaceHeader {
    pub(crate) id: SpaceId,
    pub(crate) view: Retained<SpaceHeaderView>,
    /// The name's first character, shown instead of the name in the narrow sidebar.
    initial: Retained<NSTextField>,
    /// The space's mark next to `initial`, in the narrow sidebar.
    initial_mark: Retained<NSBox>,
    title: Retained<NSTextField>,
    /// Collapses and expands the space's tabs; only in the all-spaces view.
    chevron: Retained<NSButton>,
    add: Retained<NSButton>,
    /// Blinking yellow dot shown while the space's terminal is running.
    busy: Retained<NSBox>,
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
        view.setCornerRadius(super::sidebar::TAB_ROW_CORNER_RADIUS);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);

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
        let name = space::get(id).map_or_default(|s| s.name);
        let chevron = secondary_symbol_button(
            mtm,
            "chevron.down",
            &tr!("spaces-collapse", name = name.as_str()),
            self,
            sel!(toggleSpaceCollapse:),
        );
        chevron.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
        let add = secondary_symbol_button(
            mtm,
            "plus",
            &tr!("spaces-new-tab-in-named-space", name = name.as_str()),
            self,
            sel!(newTabInSpace:),
        );

        // VoiceOver treats the whole header as one button (its label is set in refresh).
        view.setAccessibilityElement(true);
        // SAFETY: Reads a constant defined by AppKit.
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
        title.setAccessibilityElement(false);

        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&title);
        let (initial, initial_mark) = add_header_initial(&content);
        content.addSubview(&chevron);
        content.addSubview(&add);
        let busy = super::tab_activity::make_header_busy_dot(&content, &chevron);
        let constraints = [
            view.heightAnchor()
                .constraintEqualToConstant(SPACE_HEADER_HEIGHT),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), HEADER_LEADING),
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
            chevron.widthAnchor().constraintEqualToConstant(16.0),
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
            initial,
            initial_mark,
            title,
            chevron,
            add,
            busy,
        }
    }

    /// The dot by the chevron; the narrow sidebar shows the mark by the initial instead.
    fn space_dot(&self, space_id: &SpaceId) -> super::tab_activity::Dot {
        if self.ivars().sidebar_compact.get() {
            super::tab_activity::Dot::Hidden
        } else if self.terminals_working(space_id) {
            super::tab_activity::Dot::Busy
        } else if self.terminals_need_attention(space_id) {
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

    fn refresh_space_header(
        &self,
        header: &SpaceHeader,
        space: &Space,
        index: usize,
        role: HeaderRole,
    ) {
        let (all_spaces, current) = match role {
            HeaderRole::Only => (false, true),
            HeaderRole::Listed { current } => (true, current),
        };
        let collapsed = all_spaces && self.ivars().tabs.borrow().is_collapsed(&space.id);
        // The single listed space names its profile when there are several.
        let label = if all_spaces || !space::has_several_profiles() {
            space.name.clone()
        } else {
            tr!(
                "spaces-header-in-profile",
                space = space.name.as_str(),
                profile = space::profile_name(&space.profile)
            )
        };
        let name = NSString::from_str(&label);
        header.title.setStringValue(&name);
        let emphasized = all_spaces && current;
        let (text, fill) = if emphasized {
            (
                NSColor::labelColor(),
                crate::ui::label_fill_color(
                    CURRENT_HEADER_FILL_ALPHA,
                    CURRENT_HEADER_DARK_FILL_ALPHA,
                ),
            )
        } else {
            (NSColor::secondaryLabelColor(), NSColor::clearColor())
        };
        header.title.setTextColor(Some(&text));
        header.view.setFillColor(&fill);
        header
            .initial
            .setStringValue(&NSString::from_str(&first_character(&space.name)));
        header.initial.setTextColor(Some(&text));
        super::tab_activity::show_dot(&header.initial_mark, self.initial_mark(&space.id));
        super::tab_activity::show_dot(&header.busy, self.space_dot(&space.id));
        let (symbol, action) = if collapsed {
            (
                "chevron.right",
                tr!("spaces-expand", name = space.name.as_str()),
            )
        } else {
            (
                "chevron.down",
                tr!("spaces-collapse", name = space.name.as_str()),
            )
        };
        header
            .chevron
            .setImage(symbol_image(symbol, &action).as_deref());
        header
            .chevron
            .setToolTip(Some(&NSString::from_str(&action)));
        header.chevron.setHidden(!all_spaces);
        // The buttons and context menu receive the space's index via tag.
        let tag = isize::try_from(index).unwrap_or(isize::MAX);
        header.add.setTag(tag);
        header.chevron.setTag(tag);
        let add = NSString::from_str(&tr!(
            "spaces-new-tab-in-named-space",
            name = space.name.as_str()
        ));
        header.add.setToolTip(Some(&add));
        header.add.setAccessibilityLabel(Some(&add));
        header.view.setToolTip(Some(&name));
        header
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&tr!(
                "spaces-header-accessibility",
                name = label.as_str()
            ))));
        header.view.setAccessibilitySelected(current);
        // SAFETY: The header retains the menu; item targets reference the controller weakly.
        unsafe {
            header
                .view
                .setMenu(Some(&self.space_context_menu(index, false)));
        };
    }

    /// Menu for empty space in the tab list. Rows and headers have their own menus.
    pub(crate) fn tab_list_context_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let mut groups = vec![vec![(tr!("menu-new-tab"), sel!(newTab:))]];
        if !self.is_private() {
            groups.push(vec![
                (tr!("sidebar-folder-new"), sel!(newFolderInCurrentSpace:)),
                (tr!("menu-new-space"), sel!(newSpace:)),
            ]);
        }
        add_groups(&menu, self, &groups, None);
        menu
    }

    /// The menu of space `index`'s header, and with Show All Spaces (`on_dot`) of its dot.
    pub(crate) fn space_context_menu(&self, index: usize, on_dot: bool) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let tag = isize::try_from(index).unwrap_or(isize::MAX);
        let item = |title: String, action: Sel| {
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, action);
            item.setTag(tag);
            item
        };
        menu.addItem(&item(tr!("menu-new-tab"), sel!(newTabInSpace:)));
        if let Some(space) = space::all().into_iter().nth(index) {
            let recipes = NSMenu::new(mtm);
            super::recipes::fill_recipe_menu(&recipes, Some(&space.id), mtm);
            for item in recipes.itemArray() {
                if let Some(action) = item.action() {
                    item.set_target_action(self, action);
                }
            }
            let item = menu_item(mtm, &tr!("menu-run-recipe"), None, "");
            item.setSubmenu(Some(&recipes));
            menu.addItem(&item);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item(tr!("menu-edit-space"), sel!(editSpace:)));
        menu.addItem(&item(
            tr!("spaces-show-working-folder"),
            sel!(showWorkingFolder:),
        ));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item(tr!("menu-new-space"), sel!(newSpace:)));
        if on_dot {
            menu.addItem(&item(
                tr!("menu-show-all-spaces"),
                sel!(toggleProfileSidebarMode:),
            ));
        }
        if space::has_several_profiles() {
            let profile = NSMenu::new(mtm);
            profile.addItem(&item(tr!("menu-edit-profile"), sel!(editProfile:)));
            profile.addItem(&item(tr!("menu-delete-profile"), sel!(deleteProfile:)));
            let parent = menu_item(mtm, &tr!("spaces-profile-menu"), None, "");
            parent.setSubmenu(Some(&profile));
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            menu.addItem(&parent);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&item(tr!("menu-delete-space"), sel!(deleteSpace:)));
        menu
    }

    /// A header click makes its space current.
    pub(crate) fn space_header_pressed(&self, view: &SpaceHeaderView) -> bool {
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
        self.switch_space(&id);
        true
    }

    pub(crate) fn toggle_space_collapse(&self, space: &SpaceId) {
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let collapsed = tabs.is_collapsed(space);
            tabs.set_collapsed(space, !collapsed);
        }
        self.refresh_tab_list();
        crate::app::save_all_sessions();
    }

    /// Rebuilds the sidebar as space headers followed by their tab rows; rows follow the order of `tabs`.
    pub(crate) fn arrange_tab_list(&self, tab_list: &NSStackView) {
        let ivars = self.ivars();
        self.begin_site_stacks();
        let entries = self.sidebar_rows(true);
        let restore = if self.is_private() {
            None
        } else {
            self.list_position_to_restore()
        };
        if !self.is_private() {
            self.refresh_space_headers();
        }
        let text_alpha = if ivars.sidebar_compact.get() {
            0.0
        } else {
            1.0
        };
        let tabs = ivars.tabs.borrow();
        let rows = ivars.tab_rows.borrow();
        let row_of = |id: TabId| tabs.iter().zip(rows.iter()).find(|(t, _)| t.id == id);
        let mut order: Vec<Retained<NSView>> = Vec::new();
        if !self.is_private() {
            order.push(self.refresh_profile_header(tab_list));
        }
        let mut keep_folders = Vec::new();
        let mut keep_stacks = Vec::new();
        let mut split_shown = false;
        for entry in &entries {
            match entry {
                SidebarRow::Space { space, hidden } => {
                    let headers = ivars.space_headers.borrow();
                    if let Some(header) = headers.iter().find(|h| h.id == *space) {
                        header.view.setHidden(*hidden);
                        order.push(Retained::into_super(Retained::into_super(
                            header.view.clone(),
                        )));
                    }
                }
                SidebarRow::Folder {
                    space: Some(space),
                    folder,
                    hidden,
                } => {
                    let folders = tab_groups::folders(Some(space));
                    if let Some(folder) = folders.iter().find(|f| f.id == *folder) {
                        let header = self.folder_header(tab_list, space, folder, text_alpha);
                        header.setHidden(*hidden);
                        order.push(Retained::into_super(Retained::into_super(header)));
                        keep_folders.push((space.clone(), folder.id.clone()));
                    }
                }
                SidebarRow::Folder { space: None, .. } => {}
                SidebarRow::Group {
                    space,
                    host,
                    members,
                    collapsed,
                    hidden,
                } => {
                    let members: Vec<&Tab> = members
                        .iter()
                        .filter_map(|id| row_of(*id).map(|(t, _)| t))
                        .collect();
                    if let Some(header) =
                        self.group_header(tab_list, space, host, &members, *collapsed, text_alpha)
                    {
                        header.setHidden(*hidden);
                        order.push(Retained::into_super(Retained::into_super(header)));
                    }
                    keep_stacks.push((space.clone(), host.clone()));
                }
                SidebarRow::Tab { id, hidden } => {
                    if let Some(entry) = row_of(*id) {
                        self.push_tab_row(&mut order, entry, *hidden, &mut split_shown);
                    }
                }
            }
        }
        drop((tabs, rows));
        self.prune_folder_headers(&keep_folders);
        self.prune_stack_headers(&keep_stacks);
        self.refresh_split_group(split_shown);
        set_arranged(tab_list, &order);
        if !self.is_private() {
            self.space_header_gaps(tab_list, &order);
        }
        if let Some(y) = restore {
            self.scroll_list_to(y);
        }
    }

    fn refresh_space_headers(&self) {
        let spaces = space::all();
        self.sync_space_headers(&spaces);
        let all_spaces = self.shows_all_spaces();
        let current = self.listed_space();
        let headers = self.ivars().space_headers.borrow();
        for (index, (space, header)) in spaces.iter().zip(headers.iter()).enumerate() {
            let role = if all_spaces {
                HeaderRole::Listed {
                    current: current.as_ref() == Some(&space.id),
                }
            } else {
                HeaderRole::Only
            };
            self.refresh_space_header(header, space, index, role);
        }
    }

    /// Shown above the spaces in the all-spaces view while there are several profiles, except in
    /// the narrow sidebar; hidden, it takes no room.
    fn refresh_profile_header(&self, tab_list: &NSStackView) -> Retained<NSView> {
        let header = self
            .ivars()
            .profile_header
            .get_or_init(|| self.make_profile_header(tab_list));
        let listed = self.listed_space().and_then(|id| space::get(&id));
        let shown = self.shows_all_spaces()
            && space::has_several_profiles()
            && !self.ivars().sidebar_compact.get();
        header.view.setHidden(!shown);
        if let Some(listed) = listed.filter(|_| shown) {
            let name = space::profile_name(&listed.profile);
            header.title.setStringValue(&NSString::from_str(&name));
            header.view.setToolTip(Some(&NSString::from_str(&name)));
            header
                .view
                .setAccessibilityLabel(Some(&NSString::from_str(&tr!(
                    "spaces-profile-header-accessibility",
                    name = name.as_str()
                ))));
            let first = space::all()
                .iter()
                .position(|s| s.profile == listed.profile)
                .unwrap_or(0);
            // SAFETY: The header retains the menu; item targets reference the controller weakly.
            unsafe {
                header.view.setMenu(Some(&self.profile_context_menu(first)));
            }
        }
        header.view.clone()
    }

    fn make_profile_header(&self, tab_list: &NSStackView) -> ProfileHeader {
        let mtm = self.mtm();
        let view = NSView::new(mtm);
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::new(), mtm);
        // SAFETY: Reads a constant defined by AppKit.
        let weight = unsafe { NSFontWeightSemibold };
        title.setFont(Some(&NSFont::systemFontOfSize_weight(
            NSFont::systemFontSize(),
            weight,
        )));
        title.setTextColor(Some(&NSColor::labelColor()));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        title.setAccessibilityElement(false);
        view.setAccessibilityElement(true);
        // SAFETY: Reads a constant defined by AppKit.
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityHeadingRole }));
        view.addSubview(&title);
        tab_list.addArrangedSubview(&view);
        for constraint in [
            view.heightAnchor()
                .constraintEqualToConstant(SPACE_HEADER_HEIGHT),
            view.widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&view.leadingAnchor(), HEADER_LEADING),
            title
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&view.trailingAnchor(), -8.0),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&view.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        ProfileHeader { view, title }
    }

    /// Before scrolling to the first listed space's header, shows the profile header above it.
    pub(crate) fn reveal_profile_header_above(&self, space: &SpaceId) {
        let Some(header) = self.ivars().profile_header.get() else {
            return;
        };
        let first = self
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .find(|h| !h.view.isHidden())
            .map(|h| h.id.clone());
        if !header.view.isHidden() && first.as_ref() == Some(space) {
            header.view.scrollRectToVisible(header.view.bounds());
        }
    }

    fn space_header_gaps(&self, tab_list: &NSStackView, order: &[Retained<NSView>]) {
        let headers = self.ivars().space_headers.borrow();
        let listed = headers.iter().filter(|h| !h.view.isHidden());
        for (index, header) in listed.enumerate() {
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

    /// Updates the marks the narrow sidebar shows by the headers' initials.
    pub(crate) fn refresh_space_header_marks(&self) {
        for header in self.ivars().space_headers.borrow().iter() {
            super::tab_activity::show_dot(&header.initial_mark, self.initial_mark(&header.id));
            super::tab_activity::show_dot(&header.busy, self.space_dot(&header.id));
        }
    }

    /// Only in the narrow sidebar, where the row of dots is gone.
    fn initial_mark(&self, space: &SpaceId) -> super::tab_activity::Dot {
        if self.ivars().sidebar_compact.get() {
            self.space_mark(space)
        } else {
            super::tab_activity::Dot::Hidden
        }
    }

    /// The names and buttons fade to `alpha` and the initials the other way.
    pub(crate) fn set_space_header_text_alpha(&self, alpha: f64) {
        for header in self.ivars().space_headers.borrow().iter() {
            header.initial.setAlphaValue(1.0 - alpha);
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

    /// The New Space sheet with `profile` chosen, else the current space's.
    pub(crate) fn present_new_space(&self, profile: Option<ProfileId>) {
        let profile = profile
            .or_else(|| {
                self.current_space()
                    .and_then(|space| space::profile_of(&space))
            })
            .or_else(|| space::profiles().into_iter().next());
        self.present_editor(Edited::NewSpace { profile });
    }

    pub(crate) fn present_edit_space(&self, space: &Space) {
        self.present_editor(Edited::Space(space.clone()));
    }

    pub(crate) fn present_edit_profile(&self, profile: &ProfileId) {
        if let Some(profile) = space::profile(profile) {
            self.present_editor(Edited::Profile(profile));
        }
    }

    pub(crate) fn show_working_folder_of(&self, space: &SpaceId) {
        let Some(folder) = crate::window::terminals::prepare_space_folder(space) else {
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

    /// The New Space, Edit Space or Edit Profile sheet. Changes are applied only with non-empty
    /// names and accepted keys.
    fn present_editor(&self, edited: Edited) {
        let mtm = self.mtm();
        let several = space::has_several_profiles();
        let (title, confirm, description) = match &edited {
            Edited::NewSpace { .. } => (
                tr!("spaces-new-title"),
                tr!("spaces-create"),
                Some(tr!("spaces-editor-description")),
            ),
            Edited::Space(_) => (
                tr!("spaces-edit-title"),
                tr!("spaces-save"),
                several.then(|| tr!("spaces-editor-description")),
            ),
            Edited::Profile(profile) => {
                let names: Vec<String> = space::spaces_of(&profile.id)
                    .into_iter()
                    .map(|s| s.name)
                    .collect();
                (
                    tr!("spaces-profile-edit-title"),
                    tr!("spaces-save"),
                    Some(tr!(
                        "spaces-profile-editor-description",
                        spaces = space::list_text(&names)
                    )),
                )
            }
        };
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Informational);
        alert.setMessageText(&NSString::from_str(&title));
        if let Some(description) = description {
            alert.setInformativeText(&NSString::from_str(&description));
        }
        let confirm = alert.addButtonWithTitle(&NSString::from_str(&confirm));
        alert
            .addButtonWithTitle(&NSString::from_str(&tr!("spaces-cancel")))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));

        let EditorParts {
            rows,
            popup,
            profile_fields,
            space_fields,
            new_tab_agent,
        } = self.editor_parts(&edited, several);
        let form = Form::new(mtm, rows);
        form.arrange(matches!(edited, Edited::NewSpace { profile: None }));
        alert.setAccessoryView(Some(&form.view));
        alert.layout();
        let first = match (&edited, &profile_fields, &space_fields) {
            (Edited::Profile(_), Some(fields), _) | (_, _, Some(fields)) => fields.name.clone(),
            _ => return,
        };
        alert.window().setInitialFirstResponder(Some(&first));
        let editor = Editor {
            alert: Weak::from_retained(&alert),
            confirm: Weak::from_retained(&confirm),
            edited,
            space_fields,
            profile_fields,
            popup,
            new_tab_agent,
            form,
        };
        editor.refresh();
        EDITORS.with_borrow_mut(|editors| editors.push(editor));

        let this = self.retain();
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let Some(editor) = take_editor(&confirm) else {
                return;
            };
            if response != NSAlertFirstButtonReturn || !editor.accepted() {
                return;
            }
            this.apply_editor(&editor);
        });
    }

    /// The rows of an editor sheet for `edited`, with the controls read when it closes.
    fn editor_parts(&self, edited: &Edited, several: bool) -> EditorParts {
        let mtm = self.mtm();
        let mut rows = Vec::new();
        let mut popup = None;
        let mut profile_fields = None;
        let mut space_fields = None;
        let mut new_tab_agent = None;
        match edited {
            Edited::NewSpace { profile } => {
                let choice = self.profile_popup(profile.as_ref());
                rows.push(FormRow::new(
                    mtm,
                    &tr!("spaces-profile-label"),
                    &choice,
                    RowKind::Popup,
                ));
                popup = Some(choice);
                let fields = self.named_key_fields("", "", &tr!("spaces-profile-name-placeholder"));
                push_named_key(
                    &mut rows,
                    &fields,
                    [
                        tr!("spaces-profile-name-label"),
                        tr!("spaces-profile-key-label"),
                    ],
                    &tr!("spaces-profile-key-note"),
                    true,
                );
                profile_fields = Some(fields);
            }
            Edited::Space(space) if several => {
                let name = NSTextField::labelWithString(
                    &NSString::from_str(&space::profile_name(&space.profile)),
                    mtm,
                );
                name.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                rows.push(FormRow::new(
                    mtm,
                    &tr!("spaces-profile-label"),
                    &name,
                    RowKind::Text,
                ));
            }
            Edited::Space(_) => {}
            Edited::Profile(profile) => {
                let fields = self.named_key_fields(&profile.name, &profile.key, "");
                push_named_key(
                    &mut rows,
                    &fields,
                    [tr!("spaces-editor-name"), tr!("spaces-editor-key")],
                    &tr!("spaces-profile-key-note"),
                    false,
                );
                profile_fields = Some(fields);
            }
        }
        let new_space = matches!(edited, Edited::NewSpace { .. });
        let space = match edited {
            Edited::Space(space) => Some(space),
            _ => None,
        };
        if new_space || space.is_some() {
            let (name, key) = space.map_or_default(|s| (s.name.clone(), s.key.clone()));
            let mut fields =
                self.named_key_fields(&name, &key, &tr!("spaces-editor-name-placeholder"));
            fields.key_follows_name = new_space;
            push_named_key(
                &mut rows,
                &fields,
                [tr!("spaces-editor-name"), tr!("spaces-editor-key")],
                &tr!("spaces-editor-key-note"),
                false,
            );
            space_fields = Some(fields);
            let choice = new_tab_choice_popup(
                mtm,
                space.map_or_default(|s| s.new_tab_agent),
                super::settings::new_tab_opens_agent(),
            );
            rows.push(FormRow::new(
                mtm,
                &tr!("spaces-editor-new-tab-agent"),
                &choice,
                RowKind::Popup,
            ));
            new_tab_agent = Some(choice);
        }
        EditorParts {
            rows,
            popup,
            profile_fields,
            space_fields,
            new_tab_agent,
        }
    }

    /// Saves what a confirmed editor sheet holds.
    fn apply_editor(&self, editor: &Editor) {
        match &editor.edited {
            Edited::NewSpace { profile } => {
                let Some(fields) = &editor.space_fields else {
                    return;
                };
                let target = match (profile, &editor.profile_fields) {
                    (Some(profile), _) => NewSpaceProfile::Existing(profile.clone()),
                    (None, Some(new)) => NewSpaceProfile::New {
                        name: new.name(),
                        key: new.key(),
                    },
                    (None, None) => return,
                };
                let new_tab_agent = editor.new_tab_agent_choice();
                match space::add(target, &fields.name(), &fields.key(), new_tab_agent) {
                    Ok(created) => {
                        spaces_changed();
                        self.new_tab_in_space(&created);
                    }
                    Err(error) => eprintln!("noctis: could not add the space: {error:?}"),
                }
            }
            Edited::Space(original) => {
                let Some(fields) = &editor.space_fields else {
                    return;
                };
                let _ = space::update(&Space {
                    name: fields.name(),
                    new_tab_agent: editor.new_tab_agent_choice(),
                    ..original.clone()
                });
                let key = fields.key();
                if key != original.key {
                    let owner = crate::user_profile::KeyOwner::Space(&original.id);
                    if let Err(error) = crate::user_profile::change_key(&owner, &key) {
                        self.show_key_change_error(&error);
                    }
                }
                spaces_changed();
            }
            Edited::Profile(original) => {
                let Some(fields) = &editor.profile_fields else {
                    return;
                };
                let name = fields.name();
                if name != original.name {
                    let _ = space::rename_profile(&original.id, &name);
                }
                let key = fields.key();
                if key != original.key {
                    let owner = crate::user_profile::KeyOwner::Profile(&original.id);
                    if let Err(error) = crate::user_profile::change_key(&owner, &key) {
                        self.show_key_change_error(&error);
                    }
                }
                spaces_changed();
            }
        }
    }

    /// The New Space sheet's profile choice: every profile, then New Profile.
    fn profile_popup(&self, selected: Option<&ProfileId>) -> Retained<NSPopUpButton> {
        let mtm = self.mtm();
        let popup = NSPopUpButton::new(mtm);
        let profiles = space::all_profiles();
        for (index, profile) in profiles.iter().enumerate() {
            crate::cocoa::add_popup_item(&popup, &profile.name);
            if let Some(item) = popup.lastItem() {
                item.setTag(isize::try_from(index).unwrap_or(isize::MAX));
            }
        }
        if let Some(menu) = popup.menu() {
            menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
        }
        crate::cocoa::add_popup_item(&popup, &tr!("spaces-new-profile"));
        if let Some(item) = popup.lastItem() {
            item.setTag(NEW_PROFILE_TAG);
        }
        let index = selected
            .and_then(|id| profiles.iter().position(|p| p.id == *id))
            .map_or(NEW_PROFILE_TAG, |i| isize::try_from(i).unwrap_or(0));
        popup.selectItemWithTag(index);
        popup.set_target_action(self, sel!(spaceEditorProfileChanged:));
        popup
    }

    /// Name and key fields of an editor sheet; their text changes reach `editor_text_changed`.
    fn named_key_fields(&self, name: &str, key: &str, placeholder: &str) -> NamedKey {
        let mtm = self.mtm();
        let name = NSTextField::textFieldWithString(&NSString::from_str(name), mtm);
        if !placeholder.is_empty() {
            name.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        }
        let key = NSTextField::textFieldWithString(&NSString::from_str(key), mtm);
        // SAFETY: The controller outlives its sheets; the delegate is weak.
        unsafe {
            name.setDelegate(Some(ProtocolObject::from_ref(self)));
            key.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        let note = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
        note.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        NamedKey {
            name,
            key,
            note,
            key_follows_name: true,
        }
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
        let description = if space::is_last_of_profile(&target.id) {
            tr!(
                "spaces-delete-description",
                profile = space::profile_name(&target.profile)
            )
        } else {
            tr!("spaces-delete-description-keep-data")
        };
        let title = tr!("spaces-delete-title", name = target.name.as_str());
        let mtm = self.mtm();
        self.confirm_deletion(&title, &description, move || delete_space(mtm, &target));
    }

    /// After confirmation, deletes the profile with all its spaces and data. The last profile
    /// cannot be deleted.
    pub(crate) fn confirm_delete_profile(&self, profile: &ProfileId) {
        let Some(profile) = space::profile(profile) else {
            return;
        };
        if !space::has_several_profiles() {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(&tr!("spaces-profile-delete-last")));
            self.present_alert_sheet(&alert, |_| {});
            return;
        }
        let names: Vec<String> = space::spaces_of(&profile.id)
            .into_iter()
            .map(|s| s.name)
            .collect();
        let title = tr!("spaces-profile-delete-title", name = profile.name.as_str());
        let description = tr!(
            "spaces-profile-delete-description",
            spaces = space::list_text(&names),
            count = names.len()
        );
        let mtm = self.mtm();
        self.confirm_deletion(&title, &description, move || {
            delete_profile(mtm, &profile.id);
        });
    }

    /// A warning sheet with Delete and Cancel, where Cancel is the default.
    fn confirm_deletion(&self, title: &str, description: &str, delete: impl FnOnce() + 'static) {
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(description));
        let delete_button = alert.addButtonWithTitle(&NSString::from_str(&tr!("spaces-delete")));
        let cancel = alert.addButtonWithTitle(&NSString::from_str(&tr!("spaces-cancel")));
        let escape = crate::ui::cancel_by_default(&alert, &delete_button, &cancel);
        let delete = Cell::new(Some(delete));
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            let _ = &escape;
            if response == NSAlertFirstButtonReturn
                && let Some(delete) = delete.take()
            {
                delete();
            }
        });
    }

    /// Closes the tabs of space `id`, first moving to `fallback` if given; a window left without
    /// a selected tab shows a new tab page.
    fn remove_space_tabs(&self, id: &SpaceId, fallback: Option<&SpaceId>) {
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
        if let Some(fallback) = fallback {
            self.switch_space(fallback);
        }
        for id in doomed {
            if let Some((_, tab)) = self.take_tab(id) {
                self.release_tab(&tab, Teardown::Closed);
            }
        }
        if self.active_tab().is_none() {
            self.open_space_page();
        }
        self.sync_tab_panels();
        self.refresh_tab_list();
    }
}

/// Makes `order` the stack's arranged views, if it is not already.
fn set_arranged(stack: &NSStackView, order: &[Retained<NSView>]) {
    let current = stack.arrangedSubviews();
    let same = current.len() == order.len()
        && current
            .iter()
            .zip(order.iter())
            .all(|(a, b)| is_same_object(&*a, &**b));
    if !same {
        for view in &current {
            stack.removeArrangedSubview(&view);
        }
        for view in order {
            stack.addArrangedSubview(view);
        }
    }
}

/// A header's initial and the mark beside it, hidden until the sidebar narrows.
fn add_header_initial(content: &NSView) -> (Retained<NSTextField>, Retained<NSBox>) {
    let initial = NSTextField::labelWithString(&NSString::new(), content.mtm());
    // SAFETY: Reads a constant defined by AppKit.
    let weight = unsafe { NSFontWeightSemibold };
    initial.setFont(Some(&NSFont::systemFontOfSize_weight(
        INITIAL_FONT_SIZE,
        weight,
    )));
    initial.setAlignment(objc2_app_kit::NSTextAlignment::Center);
    initial.setLineBreakMode(NSLineBreakMode::ByClipping);
    initial.setTranslatesAutoresizingMaskIntoConstraints(false);
    initial.setAccessibilityElement(false);
    initial.setAlphaValue(0.0);
    content.addSubview(&initial);
    // Where tab rows have their favicons, so it stays centered in the narrow sidebar.
    for constraint in [
        initial
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), HEADER_LEADING),
        initial
            .centerYAnchor()
            .constraintEqualToAnchor(&content.centerYAnchor()),
        initial
            .widthAnchor()
            .constraintEqualToConstant(FAVICON_SIZE),
    ] {
        constraint.setActive(true);
    }
    let mark = super::tab_activity::make_corner_dot(content, &initial);
    (initial, mark)
}

/// Choices of a new tab setting for a space, in `NewTabChoice::ALL` order, with `choice` selected;
/// the first names what the app-wide setting (`app_wide`) does.
fn new_tab_choice_popup(
    mtm: MainThreadMarker,
    choice: NewTabChoice,
    app_wide: bool,
) -> Retained<NSPopUpButton> {
    let popup = NSPopUpButton::new(mtm);
    let app_wide = if app_wide { "open" } else { "dont-open" };
    for option in NewTabChoice::ALL {
        let title = match option {
            NewTabChoice::Default => tr!("spaces-new-tab-default", setting = app_wide),
            NewTabChoice::Open => tr!("spaces-new-tab-open"),
            NewTabChoice::DontOpen => tr!("spaces-new-tab-dont-open"),
        };
        crate::cocoa::add_popup_item(&popup, &title);
    }
    let index = NewTabChoice::ALL
        .iter()
        .position(|c| *c == choice)
        .unwrap_or(0);
    popup.selectItemAtIndex(isize::try_from(index).unwrap_or(0));
    popup
}

/// The first user-perceived character of `name` (a whole emoji or a letter with its marks).
fn first_character(name: &str) -> String {
    let name = NSString::from_str(name.trim());
    if name.length() == 0 {
        return String::new();
    }
    let range = name.rangeOfComposedCharacterSequenceAtIndex(0);
    name.substringWithRange(range).to_string()
}

/// Adds rows for `fields` labeled `labels` (name, key), with `note` under the key field.
fn push_named_key(
    rows: &mut Vec<FormRow>,
    fields: &NamedKey,
    labels: [String; 2],
    note: &str,
    for_new_profile: bool,
) {
    let mtm = fields.name.mtm();
    let note_height = note_height(&fields.note, note);
    let [name, key] = labels;
    rows.push(FormRow {
        for_new_profile,
        ..FormRow::new(mtm, &name, &fields.name, RowKind::Field)
    });
    rows.push(FormRow {
        for_new_profile,
        note: Some((fields.note.clone(), note_height)),
        ..FormRow::new(mtm, &key, &fields.key, RowKind::Field)
    });
}

pub(crate) fn spaces_changed() {
    if let Some(mtm) = MainThreadMarker::new() {
        crate::menu::refresh_space_menu(mtm);
    }
    for controller in all_controllers() {
        controller.end_space_slide();
        controller.sync_spaces();
        controller.refresh_tab_list();
    }
    library::spaces_changed();
    crate::site_permissions_window::spaces_changed();
    super::agent_client_settings::refresh();
    crate::app::save_all_sessions();
}

/// Deletes a profile and its spaces, with everything that belongs to them, as [`delete_space`]
/// does for one space.
fn delete_profile(mtm: MainThreadMarker, profile: &ProfileId) {
    let spaces: Vec<SpaceId> = space::spaces_of(profile)
        .into_iter()
        .map(|s| s.id)
        .collect();
    if !space::has_several_profiles() {
        return;
    }
    for controller in all_controllers() {
        let fallback = controller.space_after_removal(&spaces);
        for space in &spaces {
            controller.discard_terminals(space);
            controller.remove_space_tabs(space, fallback.as_ref());
        }
    }
    let Some(removed) = space::remove_profile(profile) else {
        return;
    };
    for space in &removed.spaces {
        library::space_removed(&space.id, profile);
        super::recently_closed::forget(Some(&space.id));
        crate::user_profile::remove_space(&space.id);
    }
    super::recipes::recipes_changed();
    crate::user_profile::remove_profile(mtm, profile);
    spaces_changed();
}

/// Deletes a space: closes its tabs and removes what belongs to it. A profile left without spaces
/// goes too, with its site data, history and bookmarks.
///
/// Tabs and terminals close while the space is still registered, so what they save on closing goes
/// to its own profile and is deleted with it; later writes find no profile and are dropped.
fn delete_space(mtm: MainThreadMarker, target: &Space) {
    if space::all().len() < 2 {
        return;
    }
    let removed = [target.id.clone()];
    for controller in all_controllers() {
        let fallback = controller.space_after_removal(&removed);
        controller.discard_terminals(&target.id);
        controller.remove_space_tabs(&target.id, fallback.as_ref());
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

/// The height a note under a key field needs with `text`: its height at the field width plus the
/// gap to the next row (the text's length varies by language).
fn note_height(note: &NSTextField, text: &str) -> f64 {
    note.setStringValue(&NSString::from_str(text));
    let bounds = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(EDITOR_FIELD_WIDTH, f64::MAX),
    );
    let text_height = note
        .cell()
        .map_or(0.0, |cell| cell.cellSizeForBounds(bounds).height);
    text_height.ceil() + EDITOR_KEY_NOTE_GAP
}

/// Adds `groups` of (title, action) items to `menu`, separated by lines, each item tagged with `tag`.
pub(super) fn add_groups(
    menu: &NSMenu,
    target: &WindowController,
    groups: &[Vec<(String, Sel)>],
    tag: Option<isize>,
) {
    let mtm = target.mtm();
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        for (title, action) in group {
            let item = menu_item(mtm, title, None, "");
            item.set_target_action(target, *action);
            if let Some(tag) = tag {
                item.setTag(tag);
            }
            menu.addItem(&item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::first_character;

    #[test]
    fn the_initial_is_a_whole_character() {
        assert_eq!(first_character("Work"), "W");
        assert_eq!(first_character(" 仕事"), "仕");
        assert_eq!(first_character("e\u{301}cole"), "e\u{301}");
        assert_eq!(first_character("👩‍💻 Code"), "👩‍💻");
        assert_eq!(first_character("🇯🇵"), "🇯🇵");
        assert_eq!(first_character(""), "");
    }
}
