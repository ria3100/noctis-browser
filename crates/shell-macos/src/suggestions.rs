// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Address bar suggestions (open tabs, bookmarks, history and search suggestions) shown below
//! the field while typing.
//!
//! Rows sit in a non-key child panel so focus stays in the field; ↑↓ select, click/Enter opens.

use crate::cocoa::keep_when_closed;
use crate::ui::tokens::{color, radius, spacing, text};
use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSEvent, NSFont, NSImageView, NSLayoutAttribute,
    NSLineBreakMode, NSPanel, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectBlendingMode, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowOrderingMode, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

/// Maximum number of suggestions shown.
pub const LIMIT: usize = 8;
const ROW_HEIGHT: f64 = 30.0;
const PADDING: f64 = spacing::SMALL;
/// Gap between the address bar and the list.
const GAP: f64 = spacing::SMALL;
const CORNER_RADIUS: f64 = radius::PANEL;
/// Corner radius of the selected row's highlight.
const ROW_CORNER_RADIUS: f64 = radius::ROW;
const ICON_SIZE: f64 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An open tab (its raw id) in a window of the same kind.
    Tab(u64),
    Bookmark,
    History,
    /// A search engine suggestion; `text` is the query.
    Search,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub kind: Kind,
    /// The URL, or the query for `Kind::Search`.
    pub text: String,
    pub title: String,
}

impl Entry {
    pub fn from_storage(suggestion: noctis_storage::Suggestion) -> Self {
        Self {
            kind: if suggestion.bookmarked {
                Kind::Bookmark
            } else {
                Kind::History
            },
            text: suggestion.url,
            title: suggestion.title,
        }
    }
}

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
        /// The panel never becomes key, so accept the first click.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            // The list is a child window; forward the click to the parent browser window.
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
    fn new(mtm: MainThreadMarker, index: usize, suggestion: &Entry, width: f64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RowIvars {
            index,
            background: RefCell::new(None),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, ROW_HEIGHT));
        // SAFETY: Initializes a freshly allocated NSView subclass (ivars set) via initWithFrame:.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.setTranslatesAutoresizingMaskIntoConstraints(false);
        this.heightAnchor()
            .constraintEqualToConstant(ROW_HEIGHT)
            .setActive(true);

        let background = NSBox::new(mtm);
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(ROW_CORNER_RADIUS);
        background.setFillColor(&crate::ui::row::selected_fill(false));
        background.setHidden(true);
        background.setFrame(frame);
        background.setAutoresizingMask(
            objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable
                | objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        this.addSubview(&background);

        let content = RowContent::of(suggestion);
        let (symbol, description) = (content.symbol, content.description);
        let icon = NSImageView::imageViewWithImage(
            &crate::ui::symbol_image(symbol, &description).expect("SF Symbol exists"),
            mtm,
        );
        icon.setContentTintColor(Some(&color::secondary_text()));
        icon.setFrame(NSRect::new(
            NSPoint::new(10.0, (ROW_HEIGHT - ICON_SIZE) / 2.0),
            NSSize::new(ICON_SIZE, ICON_SIZE),
        ));
        this.addSubview(&icon);

        let label = NSTextField::labelWithString(&NSString::from_str(&content.title), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(text::body())));
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let url = NSTextField::labelWithString(&NSString::from_str(&content.detail), mtm);
        url.setFont(Some(&NSFont::systemFontOfSize(text::body())));
        url.setTextColor(Some(&color::secondary_text()));
        url.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let text = NSStackView::stackViewWithViews(
            &objc2_foundation::NSArray::from_retained_slice(&[
                Retained::into_super(Retained::into_super(label)),
                Retained::into_super(Retained::into_super(url.clone())),
            ]),
            mtm,
        );
        text.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        text.setSpacing(spacing::STANDARD);
        // Truncate the URL first when narrow.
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

/// What a suggestion row shows.
struct RowContent {
    symbol: &'static str,
    /// What VoiceOver reads for the symbol.
    description: String,
    title: String,
    /// Dimmed after the title.
    detail: String,
}

impl RowContent {
    fn of(suggestion: &Entry) -> Self {
        let (symbol, description) = match suggestion.kind {
            Kind::Tab(_) => ("square.on.square", tr!("sidebar-suggestion-tab")),
            Kind::Bookmark => ("star.fill", tr!("sidebar-suggestion-bookmark")),
            Kind::History => ("clock", tr!("sidebar-suggestion-history")),
            Kind::Search => ("magnifyingglass", tr!("sidebar-suggestion-search")),
        };
        // Title — URL, with the URL dimmed; open tabs say they switch to the tab.
        let title = if suggestion.kind == Kind::Search {
            suggestion.text.clone()
        } else if suggestion.title.is_empty() {
            display_url(&suggestion.text)
        } else {
            suggestion.title.clone()
        };
        let detail = match suggestion.kind {
            Kind::Tab(_) => format!(
                "— {} · {}",
                tr!("sidebar-suggestion-switch-to-tab"),
                display_url(&suggestion.text)
            ),
            Kind::Search => String::new(),
            Kind::Bookmark | Kind::History => format!("— {}", display_url(&suggestion.text)),
        };
        Self {
            symbol,
            description,
            title: crate::ui::display_text(&title).into_owned(),
            detail: crate::ui::display_text(&detail).into_owned(),
        }
    }

    fn swift(self) -> crate::swift_ui::contract::SuggestionRow {
        crate::swift_ui::contract::SuggestionRow {
            symbol: self.symbol.to_owned(),
            description: self.description,
            title: self.title,
            detail: self.detail,
        }
    }
}

/// URL without scheme, `www.` and trailing slash, for display.
pub fn display_url(url: &str) -> String {
    let url = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let url = url.strip_prefix("www.").unwrap_or(url);
    url.strip_suffix('/').unwrap_or(url).to_owned()
}

pub struct SuggestionsPopup {
    panel: Retained<NSPanel>,
    list: Retained<NSStackView>,
    rows: RefCell<Vec<Retained<SuggestionRow>>>,
    items: RefCell<Vec<Entry>>,
    selected: Cell<Option<usize>>,
    /// Text typed before selecting with ↑↓, restored when the selection is cleared.
    typed: RefCell<String>,
    /// The rows drawn in Swift (`NOCTIS_SWIFT_UI=1`) in place of `list`.
    swift: Option<crate::swift_ui::SwiftView>,
}

impl SuggestionsPopup {
    /// `swift` draws the rows when given.
    pub fn new(mtm: MainThreadMarker, swift: Option<crate::swift_ui::SwiftView>) -> Self {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 100.0)),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        keep_when_closed(&panel);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setHidesOnDeactivate(true);

        let effect = NSVisualEffectView::new(mtm);
        effect.setMaterial(color::FLOATING);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        effect.setWantsLayer(true);
        if let Some(layer) = effect.layer() {
            // SAFETY: Sets CALayer's cornerRadius (CGFloat) and masksToBounds (BOOL).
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
        if let Some(swift) = &swift {
            let view = &swift.view;
            effect.addSubview(view);
            for constraint in [
                view.topAnchor()
                    .constraintEqualToAnchor(&effect.topAnchor()),
                view.bottomAnchor()
                    .constraintEqualToAnchor(&effect.bottomAnchor()),
                view.leadingAnchor()
                    .constraintEqualToAnchor(&effect.leadingAnchor()),
                view.trailingAnchor()
                    .constraintEqualToAnchor(&effect.trailingAnchor()),
            ] {
                constraint.setActive(true);
            }
        }

        Self {
            panel,
            list,
            rows: RefCell::new(Vec::new()),
            items: RefCell::new(Vec::new()),
            selected: Cell::new(None),
            typed: RefCell::new(String::new()),
            swift,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// Shows `items` below `anchor`, or hides the list when empty.
    pub fn show(&self, window: &NSWindow, anchor: &NSView, typed: &str, items: Vec<Entry>) {
        if items.is_empty() {
            self.hide();
            return;
        }
        crate::ui::match_appearance(&self.panel, window);
        let mtm = MainThreadMarker::from(&*self.panel);
        typed.clone_into(&mut self.typed.borrow_mut());
        self.selected.set(None);

        let in_window = anchor.convertRect_toView(anchor.bounds(), None);
        let on_screen = window.convertRectToScreen(in_window);
        let width = on_screen.size.width;
        #[expect(
            clippy::cast_precision_loss,
            reason = "at most a dozen or so suggestions"
        )]
        let height = PADDING * 2.0 + ROW_HEIGHT * items.len() as f64;

        *self.items.borrow_mut() = items;
        if self.swift.is_some() {
            self.draw_swift();
        } else {
            self.make_rows(mtm, width);
        }

        self.panel.setFrame_display(
            NSRect::new(
                NSPoint::new(on_screen.origin.x, on_screen.origin.y - GAP - height),
                NSSize::new(width, height),
            ),
            true,
        );
        if !self.panel.isVisible() || self.panel.parentWindow().is_none() {
            // SAFETY: Both windows are valid; `SuggestionsPopup` keeps owning the child panel.
            unsafe { window.addChildWindow_ordered(&self.panel, NSWindowOrderingMode::Above) };
        }
        self.panel.orderFront(None);
    }

    fn make_rows(&self, mtm: MainThreadMarker, width: f64) {
        for row in self.rows.borrow_mut().drain(..) {
            self.list.removeArrangedSubview(&row);
            row.removeFromSuperview();
        }
        let mut rows = Vec::new();
        for (index, item) in self.items.borrow().iter().enumerate() {
            let row = SuggestionRow::new(mtm, index, item, width - PADDING * 2.0);
            self.list.addArrangedSubview(&row);
            row.widthAnchor()
                .constraintEqualToAnchor(&self.list.widthAnchor())
                .setActive(true);
            rows.push(row);
        }
        *self.rows.borrow_mut() = rows;
    }

    /// Sends the rows and the selection to the Swift view.
    fn draw_swift(&self) {
        let Some(swift) = &self.swift else {
            return;
        };
        swift.update(&crate::swift_ui::contract::Suggestions {
            rows: self
                .items
                .borrow()
                .iter()
                .map(|item| RowContent::of(item).swift())
                .collect(),
            selected: self
                .selected
                .get()
                .and_then(|index| u32::try_from(index).ok()),
        });
    }

    pub fn hide(&self) {
        if let Some(parent) = self.panel.parentWindow() {
            parent.removeChildWindow(&self.panel);
        }
        self.panel.orderOut(None);
        self.selected.set(None);
    }

    /// Moves the selection by `delta` (−1 up, +1 down). Returns the selected URL, or the typed
    /// text when the selection is cleared.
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
            // Moving past either end clears the selection.
            _ => None,
        };
        self.select(next);
        Some(match next {
            Some(i) => self.items.borrow()[i].text.clone(),
            None => self.typed.borrow().clone(),
        })
    }

    fn select(&self, index: Option<usize>) {
        self.selected.set(index);
        for (i, row) in self.rows.borrow().iter().enumerate() {
            row.set_selected(Some(i) == index);
        }
        self.draw_swift();
    }

    /// The row chosen with ↑↓, if the list is shown.
    pub fn selected_index(&self) -> Option<usize> {
        self.is_visible().then(|| self.selected.get()).flatten()
    }
}
