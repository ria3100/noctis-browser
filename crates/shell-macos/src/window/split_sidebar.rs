// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! サイドバーの Split View の見出し。
//!
//! Split View の 2 つのタブを、フォルダと同じ形の見出し「Split View」の下にまとめて並べる
//! （中のタブは見出しより字下げする）。見出しを押すとたたむ / 開く。右クリックで Split View をやめる。
//! たたんでいるかはウィンドウの中だけで覚える（保存しない）。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEvent, NSImageView, NSLayoutConstraint, NSLineBreakMode, NSMenu,
    NSResponder, NSStackView, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSSize, NSString};

use super::sidebar::TAB_ICON_LEADING;
use super::sidebar::TabRow;
use super::tab_groups::{FOLDER_HEADER_HEIGHT, FOLDER_INDENT};
use super::{Tab, WindowController, controller_for_view, save_all_sessions};
use crate::cocoa::{TargetAction, menu_item};
use crate::ui::symbol_image;

/// 見出しの名前
const SPLIT_HEADER_TITLE: &str = "Split View";

/// 見出しのアイコン（SF Symbols）
const SPLIT_HEADER_SYMBOL: &str = "rectangle.split.2x1";

/// 見出しのアイコン・名前・▸ の間
const SPLIT_HEADER_SPACING: f64 = 8.0;

/// 見出しの中身の右の余白
const SPLIT_HEADER_TRAILING: f64 = 8.0;

define_class!(
    /// サイドバーの Split View の見出し（押すとたたむ / 開く）
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSplitHeaderView"]
    pub(crate) struct SplitHeaderView;

    impl SplitHeaderView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: 親クラスの hitTest: を同じ引数で呼ぶ（戻り値はビューまたは nil）
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            // 中のアイコンや名前ではなく、見出しで受け取る
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(controller) = controller_for_view(self) {
                controller.toggle_split_collapsed();
            }
        }
    }
);

/// サイドバーの Split View の見出し
pub(crate) struct SplitHeader {
    pub(crate) view: Retained<SplitHeaderView>,
    title: Retained<NSTextField>,
    chevron: Retained<NSImageView>,
    /// 中身の左の余白（左のタブがフォルダに入っていれば、フォルダの字下げを足す）
    indent: Retained<NSLayoutConstraint>,
}

impl WindowController {
    /// 見出しを押した。たたむ / 開く
    fn toggle_split_collapsed(&self) {
        let collapsed = &self.ivars().split_collapsed;
        collapsed.set(!collapsed.get());
        self.refresh_tab_list();
        save_all_sessions();
    }

    /// サイドバーの一覧にタブの行を加える。Split View の左のタブ（右のタブも左のタブと組で来る）の前に
    /// 見出しを置き、見出しをたたんでいれば 2 つの行を隠す。`header_shown` は見出しを置いたか
    pub(crate) fn push_tab_row(
        &self,
        tab_list: &NSStackView,
        order: &mut Vec<Retained<NSView>>,
        (tab, row): (&Tab, &TabRow),
        hidden: bool,
        header_shown: &mut bool,
    ) {
        let in_split = self
            .ivars()
            .split
            .get()
            .is_some_and(|(left, _)| left == tab.id);
        if in_split && !*header_shown {
            *header_shown = true;
            let header = self.split_header(tab_list, tab.folder.is_some() && !tab.pinned);
            header.setHidden(hidden);
            order.push(header);
        }
        row.background
            .setHidden(hidden || (in_split && self.ivars().split_collapsed.get()));
        order.push(Retained::into_super(Retained::into_super(
            row.background.clone(),
        )));
    }

    /// Split View の見出し（なければ作る）。たたんでいるか・字下げ・文字の濃さを合わせる
    fn split_header(&self, tab_list: &NSStackView, in_folder: bool) -> Retained<NSView> {
        let compact = self.ivars().sidebar_compact.get();
        let header = self
            .ivars()
            .split_header
            .get_or_init(|| self.make_split_header(tab_list));
        let text_alpha = if compact { 0.0 } else { 1.0 };
        header.title.setAlphaValue(text_alpha);
        header.chevron.setAlphaValue(text_alpha);
        let folder = if in_folder && !compact {
            FOLDER_INDENT
        } else {
            0.0
        };
        header.indent.setConstant(TAB_ICON_LEADING + folder);
        let (symbol, label) = if self.ivars().split_collapsed.get() {
            ("chevron.right", "開く")
        } else {
            ("chevron.down", "たたむ")
        };
        header
            .chevron
            .setImage(symbol_image(symbol, label).as_deref());
        Retained::into_super(Retained::into_super(header.view.clone()))
    }

    /// Split View の見出しを隠す（組がないとき）
    pub(crate) fn hide_split_header(&self) {
        if let Some(header) = self.ivars().split_header.get() {
            header.view.setHidden(true);
        }
    }

    fn make_split_header(&self, tab_list: &NSStackView) -> SplitHeader {
        let mtm = self.mtm();
        // SAFETY: SplitHeaderView は NSBox の子クラスで、init で使える状態になる
        let view: Retained<SplitHeaderView> =
            unsafe { msg_send![SplitHeaderView::alloc(mtm), init] };
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setBorderWidth(0.0);
        view.setFillColor(&NSColor::clearColor());
        view.setContentViewMargins(NSSize::new(0.0, 0.0));
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.setToolTip(Some(&NSString::from_str(SPLIT_HEADER_TITLE)));
        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image(SPLIT_HEADER_SYMBOL, SPLIT_HEADER_TITLE).as_deref());
        icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        let title = NSTextField::labelWithString(&NSString::from_str(SPLIT_HEADER_TITLE), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let chevron = NSImageView::new(mtm);
        chevron.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
        let views: [&NSView; 3] = [&icon, &title, &chevron];
        let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(&views), mtm);
        stack.setSpacing(SPLIT_HEADER_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        let content = view.contentView().expect("NSBox has a content view");
        content.addSubview(&stack);
        tab_list.addArrangedSubview(&view);
        let indent = stack
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), TAB_ICON_LEADING);
        for constraint in [
            view.heightAnchor()
                .constraintEqualToConstant(FOLDER_HEADER_HEIGHT),
            view.widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            indent.clone(),
            stack
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &content.trailingAnchor(),
                    -SPLIT_HEADER_TRAILING,
                ),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        // 右クリックで、Split View をやめる
        let menu = NSMenu::new(mtm);
        let item = menu_item(mtm, "Split View をやめる", None, "");
        item.set_target_action(self, sel!(unsplitTabs:));
        menu.addItem(&item);
        // SAFETY: 見出しのビューが右クリックで出すメニューを入れるだけ（見出しが持つ）
        unsafe { view.setMenu(Some(&menu)) };
        SplitHeader {
            view,
            title,
            chevron,
            indent,
        }
    }
}
