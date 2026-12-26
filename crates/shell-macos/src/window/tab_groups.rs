// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pinned tabs and tab folders. Folder lists are saved in each space's folder; tab membership
//! is saved in the session. Private windows have no folders.

use noctis_core::tab_layout::{Placement, Section};
use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEvent, NSImageView, NSLineBreakMode, NSMenu, NSMenuItem,
    NSResponder, NSStackView, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSSize, NSString};

use super::site_stacks::{site_host, stack_name, tab_title, tab_url};
use super::{TabId, WindowController, all_controllers, controller_for_view, save_all_sessions};
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::space::SpaceId;
use crate::swift_ui::contract::SidebarUpdate;
use crate::ui::tokens::{color, radius, spacing};
use crate::ui::{is_same_object, symbol_image};

/// In the space's folder.
const FOLDERS_FILE: &str = "tab-folders.json";
const FOLDERS_VERSION: u32 = 1;

/// Folder header height, also used as the indent of tabs in a folder.
pub(crate) const FOLDER_HEADER_HEIGHT: f64 = 28.0;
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
        let shown = self.sidebar_in_swift() && !self.ivars().sidebar_compact.get();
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

    fn toggle_folder_or_stack(&self, view: &FolderHeaderView) {
        let found = self
            .ivars()
            .folder_headers
            .borrow()
            .iter()
            .find(|h| is_same_object(&*h.view, view))
            .map(|h| (h.space.clone(), h.id.clone()));
        if let Some((space, folder)) = found {
            Self::toggle_folder(&space, &folder);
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
        let menu = self.folder_menu(space, folder);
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
