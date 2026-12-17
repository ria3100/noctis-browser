// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーのスペースの見出しと、スペースの作成・編集・削除。
//!
//! サイドバーには全スペースを見出しとして並べ、その下にそのスペースのタブを並べる。
//! 見出しを押すとたたむ・開く。プライベートウィンドウには見出しを出さない。

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAlert, NSAlertFirstButtonReturn, NSAlertStyle,
    NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSFont, NSFontWeightSemibold,
    NSImageSymbolConfiguration, NSImageView, NSLayoutConstraintOrientation, NSLineBreakMode,
    NSMenu, NSModalResponse, NSPopUpButton, NSResponder, NSStackView, NSTextField, NSTitlePosition,
    NSView,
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

/// スペースの見出しの高さ
pub(crate) const SPACE_HEADER_HEIGHT: f64 = 28.0;

/// 見出しの上の余白（前のスペースのタブとの間。最初の見出しには付けない）
const SPACE_HEADER_TOP_GAP: f64 = 6.0;

/// 作成・編集のシートの入力欄の幅
const EDITOR_FIELD_WIDTH: f64 = 220.0;

/// 作成・編集のシートの、項目名の幅
const EDITOR_LABEL_WIDTH: f64 = 70.0;

/// 作成・編集のシートの 1 行の高さ
const EDITOR_ROW_HEIGHT: f64 = 30.0;

define_class!(
    /// サイドバーのスペースの見出し。押すとたたむ・開く。右クリックでメニューを出す。
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSpaceHeaderView"]
    pub(crate) struct SpaceHeaderView;

    impl SpaceHeaderView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: 親クラスの hitTest: を同じ引数で呼ぶ（戻り値はビューまたは nil）
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            // 「＋」ボタン以外の場所（アイコン・名前）は見出しで受け取る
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

        // mouseDown: を受けないと mouseUp: が届かない
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        /// VoiceOver などの「押す」操作。クリックと同じく、たたむ・開く
        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            controller_for_view(self).is_some_and(|app| app.toggle_space_header(self))
        }
    }
);

/// サイドバーのスペースの見出し 1 つ
pub(crate) struct SpaceHeader {
    pub(crate) id: String,
    pub(crate) view: Retained<SpaceHeaderView>,
    icon: Retained<NSImageView>,
    title: Retained<NSTextField>,
    /// たたんでいるか（▸）開いているか（▾）
    chevron: Retained<NSImageView>,
    /// このスペースに新しいタブを開く
    add: Retained<NSButton>,
    /// スペースのターミナルが動いているときに出す、点滅する黄色い丸
    busy: Retained<NSBox>,
}

/// サイドバーの一覧の末尾の「スペースを追加」
pub(crate) struct AddSpaceRow {
    view: Retained<NSView>,
    /// 「スペースを追加」の文字（細い表示では隠す）
    title: Retained<NSButton>,
}

impl WindowController {
    /// スペースの見出しを作る（一覧に並べるのは arrange_tab_list）
    fn make_space_header(&self, id: &str) -> SpaceHeader {
        let mtm = self.mtm();
        // SAFETY: SpaceHeaderView は NSBox の子クラスで、init で使える状態になる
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
        // SAFETY: AppKit が定義する定数を読むだけ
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
            "このスペースに新しいタブを開く",
            self,
            sel!(newTabInSpace:),
        );

        // VoiceOver では見出し全体を 1 つのボタンとして扱う（名前は refresh で入れる）
        view.setAccessibilityElement(true);
        // SAFETY: AppKit が定義する定数を読むだけ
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
            // アイコンはタブの行のファビコンと同じ位置（細い表示でも中央に来る）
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
        // 細い表示では、名前・矢印・「＋」は右にはみ出して隠れる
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

    /// スペースの見出しの黄色い丸を、そのスペースのターミナルが動いているかに合わせる
    pub(crate) fn refresh_space_busy_dots(&self) {
        for header in self.ivars().space_headers.borrow().iter() {
            let busy = self.space_terminals_working(&header.id);
            super::tab_activity::show_busy_dot(&header.busy, busy);
        }
    }

    /// 見出しを、スペースの名前・アイコン・色・たたんでいるかに合わせる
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
        super::tab_activity::show_busy_dot(&header.busy, self.space_terminals_working(&space.id));
        let (symbol, state) = if collapsed {
            ("chevron.right", "たたんでいます")
        } else {
            ("chevron.down", "開いています")
        };
        header
            .chevron
            .setImage(symbol_image(symbol, state).as_deref());
        // 「＋」と右クリックメニューは、スペースの並びの位置を tag で渡す
        let tag = isize::try_from(index).unwrap_or(isize::MAX);
        header.add.setTag(tag);
        header.add.setToolTip(Some(&NSString::from_str(&format!(
            "「{}」に新しいタブを開く",
            space.name
        ))));
        header.view.setToolTip(Some(&name));
        header
            .view
            .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "{}、スペース、{state}",
                space.name
            ))));
        // SAFETY: メニューは見出しが持ち続ける（項目の target はコントローラで、弱参照）
        unsafe {
            header.view.setMenu(Some(&self.space_context_menu(index)));
        };
    }

    /// 見出しの右クリックメニュー
    fn space_context_menu(&self, index: usize) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let tag = isize::try_from(index).unwrap_or(isize::MAX);
        for (title, action) in [
            ("新しいタブ", sel!(newTabInSpace:)),
            ("スペースを編集…", sel!(editSpace:)),
            ("スペースを削除…", sel!(deleteSpace:)),
        ] {
            let item = menu_item(mtm, title, None, "");
            item.set_target_action(self, action);
            item.setTag(tag);
            menu.addItem(&item);
        }
        // そのスペースのレシピ
        if let Some(space) = space::all().into_iter().nth(index) {
            let recipes = NSMenu::new(mtm);
            super::recipes::fill_recipe_menu(&recipes, Some(&space.id), mtm);
            for item in recipes.itemArray() {
                if let Some(action) = item.action() {
                    item.set_target_action(self, action);
                }
            }
            let item = menu_item(mtm, "レシピを実行", None, "");
            item.setSubmenu(Some(&recipes));
            menu.addItem(&objc2_app_kit::NSMenuItem::separatorItem(mtm));
            menu.addItem(&item);
        }
        menu
    }

    /// 見出しを押した。そのスペースをたたむ・開く。見出しが見つからなければ false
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

    /// サイドバーの一覧を、スペースの見出しとタブの行の順に並べ直す。
    /// たたんだスペースのタブの行は隠す。行は tabs と同じ順（スペースの順にそろえてある）
    pub(crate) fn arrange_tab_list(&self, tab_list: &NSStackView) {
        let ivars = self.ivars();
        let tabs = ivars.tabs.borrow();
        let rows = ivars.tab_rows.borrow();
        let mut order: Vec<Retained<NSView>> = Vec::new();
        // フォルダの見出しのうち、残すもの（スペースの ID とフォルダの ID）
        let mut keep_folders = Vec::new();
        // 同じサイトのタブのまとめの見出しのうち、残すもの（スペースの ID とホスト名）
        let mut keep_stacks = Vec::new();
        self.begin_site_stacks();
        // Split View の組の行を並べたか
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
                // ピン留め → フォルダ（見出しと中のタブ）→ そのほかの順に並べる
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
        // 見出しの上に少し間を空ける（最初の見出しを除く）
        if !self.is_private() {
            self.space_header_gaps(tab_list, &order);
        }
    }

    /// スペースの見出しの上に少し間を空ける（最初の見出しを除く）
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

    /// 一覧の末尾の「スペースを追加」。「＋」は見出しのアイコンと同じ位置に置く
    fn add_space_row(&self) -> &AddSpaceRow {
        self.ivars().add_space_row.get_or_init(|| {
            let mtm = self.mtm();
            let view = NSView::new(mtm);
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
            let icon =
                secondary_symbol_button(mtm, "plus", "スペースを追加", self, sel!(newSpace:));
            icon.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
            icon.setToolTip(Some(&NSString::from_str("スペースを追加")));
            let title = crate::cocoa::button(mtm, "スペースを追加", self, sel!(newSpace:));
            title.setBordered(false);
            title.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
            title.setFont(Some(&NSFont::systemFontOfSize(
                NSFont::smallSystemFontSize(),
            )));
            title.setTranslatesAutoresizingMaskIntoConstraints(false);
            // 「＋」と文字で同じ操作。VoiceOver には文字のボタンだけを見せる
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

    /// 見出しを、スペースの一覧と同じ数・順にする（同じ ID の見出しは使い回す）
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

    /// 細い表示に合わせて、見出しの文字を出す・消す
    pub(crate) fn set_space_header_text_alpha(&self, alpha: f64) {
        if let Some(row) = self.ivars().add_space_row.get() {
            // 細い表示では「＋」だけにする（隠れた文字のボタンは押せない）
            row.title.setAlphaValue(alpha);
            row.title.setHidden(alpha == 0.0);
        }
        for header in self.ivars().space_headers.borrow().iter() {
            header.title.setAlphaValue(alpha);
            header.chevron.setAlphaValue(alpha);
            header.add.setAlphaValue(alpha);
        }
    }

    /// メニューの tag（スペースの並びの位置）のスペース。tag がなければ表示中のタブのスペース
    pub(crate) fn space_for_tag(&self, tag: Option<isize>) -> Option<Space> {
        match tag.and_then(|tag| usize::try_from(tag).ok()) {
            Some(index) => space::all().into_iter().nth(index),
            None => space::get(&self.library_space()),
        }
    }

    /// スペースに新しいタブを開く（たたんでいたら開く）
    pub(crate) fn new_tab_in_space(&self, space: &Space) {
        self.ivars().collapsed_spaces.borrow_mut().remove(&space.id);
        self.add_tab(Some(space.id.clone()), None);
        self.select_address_bar();
    }

    /// スペースを作るシートを出す。作ったら、そのスペースに新しいタブを開く
    pub(crate) fn present_new_space(&self) {
        let used: Vec<SpaceColor> = space::all().into_iter().map(|w| w.color).collect();
        let color = SpaceColor::ALL
            .into_iter()
            .find(|c| !used.contains(c))
            .unwrap_or(SpaceColor::Blue);
        let this = self.retain();
        self.present_space_editor(
            "新規スペース",
            "作成",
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

    /// スペースの名前・アイコン・色を変えるシートを出す
    pub(crate) fn present_edit_space(&self, space: &Space) {
        let original = space.clone();
        self.present_space_editor(
            "スペースを編集",
            "保存",
            &space.name,
            &space.symbol,
            space.color,
            move |name, symbol, color| {
                // 作業フォルダ（スペースのターミナル）も新しい名前にする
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

    /// 名前・アイコン・色を入れるシート。`done` は名前が空でないときだけ呼ぶ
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
        alert.setInformativeText(&NSString::from_str(
            "スペースごとに、タブ・Cookie・履歴・ブックマークが分かれます。",
        ));
        alert.addButtonWithTitle(&NSString::from_str(confirm));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));

        let height = EDITOR_ROW_HEIGHT * 3.0;
        let width = EDITOR_LABEL_WIDTH + 8.0 + EDITOR_FIELD_WIDTH;
        let form = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height)),
        );
        let row_y = |row: f64| height - EDITOR_ROW_HEIGHT * (row + 1.0) + 4.0;
        for (row, text) in [(0.0, "名前:"), (1.0, "アイコン:"), (2.0, "色:")] {
            let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
            label.setFrame(NSRect::new(
                NSPoint::new(0.0, row_y(row) + 2.0),
                NSSize::new(EDITOR_LABEL_WIDTH, 20.0),
            ));
            form.addSubview(&label);
        }
        let field_x = EDITOR_LABEL_WIDTH + 8.0;
        let field = NSTextField::textFieldWithString(&NSString::from_str(name), mtm);
        field.setPlaceholderString(Some(&NSString::from_str("Work")));
        field.setFrame(NSRect::new(
            NSPoint::new(field_x, row_y(0.0)),
            NSSize::new(EDITOR_FIELD_WIDTH, 24.0),
        ));
        form.addSubview(&field);

        let symbols = NSPopUpButton::new(mtm);
        for (name, description) in SYMBOLS {
            symbols.addItemWithTitle(&NSString::from_str(description));
            if let Some(item) = symbols.lastItem() {
                item.setImage(symbol_image(name, description).as_deref());
            }
        }
        let selected = SYMBOLS.iter().position(|(n, _)| *n == symbol).unwrap_or(0);
        symbols.selectItemAtIndex(isize::try_from(selected).unwrap_or(0));
        symbols.setFrame(NSRect::new(
            NSPoint::new(field_x - 3.0, row_y(1.0) - 2.0),
            NSSize::new(EDITOR_FIELD_WIDTH + 6.0, 26.0),
        ));
        form.addSubview(&symbols);

        let colors = NSPopUpButton::new(mtm);
        for option in SpaceColor::ALL {
            colors.addItemWithTitle(&NSString::from_str(option.title()));
            if let Some(item) = colors.lastItem() {
                // 色の見本（色を付けた丸）
                let configuration =
                    NSImageSymbolConfiguration::configurationWithHierarchicalColor(&option.color());
                let swatch = symbol_image("circle.fill", option.title())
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
            let symbol = SYMBOLS.get(index(&symbols)).map_or("person", |(n, _)| n);
            let color = SpaceColor::ALL
                .get(index(&colors))
                .copied()
                .unwrap_or(SpaceColor::Blue);
            done(name, symbol, color);
        });
    }

    /// 確かめてから、スペースとそのデータ（タブ・Cookie・履歴・ブックマーク）を消す
    pub(crate) fn confirm_delete_space(&self, target: Space) {
        if space::all().len() <= 1 {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str("最後のスペースは削除できません"));
            self.present_alert_sheet(&alert, |_| {});
            return;
        }
        let alert = NSAlert::new(self.mtm());
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(&NSString::from_str(&format!(
            "「{}」を削除しますか？",
            target.name
        )));
        alert.setInformativeText(&NSString::from_str(
            "このスペースのタブを閉じ、Cookie・サイトのデータ・履歴・ブックマークをすべて削除します。\
             この操作は取り消せません。",
        ));
        alert.addButtonWithTitle(&NSString::from_str("削除"));
        alert
            .addButtonWithTitle(&NSString::from_str("キャンセル"))
            .setKeyEquivalent(&NSString::from_str("\u{1b}"));
        let mtm = self.mtm();
        self.present_alert_sheet(&alert, move |response: NSModalResponse| {
            if response == NSAlertFirstButtonReturn {
                delete_space(mtm, &target);
            }
        });
    }

    /// 消したスペースのタブを閉じる（⌘⇧T で開き直せる一覧には入れない）。
    /// タブが 1 つも残らないなら、先に最初のスペースに空のタブを開く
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
            .retain(|(_, saved)| saved.space.as_deref() != Some(id));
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

/// スペースの一覧が変わった。全ウィンドウのサイドバーと、履歴・ブックマークの一覧を合わせる
pub(crate) fn spaces_changed() {
    for controller in all_controllers() {
        controller.sort_tabs_by_space();
        controller.refresh_tab_list();
    }
    library::spaces_changed();
    crate::site_permissions_window::spaces_changed();
    crate::app::save_all_sessions();
}

/// スペースを消す。タブを閉じ、サイトのデータ・履歴・ブックマークを消す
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
    crate::agent_recipes::space_removed(&target.id);
    super::recipes::recipes_changed();
    crate::content_blocker::remove_space(&target.id);
    crate::window::tab_groups::remove_space(&target.id);
    crate::agent::space_removed(&target.id);
    remove_site_data(mtm, &target.id);
    spaces_changed();
}

/// スペースのサイトのデータを消す。Personal は既定のデータストアなので、中身だけ消す
fn remove_site_data(mtm: MainThreadMarker, id: &str) {
    if crate::profile::is_temporary() {
        return;
    }
    match webkit::space_store_id(id) {
        Some(store_id) => {
            let done = RcBlock::new(|error: *mut objc2_foundation::NSError| {
                // SAFETY: WebKit がメインスレッドで、エラー（または nil）を渡して呼ぶ
                if let Some(error) = unsafe { error.as_ref() } {
                    eprintln!("noctis: スペースのデータを削除できませんでした: {error:?}");
                }
            });
            // SAFETY: タブを閉じ、設定も捨てたあとのデータストアを消す。完了ハンドラはメインスレッドで呼ばれる
            unsafe {
                WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
                    &store_id, &done, mtm,
                );
            }
        }
        None => {
            // SAFETY: 既定のデータストアから、すべての種類のデータを消すだけ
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

/// サイドバーに並べる順。Split View の右のタブ（`split` の 2 つ目）を、左のタブのすぐ後ろに移す。
/// 右のタブの行は、左のタブと同じところ（ピン留め・フォルダ）に並ぶよう、左のタブと組にして返す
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
