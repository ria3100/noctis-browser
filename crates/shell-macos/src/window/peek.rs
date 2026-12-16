// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! リンクのクイックプレビュー（Peek）。
//!
//! ⇧ を押しながらリンクをクリックする（または右クリックの「リンクをプレビュー」）と、タブを増やさずに、
//! ページの上に角丸の板でリンク先を出す。周りのクリックか Esc で閉じ、「タブで開く」で普通のタブにする
//! （戻る / 進むの履歴も引き継ぐ）。プレビューの Web ビューは、表示中のタブと同じスペースのデータを使う。

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSLineBreakMode, NSResponder, NSTextField,
    NSTitlePosition, NSUserInterfaceItemIdentification, NSView, NSVisualEffectMaterial,
    NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest};
use objc2_web_kit::WKWebView;
use url::Url;

use super::layout::PAGE_CORNER_RADIUS;
use super::tabs::Activation;
use super::{WindowController, controller_for_view};
use crate::cocoa::{WebViewExt, button};
use crate::ui::{round_corners, symbol_button};

/// 板の周りの余白（ページの領域の端から）
const CARD_INSET: f64 = 36.0;

/// 板の上の帯（題名とボタン）の高さ
const HEADER_HEIGHT: f64 = 40.0;

/// 周りを暗くする濃さ
const DIM_ALPHA: f64 = 0.3;

define_class!(
    /// 板の周りの暗い部分（クリックで閉じる）
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisPeekOverlay"]
    pub(crate) struct PeekOverlay;

    impl PeekOverlay {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.close_peek();
            }
        }
    }
);

/// 開いているプレビュー
pub(crate) struct Peek {
    overlay: Retained<PeekOverlay>,
    card: Retained<NSView>,
    header: Retained<NSVisualEffectView>,
    title: Retained<NSTextField>,
    open: Retained<NSButton>,
    close: Retained<NSButton>,
    web_view: Retained<WKWebView>,
    space: Option<String>,
}

impl WindowController {
    /// リンク先をプレビューで開く
    pub(crate) fn show_peek(&self, url: &NSURL) {
        self.close_peek();
        let Some(container) = self.ivars().container.get() else {
            return;
        };
        // SAFETY: 板の親のビュー（ウィンドウの中身）を引くだけ
        let Some(root) = (unsafe { container.superview() }) else {
            return;
        };
        let mtm = self.mtm();
        // SAFETY: PeekOverlay は NSBox の子クラスで、init で使える状態になる
        let overlay: Retained<PeekOverlay> = unsafe { msg_send![PeekOverlay::alloc(mtm), init] };
        overlay.setBoxType(NSBoxType::Custom);
        overlay.setTitlePosition(NSTitlePosition::NoTitle);
        overlay.setBorderWidth(0.0);
        overlay.setCornerRadius(PAGE_CORNER_RADIUS);
        overlay.setContentViewMargins(NSSize::new(0.0, 0.0));
        overlay.setFillColor(&NSColor::blackColor().colorWithAlphaComponent(DIM_ALPHA));

        let card = NSView::new(mtm);
        round_corners(&card, PAGE_CORNER_RADIUS);
        let header = NSVisualEffectView::new(mtm);
        header.setMaterial(NSVisualEffectMaterial::HeaderView);
        let title = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        title.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let open = button(mtm, "タブで開く", self, sel!(openPeekInTab:));
        open.sizeToFit();
        let close = symbol_button(mtm, "xmark", "プレビューを閉じる", self, sel!(closePeek:));
        close.setToolTip(Some(&NSString::from_str("プレビューを閉じる（Esc）")));
        close.setKeyEquivalent(&NSString::from_str("\u{1b}"));
        header.addSubview(&title);
        header.addSubview(&open);
        header.addSubview(&close);

        let space = self.current_space();
        let configuration = self.configuration_for(space.as_deref());
        // SAFETY: WKWebView の指定イニシャライザを、型どおりの引数で呼ぶ
        let web_view = unsafe {
            WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                NSRect::ZERO,
                &configuration,
            )
        };
        // SAFETY: 2 本指スワイプで戻る / 進むを入れるだけ
        unsafe { web_view.setAllowsBackForwardNavigationGestures(true) };
        card.addSubview(&web_view);
        card.addSubview(&header);
        if let Some(content) = overlay.contentView() {
            content.addSubview(&card);
        }
        root.addSubview_positioned_relativeTo(&overlay, NSWindowOrderingMode::Above, None);
        let display = url
            .absoluteString()
            .map_or_default(|u| u.stringByRemovingPercentEncoding().unwrap_or(u).to_string());
        title.setStringValue(&NSString::from_str(&display));
        web_view.load_request(&NSURLRequest::requestWithURL(url));
        if let Some(window) = self.ivars().window.get() {
            window.makeFirstResponder(Some(&web_view));
        }
        self.ivars().peek.replace(Some(Peek {
            overlay,
            card,
            header,
            title,
            open,
            close,
            web_view,
            space,
        }));
        self.layout_peek(self.page_area());
    }

    /// 開いているプレビューを閉じる
    pub(crate) fn close_peek(&self) {
        let Some(peek) = self.ivars().peek.take() else {
            return;
        };
        // SAFETY: 引数なしで読み込みを止めるだけ
        unsafe { peek.web_view.stopLoading() };
        peek.overlay.removeFromSuperview();
        if let Some(window) = self.ivars().window.get()
            && let Some(active) = self.active_web_view()
        {
            window.makeFirstResponder(Some(&active));
        }
    }

    /// 「タブで開く」: プレビューのページを、表示中のタブの後ろの新しいタブにする
    pub(crate) fn open_peek_in_tab(&self) {
        let Some(peek) = self.ivars().peek.take() else {
            return;
        };
        let state = peek.web_view.interaction_state();
        let url = peek
            .web_view
            .url()
            .and_then(|u| u.absoluteString())
            .map(|u| u.to_string());
        // SAFETY: 引数なしで読み込みを止めるだけ
        unsafe { peek.web_view.stopLoading() };
        peek.overlay.removeFromSuperview();
        let configuration = self.configuration_for(peek.space.as_deref());
        let web_view =
            self.insert_tab_after_active(peek.space, &configuration, Activation::Foreground);
        match state.and_then(|s| s.downcast::<objc2_foundation::NSData>().ok()) {
            // SAFETY: プレビューの interactionState（NSData）を、まだ何も読み込んでいない Web ビューに入れるだけ
            Some(state) => unsafe { web_view.setInteractionState(Some(&state)) },
            None => {
                if let Some(url) = url.and_then(|u| Url::parse(&u).ok()) {
                    crate::webkit::load(&web_view, &url);
                }
            }
        }
    }

    /// プレビューがあれば、ページの領域（page）に合わせて置く
    pub(super) fn layout_peek(&self, page: NSRect) {
        let peek = self.ivars().peek.borrow();
        let Some(peek) = peek.as_ref() else {
            return;
        };
        peek.overlay.setFrame(page);
        let inset = CARD_INSET.min(page.size.width / 10.0);
        let card_size = NSSize::new(
            (page.size.width - inset * 2.0).max(0.0),
            (page.size.height - inset * 2.0).max(0.0),
        );
        peek.card
            .setFrame(NSRect::new(NSPoint::new(inset, inset), card_size));
        let web_height = (card_size.height - HEADER_HEIGHT).max(0.0);
        peek.web_view.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(card_size.width, web_height),
        ));
        peek.header.setFrame(NSRect::new(
            NSPoint::new(0.0, web_height),
            NSSize::new(card_size.width, HEADER_HEIGHT),
        ));
        let close_size = 28.0;
        let close_x = card_size.width - close_size - 8.0;
        peek.close.setFrame(NSRect::new(
            NSPoint::new(close_x, (HEADER_HEIGHT - close_size) / 2.0),
            NSSize::new(close_size, close_size),
        ));
        let open_size = peek.open.frame().size;
        let open_x = close_x - open_size.width - 6.0;
        peek.open.setFrameOrigin(NSPoint::new(
            open_x,
            ((HEADER_HEIGHT - open_size.height) / 2.0).round(),
        ));
        peek.title.setFrame(NSRect::new(
            NSPoint::new(14.0, (HEADER_HEIGHT - 18.0) / 2.0),
            NSSize::new((open_x - 26.0).max(0.0), 18.0),
        ));
    }

    /// 右クリックのメニューに「リンクをプレビュー」を足す（リンクの上で開いたときだけ）
    pub(crate) fn add_peek_menu_item(&self, menu: &objc2_app_kit::NSMenu) {
        let on_link = menu.itemArray().iter().any(|item| {
            item.identifier()
                .is_some_and(|id| id.to_string().starts_with("WKMenuItemIdentifierOpenLink"))
        });
        if !on_link || self.ivars().hovered_link.borrow().is_none() {
            return;
        }
        let item = crate::cocoa::menu_item(self.mtm(), "リンクをプレビュー", None, "");
        crate::cocoa::TargetAction::set_target_action(&*item, self, sel!(peekHoveredLink:));
        menu.insertItem_atIndex(&item, 0);
    }

    /// カーソルの下のリンクをプレビューで開く
    pub(crate) fn peek_hovered_link(&self) {
        let link = self.ivars().hovered_link.borrow().clone();
        if let Some(url) = link.and_then(|l| NSURL::URLWithString(&NSString::from_str(&l))) {
            self.show_peek(&url);
        }
    }
}
