// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! コマンドパレット（⌘K）。キーボードだけで、タブの切り替え・メニューの操作・ブックマークと履歴・
//! 検索・AI への質問をする。
//!
//! ウィンドウの上寄りに浮かべる小さなパネルで、入力に合わせて候補を絞る。↑↓ で選び、Enter で実行、Esc で閉じる。
//! タブはすべてのウィンドウ・スペースから探す。メニューの項目は、開いたときに使える（有効な）ものだけを出す。

use std::cell::{Cell, OnceCell, RefCell};

use objc2::rc::{Retained, Weak};
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBox, NSBoxType, NSClickGestureRecognizer, NSColor,
    NSControl, NSControlTextEditingDelegate, NSFocusRingType, NSFont, NSImageView, NSLineBreakMode,
    NSMenu, NSMenuItem, NSPanel, NSResponder, NSStackView, NSTextField, NSTextFieldDelegate,
    NSTextView, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

use crate::cocoa::{WebViewExt, keep_when_closed};
use crate::ui::{round_corners, symbol_image};
use crate::window::{TabId, WindowController, all_controllers};

/// パネルの幅と、入力欄の高さ
const WIDTH: f64 = 600.0;
const FIELD_HEIGHT: f64 = 48.0;

/// 候補の 1 行の高さと、出す行の最大数
const ROW_HEIGHT: f64 = 36.0;
const MAX_ROWS: usize = 10;

/// ウィンドウの上端からパネルの上端までの距離
const TOP_OFFSET: f64 = 90.0;

/// パネルの角の丸み
const CORNER_RADIUS: f64 = 14.0;

/// 入力欄の文字の大きさ
const FIELD_FONT_SIZE: f64 = 18.0;

/// 種類ごとに出す候補の数
const MAX_TABS: usize = 6;
const MAX_COMMANDS: usize = 6;
const MAX_PAGES: usize = 5;

/// 候補を選んだときにすること
enum Action {
    /// タブに切り替える（ほかのウィンドウなら前面に出す）
    Tab(Weak<WindowController>, TabId),
    /// メニューの項目を実行する
    Menu(Retained<NSMenuItem>),
    /// 新しいタブで開く
    Open(url::Url),
    /// 表示中のページについて AI に聞く
    Ask(String),
}

struct Entry {
    symbol: &'static str,
    title: String,
    detail: String,
    action: Action,
}

#[derive(Default)]
pub(crate) struct PaletteIvars {
    owner: OnceCell<Weak<WindowController>>,
    panel: OnceCell<Retained<NSPanel>>,
    field: OnceCell<Retained<NSTextField>>,
    list: OnceCell<Retained<NSStackView>>,
    entries: RefCell<Vec<Entry>>,
    /// 開いたときに使えたメニューの項目（題名はメニューの階層つき）
    commands: RefCell<Vec<(String, Retained<NSMenuItem>)>>,
    rows: RefCell<Vec<Retained<NSBox>>>,
    selected: Cell<usize>,
}

define_class!(
    /// コマンドパレット（入力欄とパネルの delegate）
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisCommandPalette"]
    #[ivars = PaletteIvars]
    pub(crate) struct Palette;

    impl Palette {
        /// 候補の行をクリックした
        #[unsafe(method(rowClicked:))]
        fn row_clicked(&self, sender: &NSClickGestureRecognizer) {
            let index = sender.view().and_then(|view| {
                self.ivars()
                    .rows
                    .borrow()
                    .iter()
                    .position(|row| crate::ui::is_same_object(&**row, &*view))
            });
            if let Some(index) = index {
                self.ivars().selected.set(index);
                self.run_selected();
            }
        }
    }

    unsafe impl NSObjectProtocol for Palette {}

    unsafe impl NSControlTextEditingDelegate for Palette {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _notification: &NSNotification) {
            self.refresh();
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn control_do_command(&self, _control: &NSControl, _text_view: &NSTextView, command: Sel) -> bool {
            let count = self.ivars().entries.borrow().len();
            let selected = self.ivars().selected.get();
            if command == sel!(moveDown:) {
                if count > 0 {
                    self.select((selected + 1) % count);
                }
                true
            } else if command == sel!(moveUp:) {
                if count > 0 {
                    self.select((selected + count - 1) % count);
                }
                true
            } else if command == sel!(insertNewline:) {
                self.run_selected();
                true
            } else if command == sel!(cancelOperation:) {
                self.close();
                true
            } else {
                false
            }
        }
    }

    unsafe impl NSTextFieldDelegate for Palette {}

    unsafe impl NSWindowDelegate for Palette {
        /// ほかをクリックしたら閉じる
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.close();
        }
    }
);

define_class!(
    /// 枠なしでもキーウィンドウになれるパネル（入力欄に入力するため）
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPalettePanel"]
    struct PalettePanel;

    impl PalettePanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }
    }
);

impl Palette {
    pub(crate) fn new(mtm: MainThreadMarker, owner: &WindowController) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PaletteIvars::default());
        // SAFETY: NSObject の init を呼ぶだけ
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let _ = this.ivars().owner.set(Weak::from(owner));
        this.build();
        this
    }

    fn build(&self) {
        let mtm = self.mtm();
        // SAFETY: PalettePanel は NSPanel の子クラスで、NSPanel の指定イニシャライザで使える状態になる
        let panel: Retained<PalettePanel> = unsafe {
            msg_send![
                PalettePanel::alloc(mtm),
                initWithContentRect: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(WIDTH, FIELD_HEIGHT)),
                styleMask: NSWindowStyleMask::Borderless,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        let panel: Retained<NSPanel> = Retained::into_super(panel);
        keep_when_closed(&panel);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setDelegate(Some(ProtocolObject::from_ref(self)));

        let effect = NSVisualEffectView::new(mtm);
        effect.setMaterial(NSVisualEffectMaterial::Menu);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        round_corners(&effect, CORNER_RADIUS);
        panel.setContentView(Some(&effect));

        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image("magnifyingglass", "検索").as_deref());
        icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        icon.setFrame(NSRect::new(
            NSPoint::new(18.0, 0.0),
            NSSize::new(20.0, FIELD_HEIGHT),
        ));
        effect.addSubview(&icon);

        let field = NSTextField::new(mtm);
        field.setBezeled(false);
        field.setDrawsBackground(false);
        field.setFocusRingType(NSFocusRingType::None);
        field.setFont(Some(&NSFont::systemFontOfSize(FIELD_FONT_SIZE)));
        field.setPlaceholderString(Some(&NSString::from_str(
            "タブ、コマンド、ブックマーク、履歴を検索",
        )));
        // SAFETY: delegate は弱参照。パレットはウィンドウの ivars が持ち、入力欄（パネル）より長く生きる
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        effect.addSubview(&field);

        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setSpacing(0.0);
        effect.addSubview(&list);

        let ivars = self.ivars();
        let _ = ivars.panel.set(panel);
        let _ = ivars.field.set(field);
        let _ = ivars.list.set(list);
    }

    fn owner(&self) -> Option<Retained<WindowController>> {
        self.ivars().owner.get().and_then(Weak::load)
    }

    /// ウィンドウの上に開く
    pub(crate) fn show(&self, window: &NSWindow) {
        let ivars = self.ivars();
        let (Some(panel), Some(field)) = (ivars.panel.get(), ivars.field.get()) else {
            return;
        };
        // メニューの項目は、ブラウザのウィンドウが前面のうちに有効かどうかを決めて集める
        let commands = NSApplication::sharedApplication(self.mtm())
            .mainMenu()
            .map_or_else(Vec::new, |menu| menu_commands(&menu, ""));
        ivars.commands.replace(commands);
        field.setStringValue(&NSString::from_str(""));
        self.refresh();
        let frame = window.frame();
        let height = panel.frame().size.height;
        panel.setFrameOrigin(NSPoint::new(
            frame.origin.x + ((frame.size.width - WIDTH) / 2.0).round(),
            frame.origin.y + frame.size.height - TOP_OFFSET - height,
        ));
        // SAFETY: パネルはブラウザのウィンドウの子にするだけ（閉じるときに外す）
        unsafe { window.addChildWindow_ordered(panel, objc2_app_kit::NSWindowOrderingMode::Above) };
        panel.makeKeyAndOrderFront(None);
        panel.makeFirstResponder(Some(field));
    }

    fn close(&self) {
        if let Some(panel) = self.ivars().panel.get()
            && panel.isVisible()
        {
            if let Some(parent) = panel.parentWindow() {
                parent.removeChildWindow(panel);
            }
            panel.orderOut(None);
        }
    }

    /// 入力に合わせて候補を作り直す
    fn refresh(&self) {
        let query = self
            .ivars()
            .field
            .get()
            .map_or_else(String::new, |f| f.stringValue().to_string());
        let entries = self.collect(query.trim());
        self.ivars().entries.replace(entries);
        self.ivars().selected.set(0);
        self.rebuild_rows();
    }

    fn collect(&self, query: &str) -> Vec<Entry> {
        let lower = query.to_lowercase();
        let matches = |text: &str| lower.is_empty() || text.to_lowercase().contains(&lower);
        let mut entries = Vec::new();
        // タブ（すべてのウィンドウ・スペース）
        let spaces = crate::space::all();
        for controller in all_controllers() {
            for (id, title, url, space) in controller.tab_summaries() {
                if entries.len() >= MAX_TABS {
                    break;
                }
                if matches(&title) || matches(&url) {
                    let space_name = space
                        .and_then(|s| spaces.iter().find(|x| x.id == s).map(|x| x.name.clone()))
                        .unwrap_or_else(|| "プライベート".to_owned());
                    entries.push(Entry {
                        symbol: "square.on.square",
                        title: if title.is_empty() { url.clone() } else { title },
                        detail: format!("タブ · {space_name}"),
                        action: Action::Tab(Weak::from(&*controller), id),
                    });
                }
            }
        }
        // メニューの項目（何か入力したときだけ）
        if !lower.is_empty() {
            for (path, item) in self.ivars().commands.borrow().iter() {
                if entries
                    .iter()
                    .filter(|e| matches!(e.action, Action::Menu(_)))
                    .count()
                    >= MAX_COMMANDS
                {
                    break;
                }
                if matches(path) {
                    entries.push(Entry {
                        symbol: "command",
                        title: item.title().to_string(),
                        detail: path.clone(),
                        action: Action::Menu(item.clone()),
                    });
                }
            }
        }
        if lower.is_empty() {
            return entries;
        }
        let owner = self.owner();
        // ブックマークと履歴（表示中のスペース）
        if let Some(space) = owner.as_ref().and_then(|o| o.current_space()) {
            let pages = crate::library::with_storage(&space, |storage| {
                storage.suggestions(query, MAX_PAGES).unwrap_or_default()
            })
            .unwrap_or_default();
            for page in pages {
                if let Ok(url) = url::Url::parse(&page.url) {
                    entries.push(Entry {
                        symbol: if page.bookmarked { "bookmark" } else { "clock" },
                        title: if page.title.is_empty() {
                            page.url.clone()
                        } else {
                            page.title
                        },
                        detail: page.url,
                        action: Action::Open(url),
                    });
                }
            }
        }
        // 検索・URL と、AI への質問
        let engine = crate::window::search_engine();
        if let Some(url) = noctis_core::resolve_location(query, engine) {
            let is_search = engine.search_url(query).is_some_and(|s| s == url);
            entries.push(Entry {
                symbol: if is_search {
                    "magnifyingglass"
                } else {
                    "globe"
                },
                title: if is_search {
                    format!("{} で「{query}」を検索", engine.name())
                } else {
                    format!("{url} を開く")
                },
                detail: "新しいタブ".to_owned(),
                action: Action::Open(url),
            });
        }
        if owner
            .as_ref()
            .is_some_and(|o| !o.is_private() && o.active_web_view().is_some())
        {
            entries.push(Entry {
                symbol: "sparkles",
                title: format!("このページについて AI に質問: {query}"),
                detail: "AI チャット".to_owned(),
                action: Action::Ask(query.to_owned()),
            });
        }
        entries
    }

    /// 候補の行を並べ直し、パネルの高さを合わせる
    fn rebuild_rows(&self) {
        let ivars = self.ivars();
        let (Some(panel), Some(field), Some(list)) =
            (ivars.panel.get(), ivars.field.get(), ivars.list.get())
        else {
            return;
        };
        for view in list.arrangedSubviews() {
            list.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let mut rows = Vec::new();
        for entry in ivars.entries.borrow().iter().take(MAX_ROWS) {
            let row = self.make_row(entry);
            list.addArrangedSubview(&row);
            rows.push(row);
        }
        ivars.rows.replace(rows);
        #[expect(clippy::cast_precision_loss, reason = "行の数は小さい")]
        let list_height = ivars.entries.borrow().len().min(MAX_ROWS) as f64 * ROW_HEIGHT;
        let padding = if list_height > 0.0 { 8.0 } else { 0.0 };
        let height = FIELD_HEIGHT + list_height + padding;
        let mut frame = panel.frame();
        // 上端をそろえたまま高さを変える
        frame.origin.y += frame.size.height - height;
        frame.size.height = height;
        panel.setFrame_display(frame, true);
        field.setFrame(NSRect::new(
            NSPoint::new(46.0, height - FIELD_HEIGHT + 12.0),
            NSSize::new(WIDTH - 64.0, 26.0),
        ));
        if let Some(icon) = panel.contentView().and_then(|v| v.subviews().firstObject()) {
            icon.setFrameOrigin(NSPoint::new(18.0, height - FIELD_HEIGHT));
        }
        list.setFrame(NSRect::new(
            NSPoint::new(6.0, padding / 2.0),
            NSSize::new(WIDTH - 12.0, list_height),
        ));
        self.select(0);
    }

    fn make_row(&self, entry: &Entry) -> Retained<NSBox> {
        let mtm = self.mtm();
        let row = NSBox::new(mtm);
        row.setBoxType(NSBoxType::Custom);
        row.setTitlePosition(NSTitlePosition::NoTitle);
        row.setBorderWidth(0.0);
        row.setCornerRadius(8.0);
        row.setContentViewMargins(NSSize::new(0.0, 0.0));
        row.setFillColor(&NSColor::clearColor());
        row.heightAnchor()
            .constraintEqualToConstant(ROW_HEIGHT)
            .setActive(true);
        row.widthAnchor()
            .constraintEqualToConstant(WIDTH - 12.0)
            .setActive(true);

        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image(entry.symbol, "").as_deref());
        icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        let title = NSTextField::labelWithString(&NSString::from_str(&entry.title), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            250.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let detail = NSTextField::labelWithString(&NSString::from_str(&entry.detail), mtm);
        detail.setTextColor(Some(&NSColor::secondaryLabelColor()));
        detail.setFont(Some(&NSFont::systemFontOfSize(
            NSFont::smallSystemFontSize(),
        )));
        detail.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        detail.setContentCompressionResistancePriority_forOrientation(
            200.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let views: [&objc2_app_kit::NSView; 3] = [&icon, &title, &detail];
        let stack =
            NSStackView::stackViewWithViews(&objc2_foundation::NSArray::from_slice(&views), mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        stack.setSpacing(10.0);
        stack.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: 0.0,
            left: 12.0,
            bottom: 0.0,
            right: 12.0,
        });
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        if let Some(content) = row.contentView() {
            content.addSubview(&stack);
            for (a, b) in [
                (stack.leadingAnchor(), content.leadingAnchor()),
                (stack.trailingAnchor(), content.trailingAnchor()),
            ] {
                a.constraintEqualToAnchor(&b).setActive(true);
            }
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor())
                .setActive(true);
        }
        // SAFETY: target は自分（パレットはパネルより長く生きる）、action は rowClicked:
        let click = unsafe {
            NSClickGestureRecognizer::initWithTarget_action(
                NSClickGestureRecognizer::alloc(mtm),
                Some(self),
                Some(sel!(rowClicked:)),
            )
        };
        row.addGestureRecognizer(&click);
        row
    }

    fn select(&self, index: usize) {
        self.ivars().selected.set(index);
        for (i, row) in self.ivars().rows.borrow().iter().enumerate() {
            let fill = if i == index {
                NSColor::selectedContentBackgroundColor().colorWithAlphaComponent(0.85)
            } else {
                NSColor::clearColor()
            };
            row.setFillColor(&fill);
            // 選んだ行の文字は白にする
            if let Some(content) = row.contentView()
                && let Some(stack) = content.subviews().firstObject()
            {
                for view in stack.subviews() {
                    if let Ok(label) = view.downcast::<NSTextField>() {
                        let color = if i == index {
                            NSColor::alternateSelectedControlTextColor()
                        } else if label
                            .font()
                            .is_some_and(|f| f.pointSize() < NSFont::systemFontSize())
                        {
                            NSColor::secondaryLabelColor()
                        } else {
                            NSColor::labelColor()
                        };
                        label.setTextColor(Some(&color));
                    }
                }
            }
        }
    }

    /// 選んでいる候補を実行してパネルを閉じる
    fn run_selected(&self) {
        let index = self.ivars().selected.get();
        let entry = self.ivars().entries.borrow_mut().drain(..).nth(index);
        self.close();
        let Some(entry) = entry else { return };
        let owner = self.owner();
        match entry.action {
            Action::Tab(controller, id) => {
                if let Some(controller) = controller.load() {
                    if let Some(window) = controller.ivars().window.get() {
                        window.makeKeyAndOrderFront(None);
                    }
                    controller.activate_tab(id);
                }
            }
            Action::Menu(item) => {
                if let Some(owner) = &owner
                    && let Some(window) = owner.ivars().window.get()
                {
                    window.makeKeyWindow();
                }
                // SAFETY: メニューに入っている項目の親のメニューを引くだけ
                if let Some(menu) = unsafe { item.menu() } {
                    let index = menu.indexOfItem(&item);
                    if index >= 0 {
                        menu.performActionForItemAtIndex(index);
                    }
                }
            }
            Action::Open(url) => {
                if let Some(owner) = owner {
                    owner.open_in_new_tab(url.as_str());
                }
            }
            Action::Ask(text) => {
                if let Some(owner) = owner {
                    owner.ask_ai_about_page(Some(&text));
                }
            }
        }
    }
}

/// メニューの中の、いま使える項目（題名はメニューの階層を「›」でつないだもの）
fn menu_commands(menu: &NSMenu, prefix: &str) -> Vec<(String, Retained<NSMenuItem>)> {
    menu.update();
    let mut commands = Vec::new();
    for item in menu.itemArray() {
        if item.isSeparatorItem() || item.isHidden() {
            continue;
        }
        let title = item.title().to_string();
        let path = if prefix.is_empty() {
            title.clone()
        } else {
            format!("{prefix} › {title}")
        };
        if let Some(submenu) = item.submenu() {
            // アプリのメニュー（題名が空）は、アプリの名前で示す
            let prefix = if prefix.is_empty() && title.is_empty() {
                "noctis".to_owned()
            } else {
                path
            };
            commands.extend(menu_commands(&submenu, &prefix));
        } else if item.action().is_some() && item.isEnabled() && !title.is_empty() {
            commands.push((path, item));
        }
    }
    commands
}

impl WindowController {
    /// 「表示」>「コマンドパレット」（⌘K）
    pub(crate) fn show_palette(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        let palette = self
            .ivars()
            .palette
            .get_or_init(|| Palette::new(self.mtm(), self));
        palette.show(window);
    }

    /// パレットに出すタブ（ID・題名・URL・スペース）
    fn tab_summaries(&self) -> Vec<(TabId, String, String, Option<String>)> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .map(|tab| {
                let title = tab
                    .web_view
                    .page_title()
                    .map(|t| t.to_string())
                    .filter(|t| !t.is_empty())
                    .or_else(|| tab.pending.as_ref().map(|p| p.title.clone()))
                    .unwrap_or_default();
                let url = tab
                    .web_view
                    .url()
                    .and_then(|u| u.absoluteString())
                    .map(|u| u.to_string())
                    .or_else(|| tab.pending.as_ref().map(|p| p.url.clone()))
                    .unwrap_or_default();
                (tab.id, title, url, tab.space.clone())
            })
            .collect()
    }
}
