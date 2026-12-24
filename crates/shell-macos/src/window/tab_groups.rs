// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pinned tabs and tab folders. Folder lists are saved in each space's folder; tab membership
//! is saved in the session. Private windows have no folders.

use noctis_core::tab_layout::Section;
use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSBox, NSBoxType, NSColor, NSEvent, NSImageView, NSLineBreakMode, NSMenu, NSMenuItem,
    NSModalResponse, NSModalResponseOK, NSResponder, NSStackView, NSTextField, NSTitlePosition,
    NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSSize, NSString};

use super::{TabId, WindowController, all_controllers, controller_for_view, save_all_sessions};
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::space::SpaceId;
use crate::ui::tokens::{color, radius, spacing};
use crate::ui::{is_same_object, symbol_image};

/// In the space's folder.
const FOLDERS_FILE: &str = "tab-folders.json";
const FOLDERS_VERSION: u32 = 1;

/// Folder header height, also used as the indent of tabs in a folder.
pub(crate) const FOLDER_HEADER_HEIGHT: f64 = 28.0;
pub(crate) const FOLDER_INDENT: f64 = spacing::LARGE;

const NAME_FIELD_WIDTH: f64 = 260.0;

#[derive(Clone)]
pub(crate) struct Folder {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) collapsed: bool,
}

thread_local! {
    static FOLDERS: RefCell<HashMap<SpaceId, Vec<Folder>>> = RefCell::new(HashMap::new());
}

pub(crate) fn folders(space: Option<&SpaceId>) -> Vec<Folder> {
    let Some(space) = space else {
        return Vec::new();
    };
    FOLDERS.with(|cache| {
        cache
            .borrow_mut()
            .entry(space.clone())
            .or_insert_with(|| load(space))
            .clone()
    })
}

fn load(space: &SpaceId) -> Vec<Folder> {
    let Some(serde_json::Value::Array(items)) = crate::profile::space_file(space, FOLDERS_FILE)
        .and_then(|path| crate::profile::read_json(&path, FOLDERS_VERSION))
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            Some(Folder {
                id: item.get("id")?.as_str()?.to_owned(),
                name: item.get("name")?.as_str()?.to_owned(),
                collapsed: item
                    .get("collapsed")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect()
}

fn save(space: &SpaceId, list: Vec<Folder>) {
    if let Some(path) = crate::profile::space_file(space, FOLDERS_FILE) {
        let json = serde_json::Value::Array(
            list.iter()
                .map(
                    |f| serde_json::json!({ "id": f.id, "name": f.name, "collapsed": f.collapsed }),
                )
                .collect(),
        );
        crate::profile::write_json(&path, FOLDERS_VERSION, &json);
    }
    FOLDERS.with(|cache| cache.borrow_mut().insert(space.clone(), list));
}

/// Every window follows the new folder order.
fn update(space: &SpaceId, change: impl FnOnce(&mut Vec<Folder>)) {
    let mut list = folders(Some(space));
    change(&mut list);
    save(space, list);
    for controller in all_controllers() {
        controller.sync_spaces();
    }
}

/// Expands the folder if collapsed (other windows catch up on their next rebuild).
pub(crate) fn expand_folder(space: &SpaceId, folder: &str) {
    let collapsed = folders(Some(space))
        .iter()
        .any(|f| f.id == folder && f.collapsed);
    if collapsed {
        update(space, |list| {
            if let Some(f) = list.iter_mut().find(|f| f.id == folder) {
                f.collapsed = false;
            }
        });
    }
}

pub(crate) fn create_folder(space: &SpaceId, name: &str) -> String {
    let id = uuid_string();
    update(space, |list| {
        list.push(Folder {
            id: id.clone(),
            name: name.to_owned(),
            collapsed: false,
        });
    });
    id
}

pub(crate) fn forget_space(space: &SpaceId) {
    FOLDERS.with(|cache| cache.borrow_mut().remove(space));
}

/// Rebuilds every window's sidebar, since other windows may show the same space.
fn refresh_all() {
    for controller in all_controllers() {
        controller.sync_spaces();
        controller.refresh_tab_list();
    }
    save_all_sessions();
}

define_class!(
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFolderHeaderView"]
    pub(crate) struct FolderHeaderView;

    impl FolderHeaderView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls the superclass hitTest: with the same argument; it returns a view or nil.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            // Receive clicks on the header itself, not on its icon or label.
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.toggle_folder_of_header(self);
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
    }
);

pub(crate) struct FolderHeader {
    pub(crate) space: SpaceId,
    pub(crate) id: String,
    pub(crate) view: Retained<FolderHeaderView>,
    title: Retained<NSTextField>,
    chevron: Retained<NSImageView>,
}

/// Menu item represented object identifying a folder (space ID and folder ID).
fn folder_key(space: &SpaceId, folder: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{space}\t{folder}"))
}

fn parse_folder_key(sender: &NSMenuItem) -> Option<(SpaceId, String)> {
    let key = sender
        .representedObject()?
        .downcast::<NSString>()
        .ok()?
        .to_string();
    let (space, folder) = key.split_once('\t')?;
    Some((SpaceId::new(space), folder.to_owned()))
}

impl WindowController {
    pub(crate) fn toggle_pin(&self, id: TabId) {
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            let pinned = tabs.find(id).is_some_and(|t| t.pinned);
            let section = if pinned {
                Section::Loose
            } else {
                Section::Pinned
            };
            tabs.set_section(id, section);
        }
        self.refresh_tab_list();
        save_all_sessions();
    }

    pub(crate) fn set_tab_folder(&self, id: TabId, folder: Option<String>) {
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            // Taking a tab out of a folder leaves a pinned tab pinned.
            let pinned = tabs.find(id).is_some_and(|t| t.pinned);
            let section = match folder {
                Some(folder) => Section::Folder(folder),
                None if pinned => Section::Pinned,
                None => Section::Loose,
            };
            tabs.set_section(id, section);
        }
        self.refresh_tab_list();
        save_all_sessions();
    }

    fn ask_folder_name(&self, message: &str, initial: &str, on_name: impl Fn(String) + 'static) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(message));
        let field = crate::ui::field::text_field(mtm, initial);
        field.setFrameSize(NSSize::new(NAME_FIELD_WIDTH, 22.0));
        alert.setAccessoryView(Some(&field));
        alert.addButtonWithTitle(&NSString::from_str(&tr!("sidebar-ok")));
        crate::ui::add_cancel_button(&alert, &tr!("sidebar-cancel"));
        alert.window().setInitialFirstResponder(Some(&field));
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            // The first button (OK) returns NSAlertFirstButtonReturn (1000).
            if response != 1000 && response != NSModalResponseOK {
                return;
            }
            let name = field.stringValue().to_string();
            let name = name.trim();
            if !name.is_empty() {
                on_name(name.to_owned());
            }
        });
    }

    fn new_folder_with_tab(&self, id: TabId) {
        if let Some(space) = self.tab_space(id) {
            self.new_folder(space, Some(id));
        }
    }

    /// Asks for a name and adds a folder to `space`, moving tab `id` into it if given.
    pub(crate) fn new_folder(&self, space: SpaceId, id: Option<TabId>) {
        let this = self.retain();
        let default_name = tr!("sidebar-folder-default-name");
        self.ask_folder_name(
            &tr!("sidebar-folder-new-title"),
            &default_name,
            move |name| {
                let folder = uuid_string();
                update(&space, |list| {
                    list.push(Folder {
                        id: folder.clone(),
                        name,
                        collapsed: false,
                    });
                });
                if let Some(id) = id {
                    this.set_tab_folder(id, Some(folder));
                }
                refresh_all();
            },
        );
    }

    fn tab_space(&self, id: TabId) -> Option<SpaceId> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.scope.space().cloned())
    }

    /// Expands the folder containing the tab. The right tab of a Split View is listed with the left
    /// tab, so the left tab's folder is used.
    pub(crate) fn reveal_tab_group(&self, id: TabId) {
        self.reveal_tab_stack(id);
        let split = self
            .ivars()
            .split
            .get()
            .filter(|(left, right)| id == *left || id == *right);
        let lead = split.map_or(id, |(left, _)| left);
        let folder = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == lead && !t.pinned)
            .and_then(|t| Some((t.scope.space().cloned()?, t.folder.clone()?)));
        let Some((space, folder)) = folder else {
            return;
        };
        let collapsed = folders(Some(&space))
            .iter()
            .any(|f| f.id == folder && f.collapsed);
        if collapsed {
            expand_folder(&space, &folder);
            refresh_all();
        }
    }

    fn toggle_folder_of_header(&self, view: &FolderHeaderView) {
        let chevron = self
            .ivars()
            .folder_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| h.chevron.clone())
            .or_else(|| self.stack_header_chevron(view));
        self.toggle_with_motion(view, chevron.as_deref(), || {
            self.toggle_folder_or_stack(view);
        });
    }

    fn toggle_folder_or_stack(&self, view: &FolderHeaderView) {
        let found = self
            .ivars()
            .folder_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| (h.space.clone(), h.id.clone()));
        if let Some((space, folder)) = found {
            update(&space, |list| {
                if let Some(f) = list.iter_mut().find(|f| f.id == folder) {
                    f.collapsed = !f.collapsed;
                }
            });
            refresh_all();
        } else {
            // Site tab stack headers reuse the same view class.
            self.toggle_stack_of_header(view);
        }
    }

    pub(crate) fn folder_header(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
        folder: &Folder,
        text_alpha: f64,
    ) -> Retained<FolderHeaderView> {
        let index = self
            .ivars()
            .folder_headers
            .borrow()
            .iter()
            .position(|h| h.space == *space && h.id == folder.id);
        let index = index.unwrap_or_else(|| {
            let header = self.make_folder_header(tab_list, space, &folder.id);
            let mut headers = self.ivars().folder_headers.borrow_mut();
            headers.push(header);
            headers.len() - 1
        });
        let headers = self.ivars().folder_headers.borrow();
        let header = &headers[index];
        header
            .title
            .setStringValue(&NSString::from_str(&folder.name));
        header.title.setAlphaValue(text_alpha);
        header.chevron.setAlphaValue(text_alpha);
        let (symbol, label) = if folder.collapsed {
            ("chevron.right", tr!("sidebar-expand"))
        } else {
            ("chevron.down", tr!("sidebar-collapse"))
        };
        header
            .chevron
            .setImage(symbol_image(symbol, &label).as_deref());
        header
            .view
            .setToolTip(Some(&NSString::from_str(&folder.name)));
        header.view.clone()
    }

    pub(crate) fn prune_folder_headers(&self, keep: &[(SpaceId, String)]) {
        self.ivars().folder_headers.borrow_mut().retain(|h| {
            let alive = keep.iter().any(|(s, f)| *s == h.space && *f == h.id);
            if !alive {
                h.view.removeFromSuperview();
            }
            alive
        });
    }

    fn make_folder_header(
        &self,
        tab_list: &NSStackView,
        space: &SpaceId,
        folder: &str,
    ) -> FolderHeader {
        let mtm = self.mtm();
        // SAFETY: FolderHeaderView is an NSBox subclass that is usable after init.
        let view: Retained<FolderHeaderView> =
            unsafe { msg_send![FolderHeaderView::alloc(mtm), init] };
        view.setCornerRadius(radius::ROW);
        crate::ui::hover::track_hover(&view);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image("folder", &tr!("sidebar-folder")).as_deref());
        icon.setContentTintColor(Some(&color::secondary_text()));
        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setFont(Some(&super::sidebar::row_title_font()));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setTextColor(Some(&color::secondary_text()));
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let chevron = NSImageView::new(mtm);
        chevron.setContentTintColor(Some(&color::tertiary_text()));
        let views: [&NSView; 3] = [&icon, &title, &chevron];
        let stack =
            NSStackView::stackViewWithViews(&objc2_foundation::NSArray::from_slice(&views), mtm);
        stack.setSpacing(spacing::STANDARD);
        stack.setCustomSpacing_afterView(super::sidebar::ROW_TITLE_GAP, &icon);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&stack);
        tab_list.addArrangedSubview(&view);
        for constraint in [
            view.heightAnchor()
                .constraintEqualToConstant(FOLDER_HEADER_HEIGHT),
            view.widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            stack.leadingAnchor().constraintEqualToAnchor_constant(
                &content.leadingAnchor(),
                super::sidebar::TAB_ICON_LEADING,
            ),
            stack
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &content.trailingAnchor(),
                    -spacing::STANDARD,
                ),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let menu = NSMenu::new(mtm);
        for (title, action) in [
            (tr!("sidebar-folder-rename"), sel!(renameTabFolder:)),
            (tr!("sidebar-folder-delete"), sel!(deleteTabFolder:)),
        ] {
            let item = menu_item(mtm, &title, None, "");
            item.set_target_action(self, action);
            set_represented_object(&item, &folder_key(space, folder));
            menu.addItem(&item);
        }
        // SAFETY: Sets the header's right-click menu, which the header retains.
        unsafe { view.setMenu(Some(&menu)) };
        FolderHeader {
            space: space.clone(),
            id: folder.to_owned(),
            view,
            title,
            chevron,
        }
    }

    pub(crate) fn rename_tab_folder(&self, sender: &NSMenuItem) {
        let Some((space, folder)) = parse_folder_key(sender) else {
            return;
        };
        let current = folders(Some(&space))
            .into_iter()
            .find(|f| f.id == folder)
            .map_or_else(String::new, |f| f.name);
        self.ask_folder_name(&tr!("sidebar-folder-rename-title"), &current, move |name| {
            update(&space, |list| {
                if let Some(f) = list.iter_mut().find(|f| f.id == folder) {
                    f.name = name;
                }
            });
            refresh_all();
        });
    }
}

/// Delete Folder action: tabs inside are kept and moved out of the folder.
pub(crate) fn delete_tab_folder(sender: &NSMenuItem) {
    {
        let Some((space, folder)) = parse_folder_key(sender) else {
            return;
        };
        update(&space, |list| list.retain(|f| f.id != folder));
        for controller in all_controllers() {
            controller
                .ivars()
                .tabs
                .borrow_mut()
                .remove_folder(&space, &folder);
        }
        refresh_all();
    }
}

impl WindowController {
    pub(super) fn add_tab_group_items(&self, menu: &NSMenu, id: TabId) {
        let mtm = self.mtm();
        let (pinned, folder, space) = {
            let tabs = self.ivars().tabs.borrow();
            let Some(tab) = tabs.iter().find(|t| t.id == id) else {
                return;
            };
            (tab.pinned, tab.folder.clone(), tab.scope.space().cloned())
        };
        let pin = menu_item(
            mtm,
            &if pinned {
                tr!("sidebar-unpin-tab")
            } else {
                tr!("sidebar-pin-tab")
            },
            None,
            "",
        );
        pin.set_target_action(self, sel!(togglePinTab:));
        pin.setTag(id.tag());
        menu.addItem(&pin);
        let Some(space) = space else {
            return;
        };
        let submenu = NSMenu::new(mtm);
        for f in folders(Some(&space)) {
            let item = menu_item(mtm, &f.name, None, "");
            item.set_target_action(self, sel!(moveTabToFolder:));
            item.setTag(id.tag());
            set_represented_object(&item, &NSString::from_str(&f.id));
            if folder.as_deref() == Some(f.id.as_str()) {
                item.setState(objc2_app_kit::NSControlStateValueOn);
            }
            submenu.addItem(&item);
        }
        if submenu.numberOfItems() > 0 {
            submenu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let new_folder = menu_item(mtm, &tr!("sidebar-folder-new"), None, "");
        new_folder.set_target_action(self, sel!(newTabFolder:));
        new_folder.setTag(id.tag());
        submenu.addItem(&new_folder);
        let parent = menu_item(mtm, &tr!("sidebar-folder-move-into"), None, "");
        parent.setSubmenu(Some(&submenu));
        menu.addItem(&parent);
        if folder.is_some() {
            let out = menu_item(mtm, &tr!("sidebar-folder-move-out"), None, "");
            out.set_target_action(self, sel!(removeTabFromFolder:));
            out.setTag(id.tag());
            menu.addItem(&out);
        }
    }

    pub(crate) fn handle_folder_menu(&self, sender: &NSMenuItem, kind: FolderMenu) {
        let Some(id) = TabId::from_tag(sender.tag()) else {
            return;
        };
        match kind {
            FolderMenu::Pin => self.toggle_pin(id),
            FolderMenu::New => self.new_folder_with_tab(id),
            FolderMenu::RemoveFrom => self.set_tab_folder(id, None),
            FolderMenu::MoveTo => {
                let folder = sender
                    .representedObject()
                    .and_then(|o| o.downcast::<NSString>().ok())
                    .map(|s| s.to_string());
                self.set_tab_folder(id, folder);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum FolderMenu {
    Pin,
    New,
    MoveTo,
    RemoveFrom,
}

fn uuid_string() -> String {
    objc2_foundation::NSUUID::UUID().UUIDString().to_string()
}
