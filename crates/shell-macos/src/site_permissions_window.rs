// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 「サイトの許可」のウィンドウ。ワークスペースごとに、サイトの通知・カメラ・マイク・位置情報の
//! 許可を一覧にし、変えたり記録を消したりする。
//!
//! 1 行が 1 つのサイト（オリジン）。種類ごとの列のポップアップで「確認する（記録なし）／許可／許可しない」を選ぶ。
//! 最終使用の列で、しばらく使っていないサイトを見分けて消せるようにする。

use std::cell::{OnceCell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBezelStyle, NSColor, NSControlSize,
    NSControlTextEditingDelegate, NSFont, NSLineBreakMode, NSMenu, NSPopUpButton, NSScrollView,
    NSTableCellView, NSTableColumn, NSTableView, NSTableViewDataSource, NSTableViewDelegate,
    NSTableViewStyle, NSTextField, NSUserInterfaceItemIdentification, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSDate, NSDateFormatter, NSDateFormatterStyle, NSInteger, NSObject, NSObjectProtocol, NSPoint,
    NSRect, NSSize, NSSortDescriptor, NSString,
};

use crate::cocoa::{TargetAction, button, menu_item};
use crate::library::index_set_to_vec;
use crate::site_permissions::{self, Permission};
use crate::workspace;

const WINDOW_WIDTH: f64 = 870.0;
const WINDOW_HEIGHT: f64 = 400.0;
const MARGIN: f64 = 12.0;
/// 上端のワークスペースの選択の高さ
const TOP_BAR_HEIGHT: f64 = 26.0;
/// 下端のボタンを置く帯の高さ
const BOTTOM_BAR_HEIGHT: f64 = 44.0;
/// 「ワークスペース:」の幅
const WORKSPACE_LABEL_WIDTH: f64 = 100.0;
/// ワークスペースのポップアップの幅
const WORKSPACE_POPUP_WIDTH: f64 = 220.0;
/// 表の行の高さ（ポップアップが収まる高さ）
const ROW_HEIGHT: f64 = 26.0;
/// サイトの列の幅
const SITE_COLUMN_WIDTH: f64 = 180.0;
/// 種類ごとの列の幅（いちばん長い「許可しない」が収まる幅）
const PERMISSION_COLUMN_WIDTH: f64 = 90.0;

/// 最終使用の列の幅（「2026/12/16 12:34」が収まる幅）
const LAST_USED_COLUMN_WIDTH: f64 = 120.0;

/// サイトの列の識別子（種類ごとの列は Permission::key）
const COLUMN_SITE: &str = "site";

/// 最終使用の列の識別子
const COLUMN_LAST_USED: &str = "lastUsed";

/// ポップアップの項目の並び（tag も同じ順）
const CHOICE_ASK: isize = 0;
const CHOICE_ALLOW: isize = 1;
const CHOICE_DENY: isize = 2;
const CHOICES: [(isize, &str); 3] = [
    (CHOICE_ASK, "確認する"),
    (CHOICE_ALLOW, "許可"),
    (CHOICE_DENY, "許可しない"),
];

thread_local! {
    static WINDOW: OnceCell<Retained<SitePermissionsWindow>> = const { OnceCell::new() };
}

/// 「サイトの許可」のウィンドウを出す。`workspace` のワークスペースを表示する
pub(crate) fn show(mtm: MainThreadMarker, workspace: &str) {
    let window = WINDOW.with(|cell| cell.get_or_init(|| SitePermissionsWindow::new(mtm)).clone());
    window.show(workspace);
}

/// 許可の記録が変わった（尋ねて記録したときも）。開いていて、そのワークスペースを表示していれば読み直す
pub(crate) fn permissions_changed(workspace: &str) {
    if let Some(window) = WINDOW.with(|cell| cell.get().cloned())
        && window.ivars().window.get().is_some()
        && *window.ivars().workspace.borrow() == workspace
    {
        window.reload();
    }
}

/// ワークスペースの一覧が変わった（名前の変更・削除）。開いていればポップアップを合わせる
pub(crate) fn workspaces_changed() {
    if let Some(window) = WINDOW.with(|cell| cell.get().cloned())
        && window.ivars().window.get().is_some()
    {
        let current = window.ivars().workspace.borrow().clone();
        let current = if workspace::get(&current).is_some() {
            current
        } else {
            workspace::first_id()
        };
        window.select_workspace(&current);
    }
}

#[derive(Default)]
pub(crate) struct Ivars {
    /// 表示しているワークスペースの ID
    workspace: RefCell<String>,
    /// 表示しているサイト（行の順）
    origins: RefCell<Vec<String>>,
    window: OnceCell<Retained<NSWindow>>,
    table: OnceCell<Retained<NSTableView>>,
    workspaces: OnceCell<Retained<NSPopUpButton>>,
    /// 一覧が空のときに出す説明
    empty: OnceCell<Retained<NSTextField>>,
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

        /// 列の見出しを押して、並べ替えを変えた
        #[unsafe(method(tableView:sortDescriptorsDidChange:))]
        fn sort_descriptors_did_change(&self, _table_view: &NSTableView, _old: &AnyObject) {
            self.reload();
        }
    }

    unsafe impl NSTableViewDelegate for SitePermissionsWindow {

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
        /// 上端のポップアップでワークスペースを選んだ
        #[unsafe(method(workspaceChanged:))]
        fn workspace_changed(&self, _sender: Option<&AnyObject>) {
            let Some(popup) = self.ivars().workspaces.get() else {
                return;
            };
            let index = usize::try_from(popup.indexOfSelectedItem()).unwrap_or(0);
            if let Some(selected) = workspace::all().into_iter().nth(index) {
                self.select_workspace(&selected.id);
            }
        }

        /// 表の中のポップアップで、許可を選んだ（identifier は種類、tag は行）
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
            let workspace = self.ivars().workspace.borrow().clone();
            let choice = sender.selectedItem().map_or(CHOICE_ASK, |item| item.tag());
            match (choice, permission) {
                (CHOICE_ASK, _) => site_permissions::forget(&workspace, permission, &origin),
                // 通知を許可したら、macOS にも通知を出す許可を求める
                (_, Permission::Notifications) => {
                    crate::notifications::set_permission(&workspace, &origin, choice == CHOICE_ALLOW);
                }
                _ => site_permissions::set(&workspace, permission, &origin, choice == CHOICE_ALLOW),
            }
        }

        /// 「削除」と右クリックの「記録を削除」: 選んだサイトの記録をすべて消す
        #[unsafe(method(forgetSelected:))]
        fn forget_selected(&self, _sender: Option<&AnyObject>) {
            let workspace = self.ivars().workspace.borrow().clone();
            let origins = self.ivars().origins.borrow().clone();
            for row in self.target_rows() {
                if let Some(origin) = origins.get(row) {
                    site_permissions::forget_origin(&workspace, origin);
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
        // SAFETY: ivars を設定した直後の、まだ init していないオブジェクトを NSObject の init で初期化する
        unsafe { msg_send![super(this), init] }
    }

    fn show(&self, workspace: &str) {
        let window = self.ivars().window.get_or_init(|| self.make_window());
        self.select_workspace(workspace);
        window.makeKeyAndOrderFront(None);
    }

    /// ワークスペースを表示する（ポップアップの項目も作り直す）
    fn select_workspace(&self, id: &str) {
        id.clone_into(&mut self.ivars().workspace.borrow_mut());
        if let Some(popup) = self.ivars().workspaces.get() {
            popup.removeAllItems();
            let workspaces = workspace::all();
            for item in &workspaces {
                popup.addItemWithTitle(&NSString::from_str(&item.name));
            }
            let index = workspaces.iter().position(|w| w.id == id).unwrap_or(0);
            popup.selectItemAtIndex(index.cast_signed());
        }
        self.reload();
    }

    fn reload(&self) {
        let workspace = self.ivars().workspace.borrow().clone();
        let mut origins = site_permissions::origins(&workspace);
        // 見出しで選んだ並べ替え（既定はサイトの名前順）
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
                // 記録のない（古い）サイトは、いちばん古いものとして扱う
                origins.sort_by_key(|origin| {
                    site_permissions::last_used(&workspace, origin).unwrap_or(0)
                });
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
    }

    /// 右クリックした行（それが選択中なら選択中のすべての行）。右クリックでなければ選択中の行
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
        // SAFETY: 表の中で使い回すビューを identifier で引くだけ（owner はなし）
        let reused = unsafe { table_view.makeViewWithIdentifier_owner(&identifier, None) };
        let Some(permission) = Permission::from_key(&identifier.to_string()) else {
            let text = if identifier.to_string() == COLUMN_LAST_USED {
                site_permissions::last_used(&self.ivars().workspace.borrow(), &origin)
                    .map_or_else(|| "-".to_owned(), |time| self.format_time(time))
            } else {
                origin.clone()
            };
            // 行の上下の中央に置くため、NSTableCellView の中に文字を置く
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
                        label
                            .leadingAnchor()
                            .constraintEqualToAnchor_constant(&cell.leadingAnchor(), 2.0),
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
        let choice =
            match site_permissions::get(&self.ivars().workspace.borrow(), permission, &origin) {
                None => CHOICE_ASK,
                Some(true) => CHOICE_ALLOW,
                Some(false) => CHOICE_DENY,
            };
        popup.selectItemWithTag(choice);
        popup.setAccessibilityLabel(Some(&NSString::from_str(&format!(
            "{origin}の{}",
            permission.title()
        ))));
        Some(Retained::into_super(Retained::into_super(
            Retained::into_super(popup),
        )))
    }

    /// 最終使用の日時（例: 2026/12/16 12:34）
    fn format_time(&self, time: i64) -> String {
        let formatter = self.ivars().date_formatter.get_or_init(|| {
            let formatter = NSDateFormatter::new();
            formatter.setDateStyle(NSDateFormatterStyle::ShortStyle);
            formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
            formatter
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "UNIX 時間の秒は f64 で正確に表せる"
        )]
        let date = NSDate::dateWithTimeIntervalSince1970(time as f64);
        formatter.stringFromDate(&date).to_string()
    }

    /// 表の中の「確認する／許可／許可しない」のポップアップ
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
        for (tag, title) in CHOICES {
            popup.addItemWithTitle(&NSString::from_str(title));
            if let Some(item) = popup.lastItem() {
                item.setTag(tag);
            }
        }
        popup.setToolTip(Some(&NSString::from_str(permission.title())));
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
        // ウィンドウの幅を変えたら、サイトの列の幅で合わせる
        table.setColumnAutoresizingStyle(
            objc2_app_kit::NSTableViewColumnAutoresizingStyle::FirstColumnOnlyAutoresizingStyle,
        );
        let mut columns = vec![(COLUMN_SITE, "サイト", SITE_COLUMN_WIDTH)];
        columns.extend(
            Permission::ALL
                .iter()
                .map(|p| (p.key(), p.title(), PERMISSION_COLUMN_WIDTH)),
        );
        columns.push((COLUMN_LAST_USED, "最終使用", LAST_USED_COLUMN_WIDTH));
        for (identifier, title, width) in columns {
            let column = NSTableColumn::initWithIdentifier(
                NSTableColumn::alloc(mtm),
                &NSString::from_str(identifier),
            );
            column.setTitle(&NSString::from_str(title));
            column.setWidth(width);
            column.setMinWidth(60.0);
            // サイトと最終使用は、見出しを押して並べ替えられる（最終使用は新しい順から）
            if identifier == COLUMN_SITE || identifier == COLUMN_LAST_USED {
                let descriptor = NSSortDescriptor::sortDescriptorWithKey_ascending(
                    Some(&NSString::from_str(identifier)),
                    identifier == COLUMN_SITE,
                );
                column.setSortDescriptorPrototype(Some(&descriptor));
            }
            table.addTableColumn(&column);
        }
        // SAFETY: self はウィンドウと同じだけ生きる（data source・delegate は弱参照）
        unsafe {
            table.setDataSource(Some(ProtocolObject::from_ref(self)));
            table.setDelegate(Some(ProtocolObject::from_ref(self)));
        }
        let menu = NSMenu::new(mtm);
        let item = menu_item(mtm, "記録を削除", None, "");
        item.set_target_action(self, sel!(forgetSelected:));
        menu.addItem(&item);
        // SAFETY: メニューは作ったばかりの有効なもの
        unsafe { table.setMenu(Some(&menu)) };
        table
    }

    /// 下端の説明と「削除」
    fn add_bottom_bar(&self, content: &NSView, size: NSSize) {
        let mtm = self.mtm();
        let note = NSTextField::labelWithString(
            &NSString::from_str("「確認する」にすると、次に求められたときにまた尋ねます"),
            mtm,
        );
        note.setTextColor(Some(&NSColor::secondaryLabelColor()));
        note.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        note.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let forget = button(mtm, "削除", self, sel!(forgetSelected:));
        forget.setBezelStyle(NSBezelStyle::Push);
        forget.setFont(Some(&NSFont::systemFontOfSize(NSFont::systemFontSize())));
        forget.setToolTip(Some(&NSString::from_str(
            "選んだサイトの記録をすべて削除する",
        )));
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
        note.setFrame(NSRect::new(
            NSPoint::new(MARGIN, (BOTTOM_BAR_HEIGHT - 16.0) / 2.0),
            NSSize::new(size.width - MARGIN * 3.0 - button_size.width, 16.0),
        ));
        note.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&note);
    }

    fn make_window(&self) -> Retained<NSWindow> {
        let mtm = self.mtm();
        let window = crate::ui::make_panel_window(
            mtm,
            NSSize::new(WINDOW_WIDTH, WINDOW_HEIGHT),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable,
            "サイトの許可",
        );
        window.setMinSize(NSSize::new(WINDOW_WIDTH, 240.0));
        window.center();
        window.setFrameAutosaveName(&NSString::from_str("noctis.sitePermissions"));
        let content = window.contentView().expect("window has a content view");
        let size = content.bounds().size;
        let top = size.height - MARGIN - TOP_BAR_HEIGHT;

        // 上端の「ワークスペース:」とポップアップ
        let label = NSTextField::labelWithString(&NSString::from_str("ワークスペース:"), mtm);
        label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
        label.setFrame(NSRect::new(
            NSPoint::new(MARGIN, top + 4.0),
            NSSize::new(WORKSPACE_LABEL_WIDTH, 18.0),
        ));
        label.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        content.addSubview(&label);
        let popup = NSPopUpButton::new(mtm);
        popup.setFrame(NSRect::new(
            NSPoint::new(MARGIN + WORKSPACE_LABEL_WIDTH + 6.0, top),
            NSSize::new(WORKSPACE_POPUP_WIDTH, TOP_BAR_HEIGHT),
        ));
        popup.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        popup.set_target_action(self, sel!(workspaceChanged:));
        content.addSubview(&popup);

        // 一覧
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

        // 一覧が空のときの説明
        let empty = NSTextField::labelWithString(
            &NSString::from_str("このワークスペースには、記録したサイトの許可がありません"),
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

        self.add_bottom_bar(&content, size);

        let _ = self.ivars().table.set(table);
        let _ = self.ivars().workspaces.set(popup);
        let _ = self.ivars().empty.set(empty);
        window
    }
}
