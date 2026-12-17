// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 下部ターミナルの上端の帯。表示中のタブのターミナル（「Page」）とスペースのターミナルを切り替える。
//!
//! 項目はサイドバーのタブの行と同じ見た目にする（角丸の行、選んでいるものだけ塗る、アイコンと名前、
//! カーソルが乗ったときだけ出す閉じるボタン、動いているときの黄色い丸）。

use std::cell::{Cell, OnceCell};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSFont, NSFontWeightRegular, NSImage,
    NSImageSymbolConfiguration, NSImageView, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLineBreakMode, NSMenu, NSResponder, NSStackView, NSTextField, NSTitlePosition,
    NSTrackingArea, NSTrackingAreaOptions, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSObject, NSOperationQueue, NSRect, NSSize, NSString};

use super::WindowController;
use super::address_bar::ADDRESS_BAR_FILL_ALPHA;
use super::sidebar::{
    ACTIVE_ROW_DARK_FILL_ALPHA, FAVICON_SIZE, TAB_CLOSE_SYMBOL_SIZE, TAB_ROW_CORNER_RADIUS,
};
use crate::ui::{secondary_symbol_button, symbol_image};

/// 帯の高さ
pub(crate) const STRIP_HEIGHT: f64 = 24.0;

/// 項目の間隔
const STRIP_SPACING: f64 = 4.0;

/// 項目の左右の内側の余白
const ITEM_PADDING: f64 = 8.0;

/// アイコンと名前の間
const ITEM_ICON_GAP: f64 = 6.0;

/// 名前と、閉じるボタン（黄色い丸）の枠の間
const ITEM_ACCESSORY_GAP: f64 = 4.0;

/// 閉じるボタン（黄色い丸）の枠の幅
const ITEM_ACCESSORY_WIDTH: f64 = 16.0;

/// 項目の名前の文字の大きさ
const ITEM_FONT_SIZE: f64 = 12.0;

/// 項目の名前の最大の幅（タブの名前が長いときに切る）
const ITEM_TITLE_MAX_WIDTH: f64 = 180.0;

/// 「Page」の項目の tag（スペースのターミナルは 0 からの番号）
const TAB_TERMINAL_TAG: isize = -1;

/// 「Page」の項目の名前（表示中のタブのターミナル）
const TAB_TERMINAL_TITLE: &str = "Page";

#[derive(Default)]
pub(crate) struct StripItemIvars {
    /// 何を出すか（TAB_TERMINAL_TAG か、スペースのターミナルの番号）
    tag: Cell<isize>,
    /// 閉じられるか（スペースのターミナル）
    closable: Cell<bool>,
    hovered: Cell<bool>,
    /// 中のプログラムが動いているか（黄色い丸を出す）
    working: Cell<bool>,
    close: OnceCell<Retained<NSButton>>,
    busy: OnceCell<Retained<NSBox>>,
    /// 閉じるボタン（黄色い丸）の枠の幅（どちらも出さないときは 0）
    accessory_width: OnceCell<Retained<NSLayoutConstraint>>,
}

define_class!(
    /// 帯の項目（押すとそのターミナルを出す。カーソルが乗ると閉じるボタンを出す）
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTerminalStripItem"]
    #[ivars = StripItemIvars]
    pub(crate) struct StripItem;

    unsafe impl NSObjectProtocol for StripItem {}

    impl StripItem {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            let Some(controller) = super::controller_for_view(self) else {
                return;
            };
            let selection = strip_selection(self.ivars().tag.get());
            // 切り替えると帯を作り直してこの項目を外すので、マウスの処理を終えてから切り替える
            let block = RcBlock::new(move || controller.select_terminal(selection));
            // SAFETY: メインキューはブロックをメインスレッドで動かす（ここもメインスレッド）
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().hovered.set(true);
            self.update_accessories();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().hovered.set(false);
            self.update_accessories();
        }
    }
);

impl StripItem {
    /// 閉じるボタンと黄色い丸を、カーソルが乗っているか・動いているかに合わせる
    /// （カーソルが乗っていれば閉じるボタン、そうでなく動いていれば丸）
    fn update_accessories(&self) {
        let ivars = self.ivars();
        let hovered = ivars.hovered.get() && ivars.closable.get();
        let working = !hovered && ivars.working.get();
        if let Some(close) = ivars.close.get() {
            close.setHidden(!hovered);
        }
        if let Some(busy) = ivars.busy.get() {
            super::tab_activity::show_busy_dot(busy, working);
        }
        if let Some(width) = ivars.accessory_width.get() {
            width.setConstant(if ivars.closable.get() || working {
                ITEM_ACCESSORY_WIDTH
            } else {
                0.0
            });
        }
    }

    fn set_working(&self, working: bool) {
        if self.ivars().working.get() != working {
            self.ivars().working.set(working);
            self.update_accessories();
        }
    }
}

/// 項目の tag から、出すもの（None なら表示中のタブのターミナル）
fn strip_selection(tag: isize) -> Option<usize> {
    usize::try_from(tag).ok()
}

/// 帯に並べる項目 1 つ分の中身
struct ItemSpec {
    tag: isize,
    icon: Option<Retained<NSImage>>,
    icon_tint: Option<Retained<NSColor>>,
    title: String,
    tooltip: String,
    selected: bool,
    working: bool,
}

impl WindowController {
    /// 帯を作る（枠を作るときに 1 回呼ぶ。プライベートウィンドウはスペースがないので作らない）
    pub(crate) fn make_terminal_strip(&self, panel: &NSView) {
        if self.is_private() {
            return;
        }
        let strip = NSStackView::new(self.mtm());
        strip.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        strip.setSpacing(STRIP_SPACING);
        panel.addSubview(&strip);
        let _ = self.ivars().terminal_strip.set(strip);
        self.refresh_terminal_strip();
    }

    /// 帯を置く（`frame` は枠の中の位置）。帯があれば true
    pub(crate) fn layout_terminal_strip(&self, frame: NSRect) -> bool {
        match self.ivars().terminal_strip.get() {
            Some(strip) => {
                strip.setFrame(frame);
                true
            }
            None => false,
        }
    }

    /// 帯の項目の中身（「Page」と、いまのスペースのターミナル）
    fn strip_items(&self) -> Vec<ItemSpec> {
        let Some(space_id) = self.terminal_space() else {
            return Vec::new();
        };
        let space = crate::space::get(&space_id);
        let space_name = space.as_ref().map_or_else(String::new, |s| s.name.clone());
        let (views, selected) = self
            .ivars()
            .space_terminals
            .borrow()
            .get(&space_id)
            .map_or((Vec::new(), None), |e| {
                (e.views.clone(), e.selected.filter(|_| e.open))
            });
        let (tab_title, tab_icon, tab_working) = self
            .panel_tab()
            .and_then(|owner| {
                let tabs = self.ivars().tabs.borrow();
                let tab = tabs.iter().find(|t| t.id == owner)?;
                Some((
                    tab.pending.as_ref().map_or_else(
                        || {
                            // SAFETY: メインスレッドで Web ビューの題名を読むだけ
                            unsafe { tab.web_view.title() }
                                .map_or_else(String::new, |s| s.to_string())
                        },
                        |p| p.title.clone(),
                    ),
                    tab.favicon.clone(),
                    tab.terminal.as_ref().is_some_and(|v| v.is_working()),
                ))
            })
            .unwrap_or_default();
        let mut items = vec![ItemSpec {
            tag: TAB_TERMINAL_TAG,
            icon: Some(tab_icon.unwrap_or_else(super::sidebar::default_favicon)),
            icon_tint: None,
            title: TAB_TERMINAL_TITLE.to_owned(),
            tooltip: if tab_title.is_empty() {
                "表示中のタブのターミナル".to_owned()
            } else {
                format!("表示中のタブ（{tab_title}）のターミナル")
            },
            selected: selected.is_none(),
            working: tab_working,
        }];
        let folder = super::space_terminal::space_directory(&space_id, &space_name);
        let count = views.len();
        for (index, view) in views.iter().enumerate() {
            items.push(ItemSpec {
                tag: isize::try_from(index).unwrap_or(isize::MAX),
                icon: space
                    .as_ref()
                    .and_then(|s| symbol_image(&s.symbol, &s.name))
                    .or_else(|| symbol_image("square.stack", &space_name)),
                icon_tint: space.as_ref().map(|s| s.color.color()),
                title: if count > 1 {
                    format!("{space_name} {}", index + 1)
                } else {
                    space_name.clone()
                },
                tooltip: folder
                    .as_ref()
                    .map_or_else(String::new, |f| f.display().to_string()),
                selected: selected == Some(index),
                working: view.is_working(),
            });
        }
        items
    }

    /// 帯の項目を、いまのスペースのターミナルと選んでいるものに合わせて作り直す
    pub(crate) fn refresh_terminal_strip(&self) {
        let Some(strip) = self.ivars().terminal_strip.get() else {
            return;
        };
        for view in strip.arrangedSubviews() {
            strip.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        if self.terminal_space().is_none() {
            return;
        }
        for spec in self.strip_items() {
            let item = self.make_strip_item(&spec);
            strip.addArrangedSubview(&item);
        }
        // 「+」はサイドバーの見出しの「+」と同じ、枠のない控えめなボタン
        let add = secondary_symbol_button(
            self.mtm(),
            "plus",
            "スペースのターミナルを追加",
            self,
            sel!(newSpaceTerminal:),
        );
        add.setToolTip(Some(&NSString::from_str("スペースのターミナルを追加")));
        add.widthAnchor()
            .constraintEqualToConstant(ITEM_ACCESSORY_WIDTH)
            .setActive(true);
        strip.addArrangedSubview(&add);
    }

    /// 帯の項目の黄色い丸を、いまの動きに合わせる（作り直さない）
    pub(crate) fn refresh_strip_busy(&self) {
        let Some(strip) = self.ivars().terminal_strip.get() else {
            return;
        };
        let items = self.strip_items();
        for view in strip.arrangedSubviews() {
            let Ok(item) = view.downcast::<StripItem>() else {
                continue;
            };
            let tag = item.ivars().tag.get();
            if let Some(spec) = items.iter().find(|s| s.tag == tag) {
                item.set_working(spec.working);
            }
        }
    }

    /// 帯の項目を作る（サイドバーのタブの行と同じ見た目）
    fn make_strip_item(&self, spec: &ItemSpec) -> Retained<StripItem> {
        let mtm = self.mtm();
        let item = StripItem::alloc(mtm).set_ivars(StripItemIvars::default());
        // SAFETY: NSBox の init を、alloc したばかりの自分に対して一度だけ呼ぶ
        let item: Retained<StripItem> = unsafe { msg_send![super(item), init] };
        item.setBoxType(NSBoxType::Custom);
        item.setTitlePosition(NSTitlePosition::NoTitle);
        item.setBorderWidth(0.0);
        item.setCornerRadius(TAB_ROW_CORNER_RADIUS);
        item.setContentViewMargins(NSSize::new(0.0, 0.0));
        item.setFillColor(&*if spec.selected {
            crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ACTIVE_ROW_DARK_FILL_ALPHA)
        } else {
            NSColor::clearColor()
        });
        item.setTranslatesAutoresizingMaskIntoConstraints(false);
        item.setToolTip(Some(&NSString::from_str(&spec.tooltip)));
        item.ivars().tag.set(spec.tag);
        item.ivars().closable.set(spec.tag != TAB_TERMINAL_TAG);
        item.ivars().working.set(spec.working);

        let icon = NSImageView::new(mtm);
        icon.setImage(spec.icon.as_deref());
        icon.setContentTintColor(spec.icon_tint.as_deref());
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);
        let title = NSTextField::labelWithString(&NSString::from_str(&spec.title), mtm);
        title.setFont(Some(&NSFont::systemFontOfSize(ITEM_FONT_SIZE)));
        title.setTextColor(Some(&*if spec.selected {
            NSColor::labelColor()
        } else {
            NSColor::secondaryLabelColor()
        }));
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            250.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);
        // 閉じるボタンと黄色い丸を重ねて置く枠
        let accessory = NSView::new(mtm);
        accessory.setTranslatesAutoresizingMaskIntoConstraints(false);
        let close = self.make_strip_close_button(spec.tag);
        accessory.addSubview(&close);
        let busy = super::tab_activity::make_busy_dot(&accessory, &close);

        let content = item.contentView().expect("NSBox has a content view");
        content.addSubview(&icon);
        content.addSubview(&title);
        content.addSubview(&accessory);
        let accessory_width = accessory
            .widthAnchor()
            .constraintEqualToConstant(ITEM_ACCESSORY_WIDTH);
        for constraint in [
            item.heightAnchor().constraintEqualToConstant(STRIP_HEIGHT),
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), ITEM_PADDING),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            title
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), ITEM_ICON_GAP),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            title
                .widthAnchor()
                .constraintLessThanOrEqualToConstant(ITEM_TITLE_MAX_WIDTH),
            accessory
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&title.trailingAnchor(), ITEM_ACCESSORY_GAP),
            accessory
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&content.trailingAnchor(), -ITEM_PADDING / 2.0),
            accessory
                .topAnchor()
                .constraintEqualToAnchor(&content.topAnchor()),
            accessory
                .bottomAnchor()
                .constraintEqualToAnchor(&content.bottomAnchor()),
            accessory_width.clone(),
            close
                .centerXAnchor()
                .constraintEqualToAnchor(&accessory.centerXAnchor()),
            close
                .centerYAnchor()
                .constraintEqualToAnchor(&accessory.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let _ = item.ivars().close.set(close);
        let _ = item.ivars().busy.set(busy);
        let _ = item.ivars().accessory_width.set(accessory_width);
        item.update_accessories();

        self.attach_strip_item_events(&item, spec.tag);
        item
    }

    /// 帯の項目の閉じるボタン（小さめの ×。カーソルが乗ったときだけ出す）
    fn make_strip_close_button(&self, tag: isize) -> Retained<NSButton> {
        let close = secondary_symbol_button(
            self.mtm(),
            "xmark",
            "ターミナルを閉じる",
            self,
            sel!(closeSpaceTerminalButton:),
        );
        close.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                TAB_CLOSE_SYMBOL_SIZE,
                // SAFETY: AppKit が定義する変更されない定数を読むだけ
                unsafe { NSFontWeightRegular },
            ),
        ));
        close.setToolTip(Some(&NSString::from_str("ターミナルを閉じる")));
        close.setTag(tag);
        close.setHidden(true);
        close
    }

    /// 帯の項目に、カーソルの出入りの追跡と右クリックのメニューを付ける
    fn attach_strip_item_events(&self, item: &StripItem, tag: isize) {
        // カーソルが乗ったときに閉じるボタンを出す
        // SAFETY: owner は項目自身で、項目が追跡領域を持つので owner より長く残らない
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(item),
                None,
            )
        };
        item.addTrackingArea(&tracking);

        // スペースのターミナルは右クリックでも閉じられる（シェルで exit しても閉じる）
        if tag != TAB_TERMINAL_TAG {
            let menu = NSMenu::new(self.mtm());
            let menu_item = crate::cocoa::menu_item(
                self.mtm(),
                "ターミナルを閉じる",
                Some(sel!(closeSpaceTerminal:)),
                "",
            );
            menu_item.setTag(tag);
            crate::cocoa::TargetAction::set_target_action(
                &*menu_item,
                self,
                sel!(closeSpaceTerminal:),
            );
            menu.addItem(&menu_item);
            // SAFETY: メニューは項目が持ち続ける（メニューの項目の target はコントローラで、弱参照）
            unsafe { item.setMenu(Some(&menu)) };
        }
    }
}
