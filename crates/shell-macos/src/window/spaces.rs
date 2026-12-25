// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Space headers in the sidebar, and creating, editing and deleting spaces.

use std::cell::{Cell, RefCell};

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAlert, NSAlertFirstButtonReturn, NSAlertStyle,
    NSBox, NSBoxType, NSButton, NSColor, NSControl, NSEvent, NSEventModifierFlags, NSFont,
    NSFontWeightSemibold, NSImageSymbolConfiguration, NSImageView, NSLayoutConstraintOrientation,
    NSLineBreakMode, NSMenu, NSMenuItem, NSModalResponse, NSPopUpButton, NSResponder, NSStackView,
    NSStackViewSpacingUseDefault, NSTextField, NSTitlePosition, NSView, NSWorkspace,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};

use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::library;
use crate::space::{
    self, NewSpaceProfile, NewTabChoice, Profile, ProfileId, Scope, Space, SpaceId,
};
use crate::ui::hover::{pointer_over, track_hover};
use crate::ui::row;
use crate::ui::tokens::{color, radius, spacing, text};
use crate::ui::{is_same_object, symbol_image};
use crate::window::sidebar::FAVICON_SIZE;
use crate::window::tabs::Teardown;
use crate::window::{Tab, tab_groups};
use crate::window::{TabId, WindowController, all_controllers, controller_for_view};
use noctis_core::sidebar_rows::Row as SidebarRow;

/// Height of a space header.
pub(crate) const SPACE_HEADER_HEIGHT: f64 = 28.0;

/// Spacing after the view before the first listed header.
const FIRST_HEADER_TOP_GAP: f64 = spacing::TIGHT;
/// Spacing above a header after the rows of the space before it, which sets the spaces apart.
const SPACE_GAP: f64 = spacing::SECTION;
/// Spacing above a header right after a collapsed space's header.
const COLLAPSED_SPACE_GAP: f64 = spacing::SMALL;
/// From the header's leading edge to its name, and to its initial in the narrow sidebar.
pub(crate) const HEADER_LEADING: f64 = super::sidebar::TAB_ICON_LEADING;
/// The chevron's symbol size, which matches the name's size.
const CHEVRON_SYMBOL_SIZE: f64 = 9.0;
/// Between the name and the chevron.
const CHEVRON_GAP: f64 = spacing::SMALL;
/// From the chevron to the dot, the least room left between them.
const DOT_GAP: f64 = spacing::STANDARD;
/// From the header's trailing edge to the center of its dot: where tab rows center theirs.
const DOT_CENTER_TRAILING: f64 = 16.0;
/// How far the pointer may move between press and release for the press to count as a click.
const CLICK_SLOP: f64 = 4.0;

/// Width of input fields in the create/edit sheets.
const EDITOR_FIELD_WIDTH: f64 = 220.0;

/// Minimum width of field labels in the create/edit sheets (wider labels widen the column).
const EDITOR_LABEL_WIDTH: f64 = 70.0;

/// Row height in the create/edit sheets.
const EDITOR_ROW_HEIGHT: f64 = 30.0;

/// Space between the note under a key field and the next row.
const EDITOR_KEY_NOTE_GAP: f64 = spacing::SMALL;

/// Size of the "?" button beside a key field, and its distance from the field.
const EDITOR_HELP_SIZE: f64 = 16.0;
const EDITOR_HELP_GAP: f64 = spacing::STANDARD;

/// Tag of the New Profile item in the profile pop-up of the New Space sheet.
const NEW_PROFILE_TAG: isize = -1;

/// Name and key fields; while creating, the key follows the name until the key is edited.
struct NamedKey {
    name: Retained<NSTextField>,
    key: Retained<NSTextField>,
    /// A problem with the key, under its field; hidden while there is none.
    note: Retained<NSTextField>,
    /// The "?" beside the key field, explaining keys.
    help: Retained<NSButton>,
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

    /// Shows `problem` in red under the key field; nothing while the key is empty.
    fn show(&self, problem: Option<&String>) {
        let problem = problem.filter(|_| !self.key.stringValue().is_empty());
        self.note
            .setStringValue(&NSString::from_str(problem.map_or("", String::as_str)));
        crate::ui::field::set_error(&self.key, problem.is_some());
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
        } else if let Some(message) = space::key_problem_message(key) {
            Some(message)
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
        } else if let Some(message) = space::key_problem_message(key) {
            Some(message)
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

    /// Updates the key problems and the confirm button; returns whether the form's height changed,
    /// so the sheet needs laying out again.
    fn refresh(&self) -> bool {
        if let Some(fields) = &self.space_fields {
            let problem = self.space_key_problem(&fields.key());
            fields.show(problem.as_ref());
        }
        if let Some(fields) = &self.profile_fields {
            let problem = self.profile_key_problem(&fields.key());
            fields.show(problem.as_ref());
        }
        if let Some(button) = self.confirm.load() {
            button.setEnabled(self.accepted());
        }
        self.form
            .arrange(matches!(self.edited, Edited::NewSpace { profile: None }))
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
    /// A note under the control, taking room only while it has text.
    note: Option<Retained<NSTextField>>,
    /// A button right of the control.
    accessory: Option<Retained<NSButton>>,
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
            accessory: None,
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
            if let Some(note) = &row.note {
                view.addSubview(note);
            }
            if let Some(accessory) = &row.accessory {
                view.addSubview(accessory);
            }
        }
        Form {
            view,
            rows,
            label_width,
        }
    }

    /// Places the rows, hiding those for a new profile unless `new_profile`, and sizes the form;
    /// returns whether its height changed.
    fn arrange(&self, new_profile: bool) -> bool {
        let shown = |row: &FormRow| !row.for_new_profile || new_profile;
        let note_height = |row: &FormRow| row.note.as_ref().map_or(0.0, |note| note_height(note));
        let height: f64 = self
            .rows
            .iter()
            .filter(|row| shown(row))
            .map(|row| EDITOR_ROW_HEIGHT + note_height(row))
            .sum();
        let field_x = self.label_width + 8.0;
        let width = field_x + EDITOR_FIELD_WIDTH + EDITOR_HELP_GAP + EDITOR_HELP_SIZE;
        let changed = (self.view.frame().size.height - height).abs() > f64::EPSILON;
        self.view.setFrameSize(NSSize::new(width, height));
        let mut top = height;
        for row in &self.rows {
            let visible = shown(row);
            row.label.setHidden(!visible);
            row.control.setHidden(!visible);
            let note = row.note.as_ref().map(|note| (note, note_height(row)));
            if let Some((note, height)) = note {
                note.setHidden(!visible || height == 0.0);
            }
            if let Some(accessory) = &row.accessory {
                accessory.setHidden(!visible);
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
            if let Some(accessory) = &row.accessory {
                accessory.setFrame(NSRect::new(
                    NSPoint::new(
                        field_x + EDITOR_FIELD_WIDTH + EDITOR_HELP_GAP,
                        y + (height - EDITOR_HELP_SIZE) / 2.0,
                    ),
                    NSSize::new(EDITOR_HELP_SIZE, EDITOR_HELP_SIZE),
                ));
            }
            top -= EDITOR_ROW_HEIGHT;
            if let Some((note, note_height)) = note.filter(|(_, h)| *h > 0.0) {
                note.setFrame(NSRect::new(
                    NSPoint::new(field_x, y - note_height),
                    NSSize::new(EDITOR_FIELD_WIDTH, note_height - 2.0),
                ));
                top -= note_height;
            }
        }
        changed
    }
}

thread_local! {
    /// One per open create/edit sheet (each window can show one).
    static EDITORS: RefCell<Vec<Editor>> = const { RefCell::new(Vec::new()) };
}

/// Called on text changes in controls of a window's sheets; updates the create/edit sheet whose
/// name or key field is `control`.
pub(super) fn editor_text_changed(control: &NSControl) {
    let resized: Vec<Retained<NSAlert>> = EDITORS.with_borrow_mut(|editors| {
        let mut resized = Vec::new();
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
            if changed && editor.refresh() {
                resized.extend(editor.alert.load());
            }
        }
        resized
    });
    // Laid out outside the borrow, as AppKit may report text changes while doing so.
    for alert in resized {
        alert.layout();
    }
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
    /// A space's header. Its ivar is where a press began, so a press that moves does not count
    /// as a click.
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSpaceHeaderView"]
    #[ivars = Cell<Option<NSPoint>>]
    pub(crate) struct SpaceHeaderView;

    impl SpaceHeaderView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls the superclass hitTest: with the same argument; it returns a view or nil.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let moved = self.ivars().get().is_some_and(|start| {
                let end = event.locationInWindow();
                (end.x - start.x).hypot(end.y - start.y) > CLICK_SLOP
            });
            if !moved
                && pointer_over(self)
                && let Some(app) = controller_for_view(self)
            {
                app.space_header_pressed(self);
            }
        }

        /// A header that can be dragged follows the press to its end here; others get
        /// `mouseUp:`, which is not delivered unless `mouseDown:` is handled.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().set(Some(event.locationInWindow()));
            let control = event.modifierFlags().contains(NSEventModifierFlags::Control);
            if !control && let Some(app) = controller_for_view(self) {
                app.press_space_header(self, event);
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }

        #[unsafe(method(didCloseMenu:withEvent:))]
        fn did_close_menu(&self, _menu: &NSMenu, _event: Option<&NSEvent>) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }

        /// Accessibility press (e.g. VoiceOver) acts like a click.
        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            controller_for_view(self).is_some_and(|app| app.space_header_pressed(self))
        }

        /// VoiceOver's Show Menu opens the context menu below the header.
        #[unsafe(method(accessibilityPerformShowMenu))]
        fn accessibility_perform_show_menu(&self) -> bool {
            let menu = self.menu();
            if let Some(menu) = &menu {
                let below = if self.isFlipped() {
                    NSPoint::new(0.0, self.bounds().size.height)
                } else {
                    NSPoint::new(0.0, 0.0)
                };
                menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(self));
                if let Some(app) = controller_for_view(self) {
                    app.refresh_sidebar_hover();
                }
            }
            menu.is_some()
        }
    }
);

/// What clicking a space's header does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeaderPress {
    /// The one space the sidebar lists.
    Nothing,
    /// Collapses or expands the space's tabs (the all-spaces view, at any sidebar width).
    Collapse,
}

/// How a space's header is shown.
#[derive(Clone, Copy)]
enum HeaderRole {
    /// The one space the sidebar lists: named with its profile, without a collapse button.
    Only,
    /// One of the profile's spaces: collapsible, and emphasized when current.
    Listed { current: bool },
}

pub(crate) struct SpaceHeader {
    pub(crate) id: SpaceId,
    pub(crate) view: Retained<SpaceHeaderView>,
    /// The name's first character, shown instead of the name in the narrow sidebar.
    initial: Retained<NSTextField>,
    /// The space's mark next to `initial`, in the narrow sidebar.
    initial_mark: Retained<NSBox>,
    title: Retained<NSTextField>,
    /// Shows whether the space's tabs are collapsed; only in the all-spaces view.
    chevron: Retained<NSImageView>,
    /// Blinking yellow dot shown while the space's terminal is running.
    busy: Retained<NSBox>,
    press: Cell<HeaderPress>,
    _menu: crate::ui::live_menu::LiveMenu,
}

impl SpaceHeader {
    /// Whether the header can be dragged to reorder its space: it is one of the spaces the
    /// all-spaces view lists.
    pub(crate) fn drags(&self) -> bool {
        self.press.get() != HeaderPress::Nothing
    }

    pub(crate) fn refresh_hover(&self) {
        let clickable = self.press.get() == HeaderPress::Collapse;
        let hovered = clickable && pointer_over(&self.view);
        self.view.setFillColor(&row::fill(hovered));
    }
}

impl WindowController {
    fn make_space_header(&self, id: &SpaceId) -> SpaceHeader {
        let mtm = self.mtm();
        // SAFETY: SpaceHeaderView is an NSBox subclass that is usable after init.
        let view: Retained<SpaceHeaderView> = unsafe {
            msg_send![
                super(SpaceHeaderView::alloc(mtm).set_ivars(Cell::new(None))),
                init
            ]
        };
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setCornerRadius(radius::ROW);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        track_hover(&view);

        let title = NSTextField::labelWithString(&NSString::new(), mtm);
        title.setFont(Some(&NSFont::systemFontOfSize(text::body())));
        title.setTextColor(Some(&color::secondary_text()));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        // The image is set in refresh.
        let chevron = NSImageView::new(mtm);
        chevron.setImageScaling(objc2_app_kit::NSImageScaling::ScaleNone);
        chevron.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                CHEVRON_SYMBOL_SIZE,
                // SAFETY: Reads a constant defined by AppKit.
                unsafe { NSFontWeightSemibold },
            ),
        ));
        chevron.setContentTintColor(Some(&color::secondary_text()));
        chevron.setContentCompressionResistancePriority_forOrientation(
            1000.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        chevron.setContentHuggingPriority_forOrientation(
            1000.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        chevron.setTranslatesAutoresizingMaskIntoConstraints(false);
        chevron.setAccessibilityElement(false);

        // VoiceOver treats the whole header as one button (its label is set in refresh).
        view.setAccessibilityElement(true);
        // SAFETY: Reads a constant defined by AppKit.
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
        title.setAccessibilityElement(false);

        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&title);
        let (initial, initial_mark) = add_header_initial(&content);
        content.addSubview(&chevron);
        let busy = super::tab_activity::make_header_busy_dot(&content);
        let constraints = [
            view.heightAnchor()
                .constraintEqualToConstant(SPACE_HEADER_HEIGHT),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), HEADER_LEADING),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            chevron
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&title.trailingAnchor(), CHEVRON_GAP),
            chevron
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            // Room for the dot is kept whether it shows or not, so the name never moves.
            chevron
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&busy.leadingAnchor(), -DOT_GAP),
            busy.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        // In the narrow sidebar the name, chevron and dot overflow to the right and are clipped.
        let dot_trailing = busy
            .centerXAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -DOT_CENTER_TRAILING);
        dot_trailing.setPriority(500.0);
        dot_trailing.setActive(true);
        let menu = self.live_space_menu(id, false);
        // SAFETY: The header retains the menu; item targets reference the controller weakly.
        unsafe { view.setMenu(Some(&menu.menu)) };
        SpaceHeader {
            id: id.to_owned(),
            view,
            initial,
            initial_mark,
            title,
            chevron,
            busy,
            press: Cell::new(HeaderPress::Nothing),
            _menu: menu,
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

    fn refresh_space_header(&self, header: &SpaceHeader, space: &Space, role: HeaderRole) {
        let (all_spaces, current) = match role {
            HeaderRole::Only => (false, true),
            HeaderRole::Listed { current } => (true, current),
        };
        let collapsed = all_spaces && self.ivars().tabs.borrow().is_collapsed(&space.id);
        let name = NSString::from_str(&space.name);
        header.title.setStringValue(&name);
        // The current space of the all-spaces view stands out by its brighter name alone.
        let text = if all_spaces && current {
            color::text()
        } else {
            color::secondary_text()
        };
        header.title.setTextColor(Some(&text));
        header.chevron.setContentTintColor(Some(&text));
        header.press.set(if all_spaces {
            HeaderPress::Collapse
        } else {
            HeaderPress::Nothing
        });
        header.refresh_hover();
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
        header.chevron.setHidden(!all_spaces);
        let toggles = header.press.get() == HeaderPress::Collapse;
        // Read by VoiceOver after the name: what pressing does, which tells whether it is open.
        let help = toggles.then(|| NSString::from_str(&action));
        header.view.setAccessibilityHelp(help.as_deref());
        header
            .view
            .setToolTip(Some(help.as_deref().unwrap_or(&name)));
        header
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&tr!(
                "spaces-header-accessibility",
                name = space.name.as_str()
            ))));
        header.view.setAccessibilitySelected(current);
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

    /// The menu of `space`'s New Tab row: the empty list's menu, acting on that space.
    pub(crate) fn new_tab_row_menu(&self, space: Option<&SpaceId>) -> Retained<NSMenu> {
        let index = space.and_then(|space| space::all().iter().position(|s| s.id == *space));
        let Some(index) = index else {
            return self.tab_list_context_menu();
        };
        let menu = NSMenu::new(self.mtm());
        let groups = [
            vec![(tr!("menu-new-tab"), sel!(newTabInSpace:))],
            vec![
                (tr!("sidebar-folder-new"), sel!(newFolderInSpace:)),
                (tr!("menu-new-space"), sel!(newSpace:)),
            ],
        ];
        add_groups(&menu, self, &groups, isize::try_from(index).ok());
        if let Some(space) = space {
            for item in menu.itemArray() {
                set_represented_object(&item, &NSString::from_str(space.as_str()));
            }
        }
        menu
    }

    /// The menu of a space's header, or with `on_dot` of its dot, which adds the items for the
    /// profile and all its spaces; made from the state when it opens.
    pub(crate) fn live_space_menu(
        &self,
        space: &SpaceId,
        on_dot: bool,
    ) -> crate::ui::live_menu::LiveMenu {
        let this = Weak::from(self);
        let space = space.clone();
        crate::ui::live_menu::LiveMenu::new(self.mtm(), move || {
            this.load()?.space_context_menu(&space, on_dot)
        })
    }

    pub(crate) fn space_context_menu(
        &self,
        space: &SpaceId,
        on_dot: bool,
    ) -> Option<Retained<NSMenu>> {
        space::get(space)?;
        let recipes: Vec<(String, String)> = crate::agent_recipes::recipes()
            .into_iter()
            .filter(|r| r.space == *space)
            .map(|r| (r.id, r.name))
            .collect();
        let lines = space_menu_lines(&SpaceMenuState {
            space: space.as_str(),
            recipes: &recipes,
            several_profiles: space::has_several_profiles(),
            on_dot,
        });
        Some(self.menu_from_lines(&lines))
    }

    /// The AppKit menu for `lines`, its items targeting this window.
    pub(crate) fn menu_from_lines(&self, lines: &[MenuLine]) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        for line in lines {
            match line {
                MenuLine::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
                MenuLine::Item { title, action, id } => {
                    let item = menu_item(mtm, title, None, "");
                    match action {
                        Some(action) => item.set_target_action(self, *action),
                        None => item.setEnabled(false),
                    }
                    if let Some(id) = id {
                        set_represented_object(&item, &NSString::from_str(id));
                    }
                    menu.addItem(&item);
                }
                MenuLine::Command { title, command } => {
                    menu.addItem(&super::command::command_item(mtm, title, self, command));
                }
                MenuLine::Submenu { title, lines } => {
                    let item = menu_item(mtm, title, None, "");
                    item.setSubmenu(Some(&self.menu_from_lines(lines)));
                    menu.addItem(&item);
                }
            }
        }
        menu
    }

    /// A header click collapses or expands its space.
    pub(crate) fn space_header_pressed(&self, view: &SpaceHeaderView) -> bool {
        let id = self
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| h.id.clone());
        let press = self
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| h.press.get());
        let (Some(id), Some(HeaderPress::Collapse)) = (id, press) else {
            return false;
        };
        let chevron = self
            .ivars()
            .space_headers
            .borrow()
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.chevron.clone());
        self.toggle_with_motion(view, chevron.as_deref(), || {
            self.toggle_space_collapse(&id);
        });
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
        let mut keep_folders = Vec::new();
        let mut keep_stacks = Vec::new();
        let mut keep_new_tab_rows = Vec::new();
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
                SidebarRow::NewTab { space, hidden } => {
                    let row = self.space_new_tab_row(tab_list, space);
                    // The narrow sidebar has no room for it.
                    row.setHidden(*hidden || ivars.sidebar_compact.get());
                    order.push(Retained::into_super(Retained::into_super(row)));
                    keep_new_tab_rows.push(space.clone());
                }
            }
        }
        drop((tabs, rows));
        self.refresh_new_tab_rows(&keep_new_tab_rows, text_alpha);
        self.prune_folder_headers(&keep_folders);
        self.prune_stack_headers(&keep_stacks);
        self.refresh_split_group(split_shown);
        set_arranged(tab_list, &order);
        if !self.is_private() {
            space_header_gaps(tab_list, &order);
        }
        if let Some(y) = restore {
            self.scroll_list_to(y);
        }
        self.stop_list_motion_if_rearranged();
    }

    fn refresh_space_headers(&self) {
        let spaces = space::all();
        self.sync_space_headers(&spaces);
        let all_spaces = self.shows_all_spaces();
        let current = self.listed_space();
        let headers = self.ivars().space_headers.borrow();
        for (space, header) in spaces.iter().zip(headers.iter()) {
            let role = if all_spaces {
                HeaderRole::Listed {
                    current: current.as_ref() == Some(&space.id),
                }
            } else {
                HeaderRole::Only
            };
            self.refresh_space_header(header, space, role);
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

    /// The names and chevrons fade to `alpha` and the initials the other way.
    pub(crate) fn set_space_header_text_alpha(&self, alpha: f64) {
        for header in self.ivars().space_headers.borrow().iter() {
            header.initial.setAlphaValue(1.0 - alpha);
            header.title.setAlphaValue(alpha);
            header.chevron.setAlphaValue(alpha);
        }
    }

    /// The space a menu item or button stands for: by the space ID it carries, else by its tag
    /// as an index, else the window's space (the menu bar).
    pub(crate) fn space_for_sender(&self, sender: Option<&AnyObject>) -> Option<Space> {
        if let Some(item) = sender.and_then(|s| s.downcast_ref::<NSMenuItem>()) {
            return self.space_for_item(item);
        }
        self.space_at(super::sender_tag(sender))
    }

    pub(crate) fn space_for_item(&self, item: &NSMenuItem) -> Option<Space> {
        if let Some(id) = item
            .representedObject()
            .and_then(|object| object.downcast::<NSString>().ok())
        {
            return space::get(&SpaceId::new(id.to_string()));
        }
        self.space_at((item.tag() >= 0).then_some(item.tag()))
    }

    fn space_at(&self, tag: Option<isize>) -> Option<Space> {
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
        crate::ui::add_cancel_button(&alert, &tr!("spaces-cancel"));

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
        let first = match (&edited, &profile_fields, &space_fields) {
            (Edited::Profile(_), Some(fields), _) | (_, _, Some(fields)) => fields.name.clone(),
            _ => return,
        };
        alert.window().setInitialFirstResponder(Some(&first));
        // Tab follows the rows (the "?" buttons and pop-ups included), as rows appear and disappear.
        alert.window().setAutorecalculatesKeyViewLoop(true);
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
        alert.layout();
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
                let placeholder = tr!("spaces-profile-name-placeholder");
                let fields = self.named_key_fields("", "", &placeholder, true);
                push_named_key(
                    &mut rows,
                    &fields,
                    [
                        tr!("spaces-profile-name-label"),
                        tr!("spaces-profile-key-label"),
                    ],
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
                let fields = self.named_key_fields(&profile.name, &profile.key, "", true);
                push_named_key(
                    &mut rows,
                    &fields,
                    [tr!("spaces-editor-name"), tr!("spaces-editor-key")],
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
            let placeholder = tr!("spaces-editor-name-placeholder");
            let mut fields = self.named_key_fields(&name, &key, &placeholder, false);
            fields.key_follows_name = new_space;
            push_named_key(
                &mut rows,
                &fields,
                [tr!("spaces-editor-name"), tr!("spaces-editor-key")],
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

    /// Name and key fields of an editor sheet, whose help explains profile keys if `profile`; their
    /// text changes reach `editor_text_changed`.
    fn named_key_fields(
        &self,
        name: &str,
        key: &str,
        placeholder: &str,
        profile: bool,
    ) -> NamedKey {
        let mtm = self.mtm();
        let name = crate::ui::field::text_field(mtm, name);
        if !placeholder.is_empty() {
            name.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        }
        let key = crate::ui::field::text_field(mtm, key);
        // SAFETY: The controller outlives its sheets; the delegate is weak.
        unsafe {
            name.setDelegate(Some(ProtocolObject::from_ref(self)));
            key.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        let note = crate::ui::field::error_label(mtm);
        let (label, help) = if profile {
            (
                tr!("spaces-profile-key-help"),
                tr!("spaces-profile-key-note"),
            )
        } else {
            (tr!("spaces-space-key-help"), tr!("spaces-editor-key-note"))
        };
        let help = crate::ui::help_button::help_button(mtm, &label, &help);
        NamedKey {
            name,
            key,
            note,
            help,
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

/// What a view of the tab list is, as far as the spacing around space headers goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListView {
    Header,
    Other,
}

/// Sets the spacing after every view of `order` from the current arrangement, so a gap set for an
/// earlier arrangement never stays.
fn space_header_gaps(tab_list: &NSStackView, order: &[Retained<NSView>]) {
    let views: Vec<(ListView, bool)> = order
        .iter()
        .map(|view| {
            let kind = if view.isKindOfClass(SpaceHeaderView::class()) {
                ListView::Header
            } else {
                ListView::Other
            };
            (kind, !view.isHidden())
        })
        .collect();
    for (view, gap) in order.iter().zip(gaps_after(&views)) {
        tab_list.setCustomSpacing_afterView(gap.unwrap_or(NSStackViewSpacingUseDefault), view);
    }
}

/// The spacing after each of `views` (with whether it is shown), `None` for the stack's default.
/// Spaces are set apart by `SPACE_GAP` above each shown header after the first, or by
/// `COLLAPSED_SPACE_GAP` right after a collapsed space's header; the first shown header gets
/// `FIRST_HEADER_TOP_GAP` after the view before it.
fn gaps_after(views: &[(ListView, bool)]) -> Vec<Option<f64>> {
    let mut gaps = vec![None; views.len()];
    let mut header_shown = false;
    for (position, &(kind, shown)) in views.iter().enumerate() {
        if kind != ListView::Header || !shown {
            continue;
        }
        let shown_before = (0..position).rev().find(|&i| views[i].1);
        match shown_before {
            Some(above) if header_shown => {
                gaps[above] = Some(if views[above].0 == ListView::Header {
                    COLLAPSED_SPACE_GAP
                } else {
                    SPACE_GAP
                });
            }
            _ => {
                if let Some(previous) = position.checked_sub(1) {
                    gaps[previous] = Some(FIRST_HEADER_TOP_GAP);
                }
            }
        }
        header_shown = true;
    }
    gaps
}

/// A header's initial and the mark beside it, hidden until the sidebar narrows.
fn add_header_initial(content: &NSView) -> (Retained<NSTextField>, Retained<NSBox>) {
    let initial = NSTextField::labelWithString(&NSString::new(), content.mtm());
    // SAFETY: Reads a constant defined by AppKit.
    let weight = unsafe { NSFontWeightSemibold };
    initial.setFont(Some(&NSFont::systemFontOfSize_weight(text::body(), weight)));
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

/// Adds rows for `fields` labeled `labels` (name, key), with the key's problems under its field
/// and its help button beside it.
fn push_named_key(
    rows: &mut Vec<FormRow>,
    fields: &NamedKey,
    labels: [String; 2],
    for_new_profile: bool,
) {
    let mtm = fields.name.mtm();
    let [name, key] = labels;
    rows.push(FormRow {
        for_new_profile,
        ..FormRow::new(mtm, &name, &fields.name, RowKind::Field)
    });
    rows.push(FormRow {
        for_new_profile,
        note: Some(fields.note.clone()),
        accessory: Some(fields.help.clone()),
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

/// The height a note under a key field needs: none while empty, else its height at the field width
/// plus the gap to the next row (the text's length varies by language).
fn note_height(note: &NSTextField) -> f64 {
    if note.stringValue().length() == 0 {
        return 0.0;
    }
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
/// One line of a menu described as a value, so what a menu lists can be tested without AppKit.
#[derive(Debug, PartialEq)]
pub(crate) enum MenuLine {
    /// `action` `None` is a disabled item; `id` is the space or recipe the item acts on.
    Item {
        title: String,
        action: Option<Sel>,
        id: Option<String>,
    },
    Command {
        title: String,
        command: super::command::Command,
    },
    Separator,
    Submenu {
        title: String,
        lines: Vec<MenuLine>,
    },
}

/// What a space's context menu depends on.
pub(crate) struct SpaceMenuState<'a> {
    pub(crate) space: &'a str,
    /// The space's recipes as (ID, name).
    pub(crate) recipes: &'a [(String, String)],
    pub(crate) several_profiles: bool,
    /// The dots also stand for the profile and its spaces as a whole.
    pub(crate) on_dot: bool,
}

/// The lines of a space's context menu. Items carry the space's or recipe's ID, so what they
/// do does not depend on positions when the menu was made.
pub(crate) fn space_menu_lines(state: &SpaceMenuState<'_>) -> Vec<MenuLine> {
    let item = |title: String, action: Sel| MenuLine::Item {
        title,
        action: Some(action),
        id: Some(state.space.to_owned()),
    };
    let mut recipes: Vec<MenuLine> = state
        .recipes
        .iter()
        .map(|(id, name)| MenuLine::Command {
            title: name.clone(),
            command: super::command::Command::RunRecipe { recipe: id.clone() },
        })
        .collect();
    if recipes.is_empty() {
        recipes.push(MenuLine::Item {
            title: tr!("recipes-menu-none"),
            action: None,
            id: None,
        });
    }
    recipes.push(MenuLine::Separator);
    recipes.push(MenuLine::Item {
        title: tr!("recipes-menu-manage"),
        action: Some(sel!(showRecipeSettings:)),
        id: None,
    });
    let mut lines = vec![
        item(tr!("menu-new-tab"), sel!(newTabInSpace:)),
        MenuLine::Submenu {
            title: tr!("menu-run-recipe"),
            lines: recipes,
        },
        MenuLine::Separator,
        item(tr!("menu-edit-space"), sel!(editSpace:)),
        item(tr!("spaces-show-working-folder"), sel!(showWorkingFolder:)),
        MenuLine::Separator,
        item(tr!("menu-move-space-up"), sel!(moveSpaceUp:)),
        item(tr!("menu-move-space-down"), sel!(moveSpaceDown:)),
    ];
    if state.on_dot {
        lines.push(MenuLine::Separator);
        lines.push(item(tr!("menu-new-space"), sel!(newSpace:)));
        lines.push(item(
            tr!("menu-show-all-spaces"),
            sel!(toggleProfileSidebarMode:),
        ));
        if state.several_profiles {
            lines.push(MenuLine::Separator);
            lines.push(MenuLine::Submenu {
                title: tr!("spaces-profile-menu"),
                lines: vec![
                    item(tr!("menu-edit-profile"), sel!(editProfile:)),
                    item(tr!("menu-delete-profile"), sel!(deleteProfile:)),
                ],
            });
        }
    }
    lines.push(MenuLine::Separator);
    lines.push(item(tr!("menu-delete-space"), sel!(deleteSpace:)));
    lines
}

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
    use super::ListView::{Header, Other};
    use super::{
        COLLAPSED_SPACE_GAP, FIRST_HEADER_TOP_GAP, ListView, SPACE_GAP, first_character, gaps_after,
    };

    fn recipe_titles(lines: &[super::MenuLine]) -> Vec<(String, Option<String>)> {
        lines
            .iter()
            .find_map(|line| match line {
                super::MenuLine::Submenu { title, lines } if *title == tr!("menu-run-recipe") => {
                    Some(lines)
                }
                _ => None,
            })
            .into_iter()
            .flatten()
            .filter_map(|line| match line {
                super::MenuLine::Command {
                    title,
                    command: super::super::command::Command::RunRecipe { recipe },
                } => Some((title.clone(), Some(recipe.clone()))),
                _ => None,
            })
            .collect()
    }

    fn has_profile_submenu(lines: &[super::MenuLine]) -> bool {
        lines.iter().any(|line| {
            matches!(line, super::MenuLine::Submenu { title, .. } if *title == tr!("spaces-profile-menu"))
        })
    }

    #[test]
    fn a_space_menu_lists_the_recipes_and_profiles_of_the_moment() {
        let state = |recipes, several_profiles| super::SpaceMenuState {
            space: "work",
            recipes,
            several_profiles,
            on_dot: true,
        };
        let one = [("r1".to_owned(), "Digest".to_owned())];
        let two = [
            ("r2".to_owned(), "Triage".to_owned()),
            ("r1".to_owned(), "Digest".to_owned()),
        ];
        let before = super::space_menu_lines(&state(&one, false));
        assert_eq!(
            recipe_titles(&before),
            [("Digest".into(), Some("r1".into()))]
        );
        assert!(!has_profile_submenu(&before));
        let after = super::space_menu_lines(&state(&two, true));
        assert_eq!(
            recipe_titles(&after),
            [
                ("Triage".into(), Some("r2".into())),
                ("Digest".into(), Some("r1".into()))
            ]
        );
        assert!(has_profile_submenu(&after));
        let header = super::space_menu_lines(&super::SpaceMenuState {
            on_dot: false,
            ..state(&[], true)
        });
        assert!(!has_profile_submenu(&header));
    }

    #[test]
    fn space_menu_items_act_on_the_space_by_its_id() {
        fn ids(lines: &[super::MenuLine], out: &mut Vec<(objc2::runtime::Sel, Option<String>)>) {
            for line in lines {
                match line {
                    super::MenuLine::Item {
                        action: Some(action),
                        id,
                        ..
                    } => out.push((*action, id.clone())),
                    super::MenuLine::Submenu { lines, .. } => ids(lines, out),
                    _ => {}
                }
            }
        }
        let lines = super::space_menu_lines(&super::SpaceMenuState {
            space: "work",
            recipes: &[],
            several_profiles: true,
            on_dot: true,
        });
        let mut items = Vec::new();
        ids(&lines, &mut items);
        let space_items: Vec<_> = items
            .iter()
            .filter(|(action, _)| *action != objc2::sel!(showRecipeSettings:))
            .collect();
        assert!(space_items.len() > 5);
        assert!(
            space_items
                .iter()
                .all(|(_, id)| id.as_deref() == Some("work"))
        );
    }

    /// Two spaces in the all-spaces view: header, tab, New Tab, header, tab, New Tab.
    fn two_spaces(first_open: bool) -> Vec<(ListView, bool)> {
        vec![
            (Header, true),
            (Other, first_open),
            (Other, first_open),
            (Header, true),
            (Other, true),
            (Other, true),
        ]
    }

    const OPEN: [Option<f64>; 6] = [None, None, Some(SPACE_GAP), None, None, None];

    #[test]
    fn nothing_is_added_above_the_first_space() {
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
        assert_eq!(gaps_after(&two_spaces(true))[0], None);
    }

    #[test]
    fn collapsed_spaces_follow_each_other_closely() {
        let collapsed = gaps_after(&two_spaces(false));
        assert_eq!(collapsed[0], Some(COLLAPSED_SPACE_GAP));
        assert_eq!(collapsed[2], None);
        // Expanding again gives the rows their gaps back.
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
    }

    #[test]
    fn the_gap_follows_the_last_row_shown() {
        let mut moved = two_spaces(true);
        // The New Tab row hidden (as in the narrow sidebar) leaves the tab right above the header.
        moved[2].1 = false;
        let gaps = gaps_after(&moved);
        assert_eq!((gaps[1], gaps[2]), (Some(SPACE_GAP), None));
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
    }

    #[test]
    fn the_first_header_and_the_one_space_view() {
        // Only the second space listed: the first one's views are hidden.
        let one_space = vec![
            (Header, false),
            (Other, false),
            (Other, false),
            (Header, true),
            (Other, true),
            (Other, true),
        ];
        let gaps = gaps_after(&one_space);
        assert_eq!(gaps[2], Some(FIRST_HEADER_TOP_GAP));
        assert_eq!(gaps.iter().filter(|gap| gap.is_some()).count(), 1);
        // Back in the all-spaces view nothing from the one-space view is left.
        assert_eq!(gaps_after(&two_spaces(true)), OPEN);
        // A private window's list has no headers.
        assert_eq!(gaps_after(&[(Other, true), (Other, true)]), [None, None]);
    }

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
