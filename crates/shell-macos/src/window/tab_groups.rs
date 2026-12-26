// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pinned tabs and tab folders. Folder lists are saved in each space's folder; tab membership
//! is saved in the session. Private windows have no folders.

use noctis_core::tab_layout::{Placement, Section};
use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, sel};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::NSString;

use super::site_stacks::{site_host, stack_name, tab_title, tab_url};
use super::{TabId, WindowController, all_controllers, save_all_sessions};
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::space::SpaceId;
use crate::swift_ui::contract::SidebarUpdate;
use crate::ui::tokens::spacing;

/// In the space's folder.
const FOLDERS_FILE: &str = "tab-folders.json";
const FOLDERS_VERSION: u32 = 1;

/// Indent of tabs in a folder.
pub(crate) const FOLDER_INDENT: f64 = spacing::LARGE;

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

/// Names a folder, unless it is gone or `name` is blank.
pub(crate) fn rename_folder(space: &SpaceId, folder: &str, name: &str) {
    let name = name.trim();
    let list = folders(Some(space));
    if name.is_empty() || !list.iter().any(|f| f.id == folder && f.name != name) {
        return;
    }
    update(space, |list| {
        if let Some(f) = list.iter_mut().find(|f| f.id == folder) {
            name.clone_into(&mut f.name);
        }
    });
    refresh_all();
}

impl WindowController {
    /// The folder a tab is listed in: the right tab of a Split View is listed with the left one.
    pub(crate) fn listed_folder(&self, id: TabId) -> Option<String> {
        let tabs = self.ivars().tabs.borrow();
        let tab = tabs.find(self.split_lead(id)).filter(|t| !t.pinned)?;
        let folder = tab.folder.clone()?;
        folders(tab.scope.space())
            .iter()
            .any(|f| f.id == folder)
            .then_some(folder)
    }

    /// Puts tab `id`, dropped on `target`'s row, into `target`'s folder, or makes a folder of the
    /// two (a Split View `target` stays a pair) and starts naming it.
    pub(super) fn folder_dropped_tab(&self, target: TabId, id: TabId) {
        let space = {
            let tabs = self.ivars().tabs.borrow();
            let (Some(other), Some(dragged)) = (tabs.find(target), tabs.find(id)) else {
                return;
            };
            if target == id
                || other.scope != dragged.scope
                || tabs.find(self.split_lead(target)).is_none_or(|t| t.pinned)
                || dragged.pinned
            {
                return;
            }
            let Some(space) = other.scope.space() else {
                return;
            };
            space.clone()
        };
        self.unsplit(id);
        let lead = self.split_lead(target);
        let partner = self.split_partner_of(lead);
        if let Some(folder) = self.listed_folder(target) {
            let after = Placement::After(partner.unwrap_or(lead));
            {
                let mut tabs = self.ivars().tabs.borrow_mut();
                if let Some(partner) = partner {
                    let section = Section::Folder(folder.clone());
                    tabs.move_tab(partner, section, Placement::After(lead));
                }
                tabs.move_tab(id, Section::Folder(folder.clone()), after);
            }
            expand_folder(&space, &folder);
            refresh_all();
            return;
        }
        let members: Vec<TabId> = [Some(lead), partner, Some(id)]
            .into_iter()
            .flatten()
            .collect();
        let folder = create_folder(&space, &self.folder_name_for(&members));
        {
            let mut tabs = self.ivars().tabs.borrow_mut();
            for member in members {
                tabs.move_tab(member, Section::Folder(folder.clone()), Placement::End);
            }
        }
        refresh_all();
        self.edit_folder_name(&space, &folder);
    }

    /// The site's name when all of `members` are on one site, as its group would be headed.
    fn folder_name_for(&self, members: &[TabId]) -> String {
        let tabs = self.ivars().tabs.borrow();
        let members: Vec<&super::Tab> = members.iter().filter_map(|id| tabs.find(*id)).collect();
        let mut hosts = members.iter().map(|tab| site_host(&tab_url(tab)));
        match hosts.next().flatten() {
            Some(host) if hosts.all(|other| other.as_ref() == Some(&host)) => {
                let titles: Vec<String> = members.iter().map(|tab| tab_title(tab)).collect();
                stack_name(&titles, &host)
            }
            _ => tr!("sidebar-folder-default-name"),
        }
    }

    /// Turns the folder's name in the Swift list into a field. Returns false where the name does
    /// not show.
    fn edit_folder_name(&self, space: &SpaceId, folder: &str) -> bool {
        let shown = !self.ivars().sidebar_compact.get();
        if shown {
            self.update_swift_sidebar(&SidebarUpdate::EditFolderName {
                space: space.as_str().to_owned(),
                folder: folder.to_owned(),
            });
        }
        shown
    }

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
        let confirmation = crate::sheet::Confirmation::new(
            crate::sheet::Kind::Plain,
            message.to_owned(),
            tr!("sidebar-ok"),
            tr!("sidebar-cancel"),
        )
        .field(message.to_owned(), initial.to_owned(), String::new());
        self.confirm(&confirmation, move |reply| {
            let name = reply.text().map_or("", str::trim);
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
        let lead = self.split_lead(id);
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

    /// The menu of a folder's header.
    pub(crate) fn folder_menu(&self, space: &SpaceId, folder: &str) -> Retained<NSMenu> {
        let mtm = self.mtm();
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
        menu
    }

    /// Collapses or expands `folder` in every window.
    pub(crate) fn toggle_folder(space: &SpaceId, folder: &str) {
        update(space, |list| {
            if let Some(f) = list.iter_mut().find(|f| f.id == folder) {
                f.collapsed = !f.collapsed;
            }
        });
        refresh_all();
    }

    pub(crate) fn rename_tab_folder(&self, sender: &NSMenuItem) {
        let Some((space, folder)) = parse_folder_key(sender) else {
            return;
        };
        if self.edit_folder_name(&space, &folder) {
            return;
        }
        let current = folders(Some(&space))
            .into_iter()
            .find(|f| f.id == folder)
            .map_or_else(String::new, |f| f.name);
        self.ask_folder_name(&tr!("sidebar-folder-rename-title"), &current, move |name| {
            rename_folder(&space, &folder, &name);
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
