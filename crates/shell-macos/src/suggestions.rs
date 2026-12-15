// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! アドレスバーの入力中に、その下に出す候補（ブックマークと履歴）の一覧。
//!
//! メインウィンドウの子ウィンドウ（キーにならないパネル）に候補の行を縦に並べる。
//! 入力欄からフォーカスを移さないまま、↑↓ で選び、クリックか Enter で開く。

use std::cell::{Cell, RefCell};

use noctis_storage::Suggestion;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSEvent, NSFont, NSImageView, NSLayoutAttribute,
    NSLineBreakMode, NSPanel, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// 一度に出す候補の最大数
pub const LIMIT: usize = 8;
const ROW_HEIGHT: f64 = 30.0;
const PADDING: f64 = 6.0;
/// アドレスバーと一覧の間隔
const GAP: f64 = 4.0;
const CORNER_RADIUS: f64 = 10.0;
const ICON_SIZE: f64 = 16.0;

/// 候補の行（クリックで開く）
pub struct RowIvars {
    index: usize,
    background: RefCell<Option<Retained<NSBox>>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSuggestionRow"]
    #[ivars = RowIvars]
    struct SuggestionRow;

    impl SuggestionRow {
        /// パネルはキーにならないので、最初のクリックから受け取る
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            // 一覧は子ウィンドウなので、親のブラウザのウィンドウに知らせる
            if let Some(app) = self
                .window()
                .and_then(|w| w.parentWindow())
                .and_then(|w| crate::window::controller_for_window(&w))
            {
                app.suggestion_clicked(self.ivars().index);
            }
        }
    }
);

impl SuggestionRow {
    fn new(
        mtm: MainThreadMarker,
        index: usize,
        suggestion: &Suggestion,
        width: f64,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RowIvars {
            index,
            background: RefCell::new(None),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, ROW_HEIGHT));
        // SAFETY: ivars を設定した直後の、まだ初期化していない NSView の子クラスを initWithFrame: で初期化する
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this.heightAnchor()
            .constraintEqualToConstant(ROW_HEIGHT)
            .setActive(true);

        // 選択中の背景
        let background = NSBox::new(mtm);
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(6.0);
        background.setFillColor(&NSColor::selectedContentBackgroundColor());
        background.setHidden(true);
        background.setFrame(frame);
        background.setAutoresizingMask(
            objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable
                | objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this.addSubview(&background);

        let (symbol, description) = if suggestion.bookmarked {
            ("star.fill", "ブックマーク")
        } else {
            ("clock", "履歴")
        };
        let icon = NSImageView::imageViewWithImage(
            &crate::ui::symbol_image(symbol, description).expect("SF Symbol exists"),
            mtm,
        );
        icon.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        icon.setFrame(NSRect::new(
            NSPoint::new(10.0, (ROW_HEIGHT - ICON_SIZE) / 2.0),
            NSSize::new(ICON_SIZE, ICON_SIZE),
        ));
        this.addSubview(&icon);

        // タイトル — URL（URL は薄く）
        let title = if suggestion.title.is_empty() {
            display_url(&suggestion.url)
        } else {
            suggestion.title.clone()
        };
        let label = NSTextField::labelWithString(&NSString::from_str(&title), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(13.0)));
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let url = NSTextField::labelWithString(
            &NSString::from_str(&format!("— {}", display_url(&suggestion.url))),
            mtm,
        );
        url.setFont(Some(&NSFont::systemFontOfSize(13.0)));
        url.setTextColor(Some(&NSColor::secondaryLabelColor()));
        url.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let text = NSStackView::stackViewWithViews(
            &objc2_foundation::NSArray::from_retained_slice(&[
                Retained::into_super(Retained::into_super(label)),
                Retained::into_super(Retained::into_super(url.clone())),
            ]),
            mtm,
        );
        text.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        text.setSpacing(6.0);
        // 狭いときは URL から縮める
        url.setContentCompressionResistancePriority_forOrientation(
            200.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        text.setFrame(NSRect::new(
            NSPoint::new(10.0 + ICON_SIZE + 8.0, 0.0),
            NSSize::new(width - (10.0 + ICON_SIZE + 8.0) - 10.0, ROW_HEIGHT),
        ));
        text.setAutoresizingMask(objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable);
        text.setAlignment(NSLayoutAttribute::CenterY);
        this.addSubview(&text);

        *this.ivars().background.borrow_mut() = Some(background);
        this
    }

    fn set_selected(&self, selected: bool) {
        if let Some(background) = &*self.ivars().background.borrow() {
            background.setHidden(!selected);
        }
    }
}

/// スキームと末尾の / を省いた URL（表示用）
fn display_url(url: &str) -> String {
    let url = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let url = url.strip_prefix("www.").unwrap_or(url);
    url.strip_suffix('/').unwrap_or(url).to_owned()
}

/// アドレスバーの下の候補の一覧
pub struct SuggestionsPopup {
    panel: Retained<NSPanel>,
    list: Retained<NSStackView>,
    rows: RefCell<Vec<Retained<SuggestionRow>>>,
    items: RefCell<Vec<Suggestion>>,
    selected: Cell<Option<usize>>,
    /// ↑↓ で選ぶ前に入力していた文字（選択を外したら戻す）
    typed: RefCell<String>,
}

impl SuggestionsPopup {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0)),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: パネルは SuggestionsPopup が持ち続ける（AppKit に解放させない）
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setHidesOnDeactivate(true);

        let effect = NSVisualEffectView::new(mtm);
        effect.setMaterial(NSVisualEffectMaterial::Menu);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        effect.setWantsLayer(true);
        if let Some(layer) = effect.layer() {
            // SAFETY: CALayer の cornerRadius（CGFloat）と masksToBounds（BOOL）を設定する。
            unsafe {
                let _: () = msg_send![&*layer, setCornerRadius: CORNER_RADIUS];
                let _: () = msg_send![&*layer, setMasksToBounds: true];
            }
        }
        panel.setContentView(Some(&effect));

        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setSpacing(0.0);
        list.setAlignment(NSLayoutAttribute::Leading);
        list.setTranslatesAutoresizingMaskIntoConstraints(false);
        effect.addSubview(&list);
        list.topAnchor()
            .constraintEqualToAnchor_constant(&effect.topAnchor(), PADDING)
            .setActive(true);
        list.leadingAnchor()
            .constraintEqualToAnchor_constant(&effect.leadingAnchor(), PADDING)
            .setActive(true);
        list.trailingAnchor()
            .constraintEqualToAnchor_constant(&effect.trailingAnchor(), -PADDING)
            .setActive(true);

        Self {
            panel,
            list,
            rows: RefCell::new(Vec::new()),
            items: RefCell::new(Vec::new()),
            selected: Cell::new(None),
            typed: RefCell::new(String::new()),
        }
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// 候補を `anchor`（アドレスバー）の下に出す。候補がなければ閉じる
    pub fn show(&self, window: &NSWindow, anchor: &NSView, typed: &str, items: Vec<Suggestion>) {
        if items.is_empty() {
            self.hide();
            return;
        }
        let mtm = MainThreadMarker::from(&*self.panel);
        typed.clone_into(&mut self.typed.borrow_mut());
        self.selected.set(None);

        let in_window = anchor.convertRect_toView(anchor.bounds(), None);
        let on_screen = window.convertRectToScreen(in_window);
        let width = on_screen.size.width;
        #[expect(clippy::cast_precision_loss, reason = "候補は多くても十数件")]
        let height = PADDING * 2.0 + ROW_HEIGHT * items.len() as f64;

        for row in self.rows.borrow_mut().drain(..) {
            self.list.removeArrangedSubview(&row);
            row.removeFromSuperview();
        }
        let mut rows = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let row = SuggestionRow::new(mtm, index, item, width - PADDING * 2.0);
            self.list.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor(&self.list.widthAnchor())
                .setActive(true);
            rows.push(row);
        }
        *self.rows.borrow_mut() = rows;
        *self.items.borrow_mut() = items;

        self.panel.setFrame_display(
            NSRect::new(
                NSPoint::new(on_screen.origin.x, on_screen.origin.y - GAP - height),
                NSSize::new(width, height),
            ),
            true,
        );
        if !self.panel.isVisible() || self.panel.parentWindow().is_none() {
            // SAFETY: window と panel はどちらも有効で、panel は子ウィンドウにしても SuggestionsPopup が持つ
            unsafe { window.addChildWindow_ordered(&self.panel, NSWindowOrderingMode::Above) };
        }
        self.panel.orderFront(None);
    }

    pub fn hide(&self) {
        if let Some(parent) = self.panel.parentWindow() {
            parent.removeChildWindow(&self.panel);
        }
        self.panel.orderOut(None);
        self.selected.set(None);
    }

    /// ↑（-1）↓（+1）で選ぶ候補を動かす。選んだ候補の URL（選択を外したら入力していた文字）を返す
    pub fn move_selection(&self, delta: isize) -> Option<String> {
        let count = self.items.borrow().len();
        if count == 0 {
            return None;
        }
        let next = match (self.selected.get(), delta > 0) {
            (None, true) => Some(0),
            (None, false) => Some(count - 1),
            (Some(i), true) if i + 1 < count => Some(i + 1),
            (Some(i), false) if i > 0 => Some(i - 1),
            // 端を越えたら選択を外す
            _ => None,
        };
        self.select(next);
        Some(match next {
            Some(i) => self.items.borrow()[i].url.clone(),
            None => self.typed.borrow().clone(),
        })
    }

    fn select(&self, index: Option<usize>) {
        self.selected.set(index);
        for (i, row) in self.rows.borrow().iter().enumerate() {
            row.set_selected(Some(i) == index);
        }
    }

    /// ↑↓ で選ぶ前に入力していた文字
    pub fn typed(&self) -> String {
        self.typed.borrow().clone()
    }

    /// `index` 番目の候補の URL
    pub fn url_at(&self, index: usize) -> Option<String> {
        self.items.borrow().get(index).map(|s| s.url.clone())
    }
}
