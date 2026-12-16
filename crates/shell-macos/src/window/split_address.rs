// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Split View のときに、ツールバーのアドレスバーを左右 2 つに分ける。
//!
//! 操作の対象のタブの側には、いつものアドレスバー（入力できる）を置き、もう一方の側には
//! そのタブの URL を出すだけのカプセル（[`PeerAddress`]）を置く。カプセルを押すと、そちらのタブが
//! 操作の対象になり、アドレスバーがその側へ移る。左右のページを 50:50 とみなし、それぞれのカプセルを
//! そのページの真上（中央）に置く（境目を動かしても、カプセルの位置は変えない）。
//! ツールバーの項目の枠の外はクリックが届かないので、Split View の間は 2 つのカプセルを
//! ウィンドウの幅いっぱいのタイトルバーのビュー（閉じるボタンの親）に移して置く。
//! それぞれのカプセルの左には、そのページの戻る・進む・再読み込みのボタンを置き、
//! ツールバーの左の戻る・進む・再読み込みは隠す（サイドバーのボタンは残す）。

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSColor, NSEvent, NSFont, NSGlassEffectView, NSLayoutConstraint, NSLineBreakMode, NSResponder,
    NSStackView, NSTextField, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSPoint, NSString};

use super::address_bar::{
    ADDRESS_BAR_CORNER_RADIUS, ADDRESS_BAR_FONT_SIZE, ADDRESS_BAR_HEIGHT, ADDRESS_BAR_MAX_WIDTH,
    ADDRESS_BAR_MIN_WIDTH, ADDRESS_BAR_PADDING, PRIVATE_ADDRESS_BAR_ALPHA,
};
use super::registry::controller_for_view;
use super::toolbar::toolbar_symbol;
use super::toolbar_button::{TOOLBAR_BUTTON_SIZE, ToolbarButton};
use super::{TabId, WindowController};
use crate::cocoa::WebViewExt;
use crate::ui::{OverflowView, is_same_object};

/// Split View のときの、ページごとのボタン（戻る・進む・再読み込み）とカプセルの間、ボタンどうしの間
const PANE_BUTTONS_GAP: f64 = 4.0;
const PANE_BUTTON_SPACING: f64 = 2.0;

/// ページごとのボタンの幅（3 つ分）
const PANE_BUTTONS_WIDTH: f64 = TOOLBAR_BUTTON_SIZE * 3.0 + PANE_BUTTON_SPACING * 2.0;

/// Split View のときの、カプセルの左右とページの端との間
const SPLIT_ADDRESS_INSET: f64 = 16.0;

/// Split View のときの、カプセルとツールバーの左右のボタンとの間
const SPLIT_ADDRESS_BUTTON_MARGIN: f64 = 12.0;

/// ツールバーの右のボタンの位置がわからないとき（チャットのボタンがない）に空けておく幅
const TOOLBAR_TRAILING_RESERVE: f64 = 60.0;

/// Split View のときの、カプセルの幅の下限
const SPLIT_ADDRESS_MIN_WIDTH: f64 = 120.0;

define_class!(
    /// Split View の、操作の対象でない側のタブの URL を出すカプセル。押すとそのタブを操作の対象にする
    #[unsafe(super(NSGlassEffectView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPeerAddress"]
    pub(crate) struct PeerAddress;

    impl PeerAddress {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // 中の文字ではなく、カプセル全体で押されたことにする
            // SAFETY: NSView の同名のメソッドを呼ぶだけ
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(Retained::into_super(self.retain())))
        }

        /// ウィンドウが前面でなくても、最初のクリックで切り替える
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// タイトルバーに置くので、押してもウィンドウを動かさない
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(controller) = controller_for_view(self) {
                controller.focus_split_partner_address();
            }
        }
    }
);

impl PeerAddress {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: NSGlassEffectView の init を呼ぶだけ
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

/// アドレスバーの入れ物と、Split View のときのもう一方のカプセル
pub(crate) struct AddressHolder {
    pub(crate) view: Retained<OverflowView>,
    peer: Retained<PeerAddress>,
    peer_label: Retained<NSTextField>,
    /// 左右のページの戻る・進む・再読み込み（Split View のときだけ出す）
    panes: [PaneButtons; 2],
    /// いまの並べ方の制約と、その並べ方（None はまだ並べていない）
    constraints: RefCell<Vec<Retained<NSLayoutConstraint>>>,
    state: Cell<Option<Layout>>,
}

/// Split View の、1 つのページの戻る・進む・再読み込み
struct PaneButtons {
    stack: Retained<NSStackView>,
    back: Retained<ToolbarButton>,
    forward: Retained<ToolbarButton>,
    reload: Retained<ToolbarButton>,
}

/// ページごとのボタンの操作（ボタンの tag は「左右（0 か 1）× 3 + 操作」）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PaneAction {
    Back,
    Forward,
    ReloadOrStop,
}

impl PaneAction {
    const ALL: [Self; 3] = [Self::Back, Self::Forward, Self::ReloadOrStop];

    fn tag(self, side: usize) -> isize {
        let index = Self::ALL.iter().position(|a| *a == self).unwrap_or(0);
        isize::try_from(side * 3 + index).unwrap_or(0)
    }

    /// tag から左右と操作を読む
    fn from_tag(tag: isize) -> Option<(usize, Self)> {
        let tag = usize::try_from(tag).ok()?;
        Some((tag / 3, *Self::ALL.get(tag % 3)?)).filter(|(side, _)| *side < 2)
    }
}

/// アドレスバーの並べ方
#[derive(Clone, Copy, PartialEq, Debug)]
enum Layout {
    /// 分割していない（アドレスバーだけ）
    Single,
    /// Split View。アドレスバーが左か、左右のカプセルの中央（ウィンドウの座標の x）、カプセルの幅
    Split {
        address_left: bool,
        left_x: f64,
        right_x: f64,
        width: f64,
    },
}

impl WindowController {
    /// アドレスバー（`address_box`）を入れる、ツールバーの項目の中身を作る。幅の決まりは入れ物に付ける
    pub(super) fn make_address_holder(&self, address_box: &NSGlassEffectView) -> AddressHolder {
        let mtm = self.mtm();
        let view = OverflowView::new(mtm);
        view.addSubview(address_box);
        let peer = PeerAddress::new(mtm);
        peer.setCornerRadius(ADDRESS_BAR_CORNER_RADIUS);
        if self.is_private() {
            peer.setTintColor(Some(
                &NSColor::systemPurpleColor().colorWithAlphaComponent(PRIVATE_ADDRESS_BAR_ALPHA),
            ));
        }
        peer.setTranslatesAutoresizingMaskIntoConstraints(false);
        peer.setHidden(true);
        let content = NSView::new(mtm);
        peer.setContentView(Some(&content));
        let peer_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        peer_label.setFont(Some(&NSFont::systemFontOfSize(ADDRESS_BAR_FONT_SIZE)));
        peer_label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        peer_label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        peer_label.setTranslatesAutoresizingMaskIntoConstraints(false);
        content.addSubview(&peer_label);
        view.addSubview(&peer);
        let width = view.widthAnchor();
        let preferred = width.constraintEqualToConstant(ADDRESS_BAR_MAX_WIDTH);
        // Glass のビューは自分の大きさを持たないので、余裕があれば最大の幅まで広げる
        preferred.setPriority(250.0);
        for constraint in [
            width.constraintGreaterThanOrEqualToConstant(ADDRESS_BAR_MIN_WIDTH),
            width.constraintLessThanOrEqualToConstant(ADDRESS_BAR_MAX_WIDTH),
            preferred,
            peer.heightAnchor()
                .constraintEqualToConstant(ADDRESS_BAR_HEIGHT),
            peer_label
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&content.leadingAnchor(), ADDRESS_BAR_PADDING),
            peer_label
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &content.trailingAnchor(),
                    -ADDRESS_BAR_PADDING,
                ),
            peer_label
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ] {
            constraint.setActive(true);
        }
        let holder = AddressHolder {
            view,
            peer,
            peer_label,
            panes: [self.make_pane_buttons(0), self.make_pane_buttons(1)],
            constraints: RefCell::new(Vec::new()),
            state: Cell::new(None),
        };
        arrange_address_holder(&holder, address_box, Layout::Single, None);
        holder
    }

    /// Split View の、1 つのページの戻る・進む・再読み込みのボタン（`side` は左が 0、右が 1）
    fn make_pane_buttons(&self, side: usize) -> PaneButtons {
        let mtm = self.mtm();
        let button = |action: PaneAction, id: &str, symbol: &str, label: &str| {
            let image = toolbar_symbol(symbol, label);
            let button = ToolbarButton::new(
                mtm,
                id,
                image.as_deref(),
                label,
                self,
                sel!(splitPaneNavigation:),
            );
            button.setTag(action.tag(side));
            button
        };
        let back = button(
            PaneAction::Back,
            "noctis.split.back",
            "chevron.left",
            "戻る",
        );
        let forward = button(
            PaneAction::Forward,
            "noctis.split.forward",
            "chevron.right",
            "進む",
        );
        let reload = button(
            PaneAction::ReloadOrStop,
            "noctis.split.reload",
            "arrow.clockwise",
            "再読み込み",
        );
        let views: [&NSView; 3] = [&back, &forward, &reload];
        let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(&views), mtm);
        stack.setSpacing(PANE_BUTTON_SPACING);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        stack.setHidden(true);
        PaneButtons {
            stack,
            back,
            forward,
            reload,
        }
    }

    /// Split View の、指定した側（左が 0）のタブのページ
    fn split_side_web_view(&self, side: usize) -> Option<Retained<objc2_web_kit::WKWebView>> {
        let (left, right) = self.ivars().split.get()?;
        let id = if side == 0 { left } else { right };
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.web_view.clone())
    }

    /// ページごとのボタンを押した（tag で左右と操作がわかる）
    pub(crate) fn split_pane_navigation(&self, tag: isize) {
        let Some((side, action)) = PaneAction::from_tag(tag) else {
            return;
        };
        let Some(web_view) = self.split_side_web_view(side) else {
            return;
        };
        match action {
            PaneAction::Back => web_view.go_back(),
            PaneAction::Forward => web_view.go_forward(),
            PaneAction::ReloadOrStop if web_view.is_loading() => web_view.stop_loading(),
            PaneAction::ReloadOrStop => web_view.reload_page(),
        }
    }

    /// ページごとのボタンを、そのページで戻れるか・読み込み中かに合わせる。
    /// ツールバーの左の戻る・進む・再読み込みは、Split View の間は隠す
    fn refresh_pane_buttons(&self, holder: &AddressHolder, split: bool) {
        if let Some(stack) = self.ivars().navigation_stack.get() {
            // 先頭はサイドバーのボタン（残す）
            for button in stack.arrangedSubviews().iter().skip(1) {
                button.setHidden(split);
            }
        }
        if !split {
            return;
        }
        for (side, pane) in holder.panes.iter().enumerate() {
            let Some(web_view) = self.split_side_web_view(side) else {
                continue;
            };
            pane.back.setEnabled(web_view.can_go_back());
            pane.forward.setEnabled(web_view.can_go_forward());
            let (symbol, label) = if web_view.is_loading() {
                ("xmark", "読み込みを中止")
            } else {
                ("arrow.clockwise", "再読み込み")
            };
            pane.reload
                .setImage(toolbar_symbol(symbol, label).as_deref());
            pane.reload.setToolTip(Some(&NSString::from_str(label)));
        }
    }

    /// Split View かどうかに合わせて、アドレスバーを 1 つにするか左右に分ける
    pub(crate) fn refresh_split_address(&self) {
        let Some(holder) = self.ivars().address_holder.get() else {
            return;
        };
        let Some(address_box) = self.ivars().address_box.get() else {
            return;
        };
        let active = self.ivars().active_tab.get();
        let split = self.ivars().split.get().zip(self.split_partner());
        let titlebar = self.titlebar_view();
        let layout = match (split, self.split_address_geometry(), &titlebar) {
            (Some(((left, _), _)), Some((left_x, right_x, width)), Some(_)) => Layout::Split {
                address_left: active == Some(left),
                left_x,
                right_x,
                width,
            },
            _ => Layout::Single,
        };
        if let Some((_, partner)) = split {
            let url = self.tab_url(partner).unwrap_or_default();
            holder.peer_label.setStringValue(&NSString::from_str(&url));
            holder.peer.setToolTip(Some(&NSString::from_str(&url)));
        }
        self.refresh_pane_buttons(holder, matches!(layout, Layout::Split { .. }));
        let titlebar = titlebar.as_ref().map(|(view, close)| (&**view, &**close));
        arrange_address_holder(holder, address_box, layout, titlebar);
    }

    /// ウィンドウの幅いっぱいのタイトルバーのビュー（閉じるボタンの親）と、閉じるボタン
    /// （ツールバーの行の縦の中央にあるので、カプセルの縦の位置をそろえるのに使う）
    fn titlebar_view(&self) -> Option<(Retained<NSView>, Retained<NSView>)> {
        let window = self.ivars().window.get()?;
        let close = window.standardWindowButton(objc2_app_kit::NSWindowButton::CloseButton)?;
        // SAFETY: 親のビューを読むだけ（保持して制約と配置に使う）
        let titlebar = unsafe { close.superview() }?;
        Some((titlebar, Retained::into_super(Retained::into_super(close))))
    }

    /// 左右のページを 50:50 とみなしたときの、左右のページの中央（ウィンドウの座標の x）とカプセルの幅
    fn split_address_geometry(&self) -> Option<(f64, f64, f64)> {
        let window = self.ivars().window.get()?;
        let page = self.page_area();
        let pane_width = (page.size.width - super::split::SPLIT_GAP) / 2.0;
        // ページごとのボタンとカプセルを合わせた幅を、ページの中央にそろえる
        // （カプセルの中央は、ボタンの幅の半分だけ右にずれる）
        let buttons = PANE_BUTTONS_WIDTH + PANE_BUTTONS_GAP;
        let left = page.origin.x + f64::midpoint(pane_width, buttons);
        let right = page.origin.x + page.size.width - (pane_width - buttons) / 2.0;
        // ツールバーの左右のボタンに重なるなら、中央を保ったまま幅を縮める
        let (start, end) = self.toolbar_free_range(window.frame().size.width);
        let width = (pane_width - SPLIT_ADDRESS_INSET * 2.0 - buttons)
            .min((left - start - buttons) * 2.0)
            .min((end - right) * 2.0)
            .clamp(SPLIT_ADDRESS_MIN_WIDTH, ADDRESS_BAR_MAX_WIDTH);
        Some((left, right, width))
    }

    /// ツールバーで、左右のボタンに挟まれた空き（ウィンドウの座標の x の範囲）
    fn toolbar_free_range(&self, window_width: f64) -> (f64, f64) {
        let edges = |view: &NSView| {
            let frame = view.convertRect_toView(view.bounds(), None);
            (frame.origin.x, frame.origin.x + frame.size.width)
        };
        // Split View の間、ツールバーの左に残るのはサイドバーのボタンだけ
        let start = self
            .ivars()
            .navigation_stack
            .get()
            .map_or(0.0, |stack| edges(stack).0 + TOOLBAR_BUTTON_SIZE);
        let end = self
            .ivars()
            .chat_button
            .get()
            .filter(|button| button.window().is_some())
            .map_or(window_width - TOOLBAR_TRAILING_RESERVE, |button| {
                edges(button).0
            });
        (
            start + SPLIT_ADDRESS_BUTTON_MARGIN,
            end - SPLIT_ADDRESS_BUTTON_MARGIN,
        )
    }

    /// `id` のタブの URL（何も開いていなければ None）
    fn tab_url(&self, id: TabId) -> Option<String> {
        let tabs = self.ivars().tabs.borrow();
        let tab = tabs.iter().find(|t| t.id == id)?;
        let url = match &tab.pending {
            Some(pending) => pending.url.clone(),
            None => tab.web_view.url()?.absoluteString()?.to_string(),
        };
        (url != "about:blank").then_some(url)
    }

    /// もう一方のカプセルを押した。そちらのタブを操作の対象にし、アドレスバーを入力の対象にする
    fn focus_split_partner_address(&self) {
        let Some(partner) = self.split_partner() else {
            return;
        };
        let web_view = self
            .ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.id == partner)
            .map(|t| t.web_view.clone());
        if let Some(web_view) = web_view {
            // 編集中の文字（いまのタブの URL）を捨ててから切り替える（残すと、切り替えた先の URL に変わらない）
            if let Some(field) = self.ivars().address_bar.get() {
                field.abortEditing();
            }
            self.focus_split_web_view(&web_view);
            self.select_address_bar();
        }
    }
}

/// `layout` の並べ方にする（同じなら何もしない）。Split View ではカプセルを `titlebar` に移し、
/// 分割していなければアドレスバーを入れ物に戻す
fn arrange_address_holder(
    holder: &AddressHolder,
    address_box: &NSGlassEffectView,
    layout: Layout,
    titlebar: Option<(&NSView, &NSView)>,
) {
    if holder.state.get() == Some(layout) {
        return;
    }
    holder.state.set(Some(layout));
    let old: Vec<_> = holder.constraints.borrow_mut().drain(..).collect();
    for constraint in old {
        constraint.setActive(false);
    }
    let view = &holder.view;
    let peer = &holder.peer;
    // 親を移す（同じ親なら何もしない。移すとその親との制約は消える）
    let move_to = |child: &NSView, parent: &NSView| {
        // SAFETY: 親のビューを読むだけ
        let current = unsafe { child.superview() };
        if !current.is_some_and(|c| is_same_object(&*c, parent)) {
            parent.addSubview(child);
        }
    };
    let split = match (layout, titlebar) {
        (
            Layout::Split {
                address_left,
                left_x,
                right_x,
                width,
            },
            Some(titlebar),
        ) => Some((address_left, left_x, right_x, width, titlebar.0, titlebar.1)),
        _ => None,
    };
    let constraints = if let Some((address_left, left_x, right_x, width, titlebar, close)) = split {
        move_to(address_box, titlebar);
        move_to(peer, titlebar);
        for pane in &holder.panes {
            move_to(&pane.stack, titlebar);
        }
        let (left, right): (&NSView, &NSView) = if address_left {
            (address_box, peer)
        } else {
            (peer, address_box)
        };
        vec![
            left.centerXAnchor()
                .constraintEqualToAnchor_constant(&titlebar.leadingAnchor(), left_x),
            right
                .centerXAnchor()
                .constraintEqualToAnchor_constant(&titlebar.leadingAnchor(), right_x),
            left.widthAnchor().constraintEqualToConstant(width),
            right.widthAnchor().constraintEqualToConstant(width),
            // 縦は閉じるボタンにそろえる（ツールバーの項目とは別の親の中にあり、制約を結べないことがある）
            left.centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
            right
                .centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
            // ページごとのボタンは、それぞれのカプセルのすぐ左
            holder.panes[0]
                .stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&left.leadingAnchor(), -PANE_BUTTONS_GAP),
            holder.panes[1]
                .stack
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&right.leadingAnchor(), -PANE_BUTTONS_GAP),
            holder.panes[0]
                .stack
                .centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
            holder.panes[1]
                .stack
                .centerYAnchor()
                .constraintEqualToAnchor(&close.centerYAnchor()),
        ]
    } else {
        move_to(address_box, view);
        vec![
            address_box
                .leadingAnchor()
                .constraintEqualToAnchor(&view.leadingAnchor()),
            address_box
                .trailingAnchor()
                .constraintEqualToAnchor(&view.trailingAnchor()),
            address_box
                .centerYAnchor()
                .constraintEqualToAnchor(&view.centerYAnchor()),
        ]
    };
    peer.setHidden(split.is_none());
    for pane in &holder.panes {
        pane.stack.setHidden(split.is_none());
    }
    // 有効にする前に覚えておく。有効にするとレイアウトが走り、入れ子で別の並べ方に変わることがあるので、
    // 変わったら残りは有効にしない（入れ子の呼び出しが、覚えた制約を外して自分の制約に置き換えている）
    holder.constraints.borrow_mut().clone_from(&constraints);
    for constraint in &constraints {
        if holder.state.get() != Some(layout) {
            break;
        }
        constraint.setActive(true);
    }
}
