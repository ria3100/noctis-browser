// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! 分割表示のときに、ツールバーのアドレスバーを左右 2 つに分ける。
//!
//! 操作の対象のタブの側には、いつものアドレスバー（入力できる）を置き、もう一方の側には
//! そのタブの URL を出すだけのカプセル（[`PeerAddress`]）を置く。カプセルを押すと、そちらのタブが
//! 操作の対象になり、アドレスバーがその側へ移る。左右のページを 50:50 とみなし、それぞれのカプセルを
//! そのページの真上（中央）に置く（境目を動かしても、カプセルの位置は変えない）。

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSColor, NSEvent, NSFont, NSGlassEffectView, NSLayoutConstraint, NSLineBreakMode, NSResponder,
    NSTextField, NSView,
};
use objc2_foundation::{NSObject, NSPoint, NSString};

use super::address_bar::{
    ADDRESS_BAR_CORNER_RADIUS, ADDRESS_BAR_FONT_SIZE, ADDRESS_BAR_HEIGHT, ADDRESS_BAR_MAX_WIDTH,
    ADDRESS_BAR_MIN_WIDTH, ADDRESS_BAR_PADDING, PRIVATE_ADDRESS_BAR_ALPHA,
};
use super::registry::controller_for_view;
use super::{TabId, WindowController};
use crate::cocoa::WebViewExt;
use crate::ui::OverflowView;

/// 分割表示のときの、カプセルの左右とページの端との間
const SPLIT_ADDRESS_INSET: f64 = 16.0;

/// 分割表示のときの、カプセルとツールバーの左右のボタンとの間
const SPLIT_ADDRESS_BUTTON_MARGIN: f64 = 12.0;

/// ツールバーの右のボタンの位置がわからないとき（チャットのボタンがない）に空けておく幅
const TOOLBAR_TRAILING_RESERVE: f64 = 60.0;

/// 分割表示のときの、カプセルの幅の下限
const SPLIT_ADDRESS_MIN_WIDTH: f64 = 120.0;

define_class!(
    /// 分割表示の、操作の対象でない側のタブの URL を出すカプセル。押すとそのタブを操作の対象にする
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

/// アドレスバーの入れ物と、分割表示のときのもう一方のカプセル
pub(crate) struct AddressHolder {
    pub(crate) view: Retained<OverflowView>,
    peer: Retained<PeerAddress>,
    peer_label: Retained<NSTextField>,
    /// いまの並べ方の制約と、その並べ方（None はまだ並べていない）
    constraints: RefCell<Vec<Retained<NSLayoutConstraint>>>,
    state: Cell<Option<Layout>>,
}

/// アドレスバーの並べ方
#[derive(Clone, Copy, PartialEq, Debug)]
enum Layout {
    /// 分割していない（アドレスバーだけ）
    Single,
    /// 分割表示。アドレスバーが左か、入れ物の中央から左右のカプセルの中央までのずれ、カプセルの幅
    Split {
        address_left: bool,
        left_offset: f64,
        right_offset: f64,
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
            address_box
                .centerYAnchor()
                .constraintEqualToAnchor(&view.centerYAnchor()),
            peer.centerYAnchor()
                .constraintEqualToAnchor(&view.centerYAnchor()),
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
            constraints: RefCell::new(Vec::new()),
            state: Cell::new(None),
        };
        arrange_address_holder(&holder, address_box, Layout::Single);
        holder
    }

    /// 分割表示かどうかに合わせて、アドレスバーを 1 つにするか左右に分ける
    pub(crate) fn refresh_split_address(&self) {
        let (Some(holder), Some(address_box)) = (
            self.ivars().address_holder.get(),
            self.ivars().address_box.get(),
        ) else {
            return;
        };
        let active = self.ivars().active_tab.get();
        let split = self.ivars().split.get().zip(self.split_partner());
        let layout = match (split, self.split_address_geometry()) {
            (Some(((left, _), _)), Some((left_offset, right_offset, width))) => Layout::Split {
                address_left: active == Some(left),
                left_offset,
                right_offset,
                width,
            },
            _ => Layout::Single,
        };
        if let Some((_, partner)) = split {
            let url = self.tab_url(partner).unwrap_or_default();
            holder.peer_label.setStringValue(&NSString::from_str(&url));
            holder.peer.setToolTip(Some(&NSString::from_str(&url)));
        }
        arrange_address_holder(holder, address_box, layout);
    }

    /// 左右のページを 50:50 とみなしたときの、入れ物の中央から左右のページの中央までのずれと、
    /// カプセルの幅。入れ物はツールバーの中央（ウィンドウの中央）にある
    fn split_address_geometry(&self) -> Option<(f64, f64, f64)> {
        let window = self.ivars().window.get()?;
        let center = window.frame().size.width / 2.0;
        let page = self.page_area();
        let pane_width = (page.size.width - super::split::SPLIT_GAP) / 2.0;
        let left = page.origin.x + pane_width / 2.0;
        let right = page.origin.x + page.size.width - pane_width / 2.0;
        // ツールバーの左右のボタンに重なるなら、中央を保ったまま幅を縮める
        let (start, end) = self.toolbar_free_range(window.frame().size.width);
        let width = (pane_width - SPLIT_ADDRESS_INSET * 2.0)
            .min((left - start) * 2.0)
            .min((end - right) * 2.0)
            .clamp(SPLIT_ADDRESS_MIN_WIDTH, ADDRESS_BAR_MAX_WIDTH);
        Some((left - center, right - center, width))
    }

    /// ツールバーで、左右のボタンに挟まれた空き（ウィンドウの座標の x の範囲）
    fn toolbar_free_range(&self, window_width: f64) -> (f64, f64) {
        let edges = |view: &NSView| {
            let frame = view.convertRect_toView(view.bounds(), None);
            (frame.origin.x, frame.origin.x + frame.size.width)
        };
        let start = self
            .ivars()
            .navigation_stack
            .get()
            .map_or(0.0, |stack| edges(stack).1);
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
            self.focus_split_web_view(&web_view);
            self.select_address_bar();
        }
    }
}

/// `layout` の並べ方にする（同じなら何もしない）
fn arrange_address_holder(holder: &AddressHolder, address_box: &NSGlassEffectView, layout: Layout) {
    if holder.state.get() == Some(layout) {
        return;
    }
    holder.state.set(Some(layout));
    for constraint in holder.constraints.borrow_mut().drain(..) {
        constraint.setActive(false);
    }
    let view = &holder.view;
    let peer = &holder.peer;
    let constraints = match layout {
        Layout::Single => vec![
            address_box
                .leadingAnchor()
                .constraintEqualToAnchor(&view.leadingAnchor()),
            address_box
                .trailingAnchor()
                .constraintEqualToAnchor(&view.trailingAnchor()),
        ],
        Layout::Split {
            address_left,
            left_offset,
            right_offset,
            width,
        } => {
            let (left, right): (&NSView, &NSView) = if address_left {
                (address_box, peer)
            } else {
                (peer, address_box)
            };
            // 入れ物の外にはみ出してもよい（OverflowView が押されたことを中身に届ける）
            vec![
                left.centerXAnchor()
                    .constraintEqualToAnchor_constant(&view.centerXAnchor(), left_offset),
                right
                    .centerXAnchor()
                    .constraintEqualToAnchor_constant(&view.centerXAnchor(), right_offset),
                left.widthAnchor().constraintEqualToConstant(width),
                right.widthAnchor().constraintEqualToConstant(width),
            ]
        }
    };
    peer.setHidden(layout == Layout::Single);
    for constraint in &constraints {
        constraint.setActive(true);
    }
    *holder.constraints.borrow_mut() = constraints;
}
