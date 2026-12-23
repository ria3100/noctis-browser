// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! "Site permissions" list in settings: for the chosen space, lists the permissions of its profile
//! and the space's own agent permissions per origin, with a popup per kind to change them and a
//! last-used column for spotting stale sites to remove. Spaces sharing a profile show the same site
//! permissions; the agent column is titled with the space's name.

use std::cell::{OnceCell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBezelStyle, NSButton, NSColor, NSControlSize,
    NSControlTextEditingDelegate, NSFont, NSLineBreakMode, NSMenu, NSPopUpButton, NSScrollView,
    NSTableCellView, NSTableColumn, NSTableView, NSTableViewDataSource, NSTableViewDelegate,
    NSTableViewStyle, NSTextField, NSUserInterfaceItemIdentification, NSView,
};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSDateFormatterStyle, NSInteger, NSNotification, NSObject,
    NSObjectProtocol, NSPoint, NSRect, NSSize, NSSortDescriptor, NSString,
};

use crate::cocoa::{TargetAction, button, menu_item};
use crate::library::index_set_to_vec;
use crate::site_permissions::{self, Permission};
use crate::space::{self, ProfileId, SpaceId};
use crate::ui::tokens::spacing;

/// Initial size; subviews autoresize to fit the host view.
const PAGE_WIDTH: f64 = 870.0;
const PAGE_HEIGHT: f64 = 400.0;
const MARGIN: f64 = spacing::MEDIUM;
const TOP_BAR_HEIGHT: f64 = 26.0;
const BOTTOM_BAR_HEIGHT: f64 = 44.0;
const SPACE_LABEL_WIDTH: f64 = 100.0;
const SPACE_POPUP_WIDTH: f64 = 220.0;
/// Tall enough to fit a popup.
const ROW_HEIGHT: f64 = 26.0;
const SITE_COLUMN_WIDTH: f64 = 180.0;
/// Fits the longest choice ("Deny").
const PERMISSION_COLUMN_WIDTH: f64 = 90.0;
/// Its title includes the space name.
const AGENT_COLUMN_WIDTH: f64 = 140.0;

/// Fits "2026/12/16 12:34".
const LAST_USED_COLUMN_WIDTH: f64 = 120.0;

/// Per-kind columns use `Permission::key` as their identifier.
const COLUMN_SITE: &str = "site";

const COLUMN_LAST_USED: &str = "lastUsed";

/// Popup item order; tags follow the same order.
const CHOICE_ASK: isize = 0;
const CHOICE_ALLOW: isize = 1;
const CHOICE_DENY: isize = 2;
const CHOICES: [isize; 3] = [CHOICE_ASK, CHOICE_ALLOW, CHOICE_DENY];

fn choice_title(choice: isize) -> String {
    match choice {
        CHOICE_ALLOW => tr!("privacy-allow"),
        CHOICE_DENY => tr!("privacy-deny"),
        _ => tr!("privacy-choice-ask"),
    }
}

thread_local! {
    /// Lists shown in settings, one per window; closed ones drop out via the weak reference.
    static PAGES: RefCell<Vec<objc2::rc::Weak<SitePermissionsWindow>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct SitePermissionsPage {
    pub(crate) controller: Retained<SitePermissionsWindow>,
    pub(crate) view: Retained<NSView>,
}

pub(crate) fn make_page(mtm: MainThreadMarker, space: &SpaceId) -> SitePermissionsPage {
    let controller = SitePermissionsWindow::new(mtm);
    let view = NSView::initWithFrame(
        NSView::alloc(mtm),
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(PAGE_WIDTH, PAGE_HEIGHT)),
    );
    controller.build(&view);
    controller.select_space(space);
    PAGES.with(|pages| {
        let mut pages = pages.borrow_mut();
        pages.retain(|p| p.load().is_some());
        pages.push(objc2::rc::Weak::from_retained(&controller));
    });
    SitePermissionsPage { controller, view }
}

impl SitePermissionsPage {
    pub(crate) fn show_space(&self, space: &SpaceId) {
        self.controller.select_space(space);
    }
}

fn each_page(f: impl Fn(&SitePermissionsWindow)) {
    let pages: Vec<_> = PAGES.with(|pages| {
        pages
            .borrow()
            .iter()
            .filter_map(objc2::rc::Weak::load)
            .collect()
    });
    for page in pages {
        f(&page);
    }
}

/// Called when permission records change (including after a prompt).
pub(crate) fn permissions_changed() {
    each_page(SitePermissionsWindow::reload);
}

pub(crate) fn spaces_changed() {
    each_page(|page| {
        let current = page
            .ivars()
            .space
            .borrow()
            .clone()
            .filter(|id| space::get(id).is_some())
            .unwrap_or_else(space::first_id);
        page.select_space(&current);
    });
}

#[derive(Default)]
pub(crate) struct Ivars {
    space: RefCell<Option<SpaceId>>,
    origins: RefCell<Vec<String>>,
    table: OnceCell<Retained<NSTableView>>,
    spaces: OnceCell<Retained<NSPopUpButton>>,
    empty: OnceCell<Retained<NSTextField>>,
    forget: OnceCell<Retained<NSButton>>,
    date_formatter: OnceCell<Retained<NSDateFormatter>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSitePermissionsWindow"]
    #[ivars = Ivars]
    pub(crate) struct SitePermissionsWindow;

    unsafe impl NSObjectProtocol for SitePermissionsWindow {}

    unsafe impl NSControlTextEditingDelegate for SitePermissionsWindow {}

    unsafe impl NSTableViewDataSource for SitePermissionsWindow {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _table_view: &NSTableView) -> NSInteger {
            self.ivars().origins.borrow().len().cast_signed()
        }

        #[unsafe(method(tableView:sortDescriptorsDidChange:))]
        fn sort_descriptors_did_change(&self, _table_view: &NSTableView, _old: &AnyObject) {
            self.reload();
        }
    }

    unsafe impl NSTableViewDelegate for SitePermissionsWindow {
        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_did_change(&self, _notification: &NSNotification) {
            self.refresh_forget_button();
        }

        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for_cell(
            &self,
            table_view: &NSTableView,
            column: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            column.and_then(|column| self.cell_view(table_view, column, row))
        }
    }

    impl SitePermissionsWindow {
        #[unsafe(method(spaceChanged:))]
        fn space_changed(&self, _sender: Option<&AnyObject>) {
            let Some(popup) = self.ivars().spaces.get() else {
                return;
            };
            let index = usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            if let Some(selected) = space::all().into_iter().nth(index) {
                self.select_space(&selected.id);
            }
        }

        /// The identifier is the permission kind; the tag is the row.
        #[unsafe(method(permissionChanged:))]
        fn permission_changed(&self, sender: &NSPopUpButton) {
            let Some(permission) = sender
                .identifier()
                .and_then(|id| Permission::from_key(&id.to_string()))
            else {
                return;
            };
            let Some(origin) = usize::try_from(sender.tag())
                .ok()
                .and_then(|row| self.ivars().origins.borrow().get(row).cloned())
            else {
                return;
            };
            let (Some(space), Some(profile)) = (self.space(), self.profile()) else {
                return;
            };
            let choice = sender.selectedItem().map_or(CHOICE_ASK, |item| item.tag());
            let allowed = choice == CHOICE_ALLOW;
            match (choice, permission) {
                (CHOICE_ASK, Permission::AgentActions) => {
                    site_permissions::forget_agent(&space, &origin);
                }
                (_, Permission::AgentActions) => {
                    site_permissions::set_agent_allowed(&space, &origin, allowed);
                }
                (CHOICE_ASK, _) => site_permissions::forget(&profile, permission, &origin),
                // Allowing notifications also requests macOS notification permission.
                (_, Permission::Notifications) => {
                    crate::notifications::set_permission(&profile, &origin, allowed);
                }
                _ => site_permissions::set(&profile, permission, &origin, allowed),
            }
        }

        /// Delete button and context menu item: forgets all records of the selected sites.
        #[unsafe(method(forgetSelected:))]
        fn forget_selected(&self, _sender: Option<&AnyObject>) {
            let (Some(space), Some(profile)) = (self.space(), self.profile()) else {
                return;
            };
            let origins = self.ivars().origins.borrow().clone();
            for row in self.target_rows() {
                if let Some(origin) = origins.get(row) {
                    site_permissions::forget_origin(&profile, origin);
                    site_permissions::forget_agent(&space, origin);
                }
            }
        }

        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, _item: &objc2_app_kit::NSMenuItem) -> bool {
            !self.target_rows().is_empty()
        }
    }
);

impl SitePermissionsWindow {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars::default());
        // SAFETY: Initializes a freshly allocated object with ivars set using NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn space(&self) -> Option<SpaceId> {
        self.ivars().space.borrow().clone()
    }

    /// The profile whose site permissions the page shows: the selected space's.
    fn profile(&self) -> Option<ProfileId> {
        space::profile_of(self.ivars().space.borrow().as_ref()?)
    }

    /// When the site last used a permission, in the profile or by an agent in the space.
    fn last_used(&self, origin: &str) -> Option<i64> {
        let profile = self
            .profile()
            .and_then(|profile| site_permissions::last_used(&profile, origin));
        let agent = self
            .space()
            .and_then(|space| site_permissions::agent_last_used(&space, origin));
        profile.max(agent)
    }

    fn agent_column_title(&self) -> String {
        let name = self
            .space()
            .and_then(|id| space::get(&id))
            .map_or_default(|s| s.name);
        tr!("privacy-permission-agent-actions-in-space", space = name)
    }

    fn select_space(&self, id: &SpaceId) {
        *self.ivars().space.borrow_mut() = Some(id.clone());
        if let Some(popup) = self.ivars().spaces.get() {
            popup.removeAllItems();
            let spaces = space::all();
            for item in &spaces {
                crate::cocoa::add_popup_item(popup, &space::space_label(item));
            }
            let index = spaces.iter().position(|w| w.id == *id).unwrap_or(0);
            popup.selectItemAtIndex(index.cast_signed());
        }
        if let Some(column) = self.ivars().table.get().and_then(|table| {
            table.tableColumnWithIdentifier(&NSString::from_str(Permission::AgentActions.key()))
        }) {
            let title = NSString::from_str(&self.agent_column_title());
            column.setTitle(&title);
            column.setHeaderToolTip(Some(&title));
        }
        self.reload();
    }

    fn reload(&self) {
        let mut origins = self
            .profile()
            .map_or_default(|p| site_permissions::origins(&p));
        origins.extend(
            self.space()
                .map_or_default(|s| site_permissions::agent_origins(&s)),
        );
        origins.sort();
        origins.dedup();
        let sort = self
            .ivars()
            .table
            .get()
            .and_then(|table| table.sortDescriptors().firstObject())
            .map(|descriptor| {
                (
                    descriptor.key().map_or_default(|key| key.to_string()),
                    descriptor.ascending(),
                )
            });
        if let Some((key, ascending)) = sort {
            if key == COLUMN_LAST_USED {
                // Sites without a record sort as the oldest.
                origins.sort_by_key(|origin| self.last_used(origin).unwrap_or(0));
            }
            if !ascending {
                origins.reverse();
            }
        }
        if let Some(empty) = self.ivars().empty.get() {
            empty.setHidden(!origins.is_empty());
        }
        *self.ivars().origins.borrow_mut() = origins;
        if let Some(table) = self.ivars().table.get() {
            table.reloadData();
        }
        self.refresh_forget_button();
    }

    fn refresh_forget_button(&self) {
        if let (Some(forget), Some(table)) = (self.ivars().forget.get(), self.ivars().table.get()) {
            forget.setEnabled(table.numberOfSelectedRows() > 0);
        }
    }

    /// The right-clicked row (or all selected rows if it is selected); the selected rows otherwise.
    fn target_rows(&self) -> Vec<usize> {
        let Some(table) = self.ivars().table.get() else {
            return Vec::new();
        };
        let selected = index_set_to_vec(&table.selectedRowIndexes());
        match usize::try_from(table.clickedRow()) {
            Ok(clicked) if !selected.contains(&clicked) => vec![clicked],
            _ => selected,
        }
    }

    fn cell_view(
        &self,
        table_view: &NSTableView,
        column: &NSTableColumn,
        row: NSInteger,
    ) -> Option<Retained<NSView>> {
        let identifier = column.identifier();
        let origin = self
            .ivars()
            .origins
            .borrow()
            .get(usize::try_from(row).ok()?)?
            .clone();
        let mtm = self.mtm();
        // SAFETY: Only looks up a reusable view by identifier, with no owner.
        let reused = unsafe { table_view.makeViewWithIdentifier_owner(&identifier, None) };
        let Some(permission) = Permission::from_key(&identifier.to_string()) else {
            let text = if identifier.to_string() == COLUMN_LAST_USED {
                self.last_used(&origin)
                    .map_or_else(|| "-".to_owned(), |time| self.format_time(time))
            } else {
                origin.clone()
            };
            // Wrap the text in an NSTableCellView to center it vertically.
            let cell = reused
                .and_then(|view| view.downcast::<NSTableCellView>().ok())
                .unwrap_or_else(|| {
                    let cell = NSTableCellView::new(mtm);
                    cell.setIdentifier(Some(&identifier));
                    let label = NSTextField::labelWithString(&NSString::new(), mtm);
                    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                    label.setTranslatesAutoresizingMaskIntoConstraints(false);
                    cell.addSubview(&label);
                    for constraint in [
                        label.leadingAnchor().constraintEqualToAnchor_constant(
                            &cell.leadingAnchor(),
                            spacing::TIGHT,
                        ),
                        label
                            .trailingAnchor()
                            .constraintEqualToAnchor(&cell.trailingAnchor()),
                        label
                            .centerYAnchor()
                            .constraintEqualToAnchor(&cell.centerYAnchor()),
                    ] {
                        constraint.setActive(true);
                    }
                    cell
                });
            if let Some(label) = cell
                .subviews()
                .firstObject()
                .and_then(|view| view.downcast::<NSTextField>().ok())
            {
                label.setStringValue(&NSString::from_str(&text));
                if identifier.to_string() == COLUMN_LAST_USED {
                    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
                }
            }
            return Some(Retained::into_super(cell));
        };
        let popup = reused
            .and_then(|view| view.downcast::<NSPopUpButton>().ok())
            .unwrap_or_else(|| self.make_choice_popup(&identifier, permission));
        popup.setTag(row);
        let saved = if permission == Permission::AgentActions {
            self.space()
                .and_then(|space| site_permissions::agent_allowed(&space, &origin))
        } else {
            self.profile()
                .and_then(|profile| site_permissions::get(&profile, permission, &origin))
        };
        let choice = match saved {
            None => CHOICE_ASK,
            Some(true) => CHOICE_ALLOW,
            Some(false) => CHOICE_DENY,
        };
        popup.selectItemWithTag(choice);
        popup.setAccessibilityLabel(Some(&NSString::from_str(&tr!(
            "privacy-permission-for-site",
            site = origin.as_str(),
            permission = permission.title()
        ))));
        Some(Retained::into_super(Retained::into_super(
            Retained::into_super(popup),
        )))
    }

    fn format_time(&self, time: i64) -> String {
        let formatter = self.ivars().date_formatter.get_or_init(|| {
            let formatter = NSDateFormatter::new();
            formatter.setDateStyle(NSDateFormatterStyle::ShortStyle);
            formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
            formatter.setLocale(Some(&crate::library::ui_locale()));
            formatter
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "UNIX time in seconds is exactly representable as f64"
        )]
        let date = NSDate::dateWithTimeIntervalSince1970(time as f64);
        formatter.stringFromDate(&date).to_string()
    }

    fn make_choice_popup(
        &self,
        identifier: &NSString,
        permission: Permission,
    ) -> Retained<NSPopUpButton> {
        let mtm = self.mtm();
        let popup = NSPopUpButton::new(mtm);
        popup.setIdentifier(Some(identifier));
        popup.setControlSize(NSControlSize::Small);
        popup.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        popup.setBordered(false);
        for tag in CHOICES {
            popup.addItemWithTitle(&NSString::from_str(&choice_title(tag)));
            if let Some(item) = popup.lastItem() {
                item.setTag(tag);
            }
        }
        let title = if permission == Permission::AgentActions {
            self.agent_column_title()
        } else {
            permission.title()
        };
        popup.setToolTip(Some(&NSString::from_str(&title)));
        popup.set_target_action(self, sel!(permissionChanged:));
        popup
    }

    fn make_table(&self) -> Retained<NSTableView> {
        let mtm = self.mtm();
        let table = NSTableView::initWithFrame(NSTableView::alloc(mtm), NSRect::ZERO);
        table.setStyle(NSTableViewStyle::FullWidth);
        table.setUsesAlternatingRowBackgroundColors(true);
        table.setAllowsMultipleSelection(true);
        table.setRowHeight(ROW_HEIGHT);
        // When the window resizes, absorb the change in the site column.
        table.setColumnAutoresizingStyle(
            objc2_app_kit::NSTableViewColumnAutoresizingStyle::FirstColumnOnlyAutoresizingStyle,
        );
        let mut columns = vec![(COLUMN_SITE, tr!("privacy-column-site"), SITE_COLUMN_WIDTH)];
        columns.extend(Permission::ALL.iter().map(|&p| {
            if p == Permission::AgentActions {
                (p.key(), self.agent_column_title(), AGENT_COLUMN_WIDTH)
            } else {
                (p.key(), p.title(), PERMISSION_COLUMN_WIDTH)
            }
        }));
        columns.push((
            COLUMN_LAST_USED,
            tr!("privacy-column-last-used"),
            LAST_USED_COLUMN_WIDTH,
        ));
        for (identifier, title, width) in columns {
            let column = NSTableColumn::initWithIdentifier(
                NSTableColumn::alloc(mtm),
                &NSString::from_str(identifier),
            );
            column.setTitle(&NSString::from_str(&title));
            column.setWidth(width);
            column.setMinWidth(60.0);
            // Site and last-used columns are sortable (last-used starts newest first).
            if identifier == COLUMN_SITE || identifier == COLUMN_LAST_USED {
                let descriptor = NSSortDescriptor::sortDescriptorWithKey_ascending(
                    Some(&NSString::from_str(identifier)),
                    identifier == COLUMN_SITE,
                );
                column.setSortDescriptorPrototype(Some(&descriptor));
            }
            table.addTableColumn(&column);
        }
        // SAFETY: self lives as long as the window; data source and delegate are weak.
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(self)));
            table.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        let menu = NSMenu::new(mtm);
        let item = menu_item(mtm, &tr!("privacy-forget-record"), None, "");
        item.set_target_action(self, sel!(forgetSelected:));
        menu.addItem(&item);
        // SAFETY: The menu was just created and is valid.
        unsafe { table.setMenu(Some(&menu)) };
        table
    }

    fn add_bottom_bar(&self, content: &NSView, size: NSSize) {
        let mtm = self.mtm();
        let note = NSTextField::labelWithString(
            &NSString::from_str(&tr!("privacy-site-permissions-note")),
            mtm,
        );
        note.setTextColor(Some(&NSColor::secondaryLabelColor()));
        note.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        note.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let forget = button(mtm, &tr!("privacy-forget"), self, sel!(forgetSelected:));
        forget.setBezelStyle(NSBezelStyle::Push);
        forget.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        forget.setToolTip(Some(&NSString::from_str(&tr!("privacy-forget-tooltip"))));
        forget.sizeToFit();
        let button_size = forget.frame().size;
        forget.setFrameOrigin(NSPoint::new(
            size.width - MARGIN - button_size.width,
            (BOTTOM_BAR_HEIGHT - button_size.height) / 2.0,
        ));
        forget.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&forget);
        let _ = self.ivars().forget.set(forget);
        self.refresh_forget_button();
        note.setFrame(NSRect::new(
            NSPoint::new(MARGIN, (BOTTOM_BAR_HEIGHT - 16.0) / 2.0),
            NSSize::new(size.width - MARGIN * 3.0 - button_size.width, 16.0),
        ));
        note.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&note);
    }

    fn build(&self, content: &NSView) {
        let mtm = self.mtm();
        let size = content.bounds().size;
        let top = size.height - MARGIN - TOP_BAR_HEIGHT;

        let label =
            NSTextField::labelWithString(&NSString::from_str(&tr!("privacy-space-label")), mtm);
        label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
        label.setFrame(NSRect::new(
            NSPoint::new(MARGIN, top + 4.0),
            NSSize::new(SPACE_LABEL_WIDTH, 18.0),
        ));
        label.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        content.addSubview(&label);
        let popup = NSPopUpButton::new(mtm);
        popup.setFrame(NSRect::new(
            NSPoint::new(MARGIN + SPACE_LABEL_WIDTH + 6.0, top),
            NSSize::new(SPACE_POPUP_WIDTH, TOP_BAR_HEIGHT),
        ));
        popup.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        popup.set_target_action(self, sel!(spaceChanged:));
        content.addSubview(&popup);

        let table = self.make_table();
        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, BOTTOM_BAR_HEIGHT),
                NSSize::new(size.width, top - MARGIN - BOTTOM_BAR_HEIGHT),
            ),
        );
        scroll.setHasVerticalScroller(true);
        scroll.setDocumentView(Some(&table));
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(&scroll);

        let empty = NSTextField::labelWithString(
            &NSString::from_str(&tr!("privacy-site-permissions-empty")),
            mtm,
        );
        empty.setTextColor(Some(&NSColor::secondaryLabelColor()));
        empty.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        let scroll_frame = scroll.frame();
        empty.setFrame(NSRect::new(
            NSPoint::new(
                MARGIN,
                scroll_frame.origin.y + scroll_frame.size.height / 2.0 - 10.0,
            ),
            NSSize::new(size.width - MARGIN * 2.0, 20.0),
        ));
        empty.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewMinYMargin
                | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&empty);

        self.add_bottom_bar(content, size);

        let _ = self.ivars().table.set(table);
        let _ = self.ivars().spaces.set(popup);
        let _ = self.ivars().empty.set(empty);
    }
}
