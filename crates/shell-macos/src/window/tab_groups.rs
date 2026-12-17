// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! タブのピン留めとフォルダ。
//!
//! ピン留めしたタブはスペースの先頭に並べ、閉じるボタンの代わりにピンを出す（押すと外す）。
//! フォルダはスペースの中でタブをまとめる見出しで、押すとたたむ。フォルダの一覧（名前・たたんでいるか）は
//! スペースごとに NSUserDefaults に保存し、タブがどのフォルダに入っているかはセッションに保存する。
//! プライベートウィンドウではフォルダを使わない。

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSBox, NSBoxType, NSColor, NSEvent, NSImageView, NSLineBreakMode, NSMenu, NSMenuItem,
    NSModalResponse, NSModalResponseOK, NSResponder, NSStackView, NSTextField, NSTitlePosition,
    NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSSize, NSString, NSUserDefaults};

use super::{TabId, WindowController, all_controllers, controller_for_view, save_all_sessions};
use crate::cocoa::{TargetAction, menu_item, set_represented_object};
use crate::ui::{is_same_object, symbol_image};

/// フォルダの一覧（NSUserDefaults のキーの頭。後ろにスペースの ID を付ける。値は JSON の文字列）
const DEFAULTS_FOLDERS: &str = "TabFolders.";

/// フォルダの見出しの高さと、フォルダに入れたタブの字下げ
pub(crate) const FOLDER_HEADER_HEIGHT: f64 = 28.0;
pub(crate) const FOLDER_INDENT: f64 = 14.0;

/// 新しいフォルダの名前の初期値
const DEFAULT_FOLDER_NAME: &str = "新しいフォルダ";

/// 名前を入れる欄の幅
const NAME_FIELD_WIDTH: f64 = 260.0;

#[derive(Clone)]
pub(crate) struct Folder {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) collapsed: bool,
}

thread_local! {
    /// 読み込んだフォルダの一覧（スペースの ID ごと）
    static FOLDERS: RefCell<HashMap<String, Vec<Folder>>> = RefCell::new(HashMap::new());
}

/// スペースのフォルダの一覧（プライベートウィンドウは空）
pub(crate) fn folders(space: Option<&str>) -> Vec<Folder> {
    let Some(space) = space else {
        return Vec::new();
    };
    FOLDERS.with(|cache| {
        cache
            .borrow_mut()
            .entry(space.to_owned())
            .or_insert_with(|| load(space))
            .clone()
    })
}

fn load(space: &str) -> Vec<Folder> {
    if crate::profile::is_temporary() {
        return Vec::new();
    }
    let Some(json) = NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str(&format!("{DEFAULTS_FOLDERS}{space}")))
    else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str(&json.to_string()) else {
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

fn save(space: &str, list: Vec<Folder>) {
    if !crate::profile::is_temporary() {
        let json = serde_json::Value::Array(
            list.iter()
                .map(
                    |f| serde_json::json!({ "id": f.id, "name": f.name, "collapsed": f.collapsed }),
                )
                .collect(),
        );
        // SAFETY: NSString（プロパティリストとして保存できる値）を入れる
        unsafe {
            NSUserDefaults::standardUserDefaults().setObject_forKey(
                Some(&NSString::from_str(&json.to_string())),
                &NSString::from_str(&format!("{DEFAULTS_FOLDERS}{space}")),
            );
        }
    }
    FOLDERS.with(|cache| cache.borrow_mut().insert(space.to_owned(), list));
}

/// フォルダの一覧を変える
fn update(space: &str, change: impl FnOnce(&mut Vec<Folder>)) {
    let mut list = folders(Some(space));
    change(&mut list);
    save(space, list);
}

/// フォルダをたたんでいれば開く（ほかのウィンドウの一覧は、次に並べ直すときに合う）
pub(crate) fn expand_folder(space: &str, folder: &str) {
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

/// スペースに `name` のフォルダを作る（開いた状態）。フォルダの ID を返す
pub(crate) fn create_folder(space: &str, name: &str) -> String {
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

/// スペースを消したとき、そのスペースのフォルダも消す
pub(crate) fn remove_space(space: &str) {
    NSUserDefaults::standardUserDefaults()
        .removeObjectForKey(&NSString::from_str(&format!("{DEFAULTS_FOLDERS}{space}")));
    FOLDERS.with(|cache| cache.borrow_mut().remove(space));
}

/// すべてのウィンドウのサイドバーを作り直す（フォルダは同じスペースを開いた別のウィンドウにも出る）
fn refresh_all() {
    for controller in all_controllers() {
        controller.sort_tabs_by_space();
        controller.refresh_tab_list();
    }
    save_all_sessions();
}

define_class!(
    /// サイドバーのフォルダの見出し（押すとたたむ / 開く）
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisFolderHeaderView"]
    pub(crate) struct FolderHeaderView;

    impl FolderHeaderView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: 親クラスの hitTest: を同じ引数で呼ぶ（戻り値はビューまたは nil）
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            // 中のアイコンや名前ではなく、見出しで受け取る
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.toggle_folder_of_header(self);
            }
        }
    }
);

/// サイドバーのフォルダの見出し
pub(crate) struct FolderHeader {
    pub(crate) space: String,
    pub(crate) id: String,
    pub(crate) view: Retained<FolderHeaderView>,
    title: Retained<NSTextField>,
    chevron: Retained<NSImageView>,
}

/// メニューの項目に持たせる、フォルダを示す文字列（スペースの ID とフォルダの ID）
fn folder_key(space: &str, folder: &str) -> Retained<NSString> {
    NSString::from_str(&format!("{space}\t{folder}"))
}

fn parse_folder_key(sender: &NSMenuItem) -> Option<(String, String)> {
    let key = sender
        .representedObject()?
        .downcast::<NSString>()
        .ok()?
        .to_string();
    let (space, folder) = key.split_once('\t')?;
    Some((space.to_owned(), folder.to_owned()))
}

impl WindowController {
    /// タブのピン留めを切り替える（ピン留めしたらフォルダから出す）
    pub(crate) fn toggle_pin(&self, id: TabId) {
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
        {
            tab.pinned = !tab.pinned;
            if tab.pinned {
                tab.folder = None;
            }
        }
        self.sort_tabs_by_space();
        self.refresh_tab_list();
        save_all_sessions();
    }

    /// タブをフォルダに入れる（None ならフォルダから出す）
    pub(crate) fn set_tab_folder(&self, id: TabId, folder: Option<String>) {
        if let Some(tab) = self
            .ivars()
            .tabs
            .borrow_mut()
            .iter_mut()
            .find(|t| t.id == id)
        {
            if folder.is_some() {
                tab.pinned = false;
            }
            tab.folder = folder;
        }
        self.sort_tabs_by_space();
        self.refresh_tab_list();
        save_all_sessions();
    }

    /// 名前を聞くシートを出す（OK なら入れた名前で on_name を呼ぶ）
    fn ask_folder_name(&self, message: &str, initial: &str, on_name: impl Fn(String) + 'static) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(message));
        let field = NSTextField::textFieldWithString(&NSString::from_str(initial), mtm);
        field.setFrameSize(NSSize::new(NAME_FIELD_WIDTH, 22.0));
        alert.setAccessoryView(Some(&field));
        alert.addButtonWithTitle(&NSString::from_str("OK"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        alert.window().setInitialFirstResponder(Some(&field));
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            // 最初のボタン（OK）は NSAlertFirstButtonReturn（1000）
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

    /// 新しいフォルダを作って、タブを入れる
    fn new_folder_with_tab(&self, id: TabId) {
        let Some(space) = self.tab_space(id) else {
            return;
        };
        let this = self.retain();
        self.ask_folder_name("新しいフォルダ", DEFAULT_FOLDER_NAME, move |name| {
            let folder = uuid_string();
            update(&space, |list| {
                list.push(Folder {
                    id: folder.clone(),
                    name,
                    collapsed: false,
                });
            });
            this.set_tab_folder(id, Some(folder));
            refresh_all();
        });
    }

    fn tab_space(&self, id: TabId) -> Option<String> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.space.clone())
    }

    /// タブの入ったフォルダを、たたんでいれば開く。
    /// Split View の右のタブは左のタブと並ぶので、左のタブのフォルダを開く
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
            .and_then(|t| Some((t.space.clone()?, t.folder.clone()?)));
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

    /// フォルダの見出しを押した
    fn toggle_folder_of_header(&self, view: &FolderHeaderView) {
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
            // 同じサイトのタブのまとめの見出し（同じビューの型を使う）
            self.toggle_stack_of_header(view);
        }
    }

    /// サイドバーのフォルダの見出し（なければ作る）。名前と ▸ / ▾ を合わせる
    pub(crate) fn folder_header(
        &self,
        tab_list: &NSStackView,
        space: &str,
        folder: &Folder,
        text_alpha: f64,
    ) -> Retained<FolderHeaderView> {
        let index = self
            .ivars()
            .folder_headers
            .borrow()
            .iter()
            .position(|h| h.space == space && h.id == folder.id);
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
            ("chevron.right", "開く")
        } else {
            ("chevron.down", "たたむ")
        };
        header
            .chevron
            .setImage(symbol_image(symbol, label).as_deref());
        header
            .view
            .setToolTip(Some(&NSString::from_str(&folder.name)));
        header.view.clone()
    }

    /// なくなったフォルダの見出しを外す
    pub(crate) fn prune_folder_headers(&self, keep: &[(String, String)]) {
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
        space: &str,
        folder: &str,
    ) -> FolderHeader {
        let mtm = self.mtm();
        // SAFETY: FolderHeaderView は NSBox の子クラスで、init で使える状態になる
        let view: Retained<FolderHeaderView> =
            unsafe { msg_send![FolderHeaderView::alloc(mtm), init] };
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image("folder", "フォルダ").as_deref());
        icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setTextColor(Some(&NSColor::secondaryLabelColor()));
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let chevron = NSImageView::new(mtm);
        chevron.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
        let views: [&NSView; 3] = [&icon, &title, &chevron];
        let stack =
            NSStackView::stackViewWithViews(&objc2_foundation::NSArray::from_slice(&views), mtm);
        stack.setSpacing(8.0);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&stack);
        tab_list.addArrangedSubview(&view);
        for constraint in [
            view.heightAnchor()
                .constraintEqualToConstant(FOLDER_HEADER_HEIGHT),
            view.widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            stack
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), 10.0),
            stack
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(&content.trailingAnchor(), -8.0),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        // 右クリックで、名前の変更と削除
        let menu = NSMenu::new(mtm);
        for (title, action) in [
            ("名前を変更…", sel!(renameTabFolder:)),
            ("フォルダを削除", sel!(deleteTabFolder:)),
        ] {
            let item = menu_item(mtm, title, None, "");
            item.set_target_action(self, action);
            set_represented_object(&item, &folder_key(space, folder));
            menu.addItem(&item);
        }
        // SAFETY: 見出しのビューが右クリックで出すメニューを入れるだけ（見出しが持つ）
        unsafe { view.setMenu(Some(&menu)) };
        FolderHeader {
            space: space.to_owned(),
            id: folder.to_owned(),
            view,
            title,
            chevron,
        }
    }

    /// 「名前を変更…」（フォルダの見出しの右クリック）
    pub(crate) fn rename_tab_folder(&self, sender: &NSMenuItem) {
        let Some((space, folder)) = parse_folder_key(sender) else {
            return;
        };
        let current = folders(Some(&space))
            .into_iter()
            .find(|f| f.id == folder)
            .map_or_else(String::new, |f| f.name);
        self.ask_folder_name("フォルダの名前を変更", &current, move |name| {
            update(&space, |list| {
                if let Some(f) = list.iter_mut().find(|f| f.id == folder) {
                    f.name = name;
                }
            });
            refresh_all();
        });
    }
}

/// 「フォルダを削除」。中のタブは閉じずにフォルダから出す
pub(crate) fn delete_tab_folder(sender: &NSMenuItem) {
    {
        let Some((space, folder)) = parse_folder_key(sender) else {
            return;
        };
        update(&space, |list| list.retain(|f| f.id != folder));
        for controller in all_controllers() {
            for tab in controller.ivars().tabs.borrow_mut().iter_mut() {
                if tab.space.as_deref() == Some(space.as_str())
                    && tab.folder.as_deref() == Some(folder.as_str())
                {
                    tab.folder = None;
                }
            }
        }
        refresh_all();
    }
}

impl WindowController {
    /// タブの右クリックのメニューに、ピン留めとフォルダの項目を足す
    pub(super) fn add_tab_group_items(&self, menu: &NSMenu, id: TabId) {
        let mtm = self.mtm();
        let (pinned, folder, space) = {
            let tabs = self.ivars().tabs.borrow();
            let Some(tab) = tabs.iter().find(|t| t.id == id) else {
                return;
            };
            (tab.pinned, tab.folder.clone(), tab.space.clone())
        };
        let pin = menu_item(
            mtm,
            if pinned {
                "ピン留めを外す"
            } else {
                "ピン留め"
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
        // フォルダに入れる（サブメニュー）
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
        let new_folder = menu_item(mtm, "新しいフォルダ…", None, "");
        new_folder.set_target_action(self, sel!(newTabFolder:));
        new_folder.setTag(id.tag());
        submenu.addItem(&new_folder);
        let parent = menu_item(mtm, "フォルダに入れる", None, "");
        parent.setSubmenu(Some(&submenu));
        menu.addItem(&parent);
        if folder.is_some() {
            let out = menu_item(mtm, "フォルダから出す", None, "");
            out.set_target_action(self, sel!(removeTabFromFolder:));
            out.setTag(id.tag());
            menu.addItem(&out);
        }
    }

    /// メニューの項目から、フォルダの操作をする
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

/// タブの右クリックの、ピン留めとフォルダの操作
#[derive(Clone, Copy)]
pub(crate) enum FolderMenu {
    Pin,
    New,
    MoveTo,
    RemoveFrom,
}

/// フォルダの ID（重ならない文字列）
fn uuid_string() -> String {
    objc2_foundation::NSUUID::UUID().UUIDString().to_string()
}
