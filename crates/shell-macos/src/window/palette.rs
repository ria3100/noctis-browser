// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Command palette (⌘K): switch tabs, run menu items, open bookmarks and history, search, or
//! ask AI from the keyboard.
//!
//! Tabs are searched across all windows and spaces; menu items are limited to those enabled
//! when the palette opens. A leading `:` (commands), `>` (run in a new terminal), `@` (tabs),
//! `#` (bookmarks) or `/` (history) limits the results to that kind.

mod swift;

use std::cell::{Cell, OnceCell, RefCell};

use objc2::rc::{Retained, Weak};
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::NSEventModifierFlags;
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBox, NSBoxType, NSClickGestureRecognizer, NSColor,
    NSControl, NSControlTextEditingDelegate, NSFocusRingType, NSFont, NSImageView, NSLineBreakMode,
    NSMenu, NSMenuItem, NSPanel, NSResponder, NSStackView, NSTextField, NSTextFieldDelegate,
    NSTextView, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSVisualEffectBlendingMode,
    NSVisualEffectState, NSVisualEffectView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};

use crate::cocoa::{WebViewExt, keep_when_closed};
use crate::ui::tokens::{color, radius, spacing, text};
use crate::ui::{round_corners, symbol_image};
use crate::window::{TabId, WindowController, all_controllers};

const WIDTH: f64 = 600.0;
const FIELD_HEIGHT: f64 = 48.0;

const ROW_HEIGHT: f64 = 36.0;
const MAX_ROWS: usize = 10;

const TOP_OFFSET: f64 = 90.0;

const CORNER_RADIUS: f64 = radius::PANEL;

const FIELD_FONT_SIZE: f64 = text::HEADING;

const MAX_TABS: usize = 6;
const MAX_COMMANDS: usize = 6;
const MAX_PAGES: usize = 5;
const HINT_HEIGHT: f64 = 24.0;

enum Action {
    /// Brings another window to the front if needed.
    Tab(Weak<WindowController>, TabId),
    Menu(Retained<NSMenuItem>),
    Open(url::Url),
    Ask(String),
    Terminal(String),
}

/// Kind of results a leading character limits the palette to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Commands,
    Terminal,
    Tabs,
    Bookmarks,
    History,
}

impl Scope {
    const ALL: [(char, Self); 5] = [
        (':', Self::Commands),
        ('>', Self::Terminal),
        ('@', Self::Tabs),
        ('#', Self::Bookmarks),
        ('/', Self::History),
    ];

    /// Splits a leading scope character from the query.
    fn parse(query: &str) -> (Option<Self>, &str) {
        let mut chars = query.chars();
        let scope = chars
            .next()
            .and_then(|first| Self::ALL.iter().find(|(c, _)| *c == first))
            .map(|(_, scope)| *scope);
        match scope {
            Some(scope) => (Some(scope), chars.as_str().trim()),
            None => (None, query),
        }
    }

    /// The scope that applies: `>` is plain text where no terminal can be opened.
    fn available(scope: Option<Self>, terminal: bool) -> Option<Self> {
        scope.filter(|s| *s != Self::Terminal || terminal)
    }

    fn symbol(self) -> &'static str {
        match self {
            Self::Commands => "command",
            Self::Terminal => "terminal",
            Self::Tabs => "square.on.square",
            Self::Bookmarks => "bookmark",
            Self::History => "clock",
        }
    }
}

struct Entry {
    /// Set when the list is made; no two rows of any list share one.
    id: u64,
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
    icon: OnceCell<Retained<NSImageView>>,
    list: OnceCell<Retained<NSStackView>>,
    /// Modifier keys for opening pages; shown while a result opens a page.
    hint: OnceCell<Retained<NSTextField>>,
    entries: RefCell<Vec<Entry>>,
    /// Menu items enabled when the palette opened; titles include the menu path.
    commands: RefCell<Vec<(String, Retained<NSMenuItem>)>>,
    rows: RefCell<Vec<Retained<NSBox>>>,
    selected: Cell<usize>,
    /// The Swift content while the palette is open (`NOCTIS_SWIFT_UI=1`), and what it last got.
    swift: RefCell<Option<crate::swift_ui::SwiftView>>,
    swift_query: RefCell<String>,
    generation: Cell<u64>,
    last_row: Cell<u64>,
    /// The space the owner was in when the results were made.
    listed_scope: RefCell<Option<crate::space::Scope>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisCommandPalette"]
    #[ivars = PaletteIvars]
    pub(crate) struct Palette;

    impl Palette {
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
            } else if command == sel!(insertNewline:) || command == sel!(insertNewlineIgnoringFieldEditor:) || crate::ui::current_return_key(self.mtm()).is_some() {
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
        /// Closes when another window is clicked.
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.close();
        }
    }
);

define_class!(
    /// Borderless panel that can still become key, so the field accepts input.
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
        // SAFETY: Calls NSObject's init.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let _ = this.ivars().owner.set(Weak::from(owner));
        this.build();
        this
    }

    fn build(&self) {
        let mtm = self.mtm();
        // SAFETY: PalettePanel subclasses NSPanel and is ready after NSPanel's designated initializer.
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
        if crate::swift_ui::enabled() {
            let _ = self.ivars().panel.set(panel);
            return;
        }

        let effect = NSVisualEffectView::new(mtm);
        effect.setMaterial(color::FLOATING);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        round_corners(&effect, CORNER_RADIUS);
        panel.setContentView(Some(&effect));

        let icon = NSImageView::new(mtm);
        icon.setImage(symbol_image("magnifyingglass", &tr!("window-search")).as_deref());
        icon.setContentTintColor(Some(&color::secondary_text()));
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
        field.setPlaceholderString(Some(&NSString::from_str(&tr!(
            "window-palette-placeholder"
        ))));
        // SAFETY: The delegate is weak; the palette is owned by the window's ivars and outlives the panel.
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(self))) };
        effect.addSubview(&field);

        let list = NSStackView::new(mtm);
        list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        list.setSpacing(0.0);
        effect.addSubview(&list);

        let hint = NSTextField::labelWithString(
            &NSString::from_str(&tr!("window-palette-open-hint")),
            mtm,
        );
        hint.setFont(Some(&NSFont::systemFontOfSize(text::caption())));
        hint.setTextColor(Some(&color::secondary_text()));
        hint.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        hint.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        hint.setHidden(true);
        effect.addSubview(&hint);

        let ivars = self.ivars();
        let _ = ivars.hint.set(hint);
        let _ = ivars.panel.set(panel);
        let _ = ivars.field.set(field);
        let _ = ivars.icon.set(icon);
        let _ = ivars.list.set(list);
    }

    fn owner(&self) -> Option<Retained<WindowController>> {
        self.ivars().owner.get().and_then(Weak::load)
    }

    fn is_private(&self) -> bool {
        self.owner().is_some_and(|o| o.is_private())
    }

    pub(crate) fn show(&self, window: &NSWindow) {
        let ivars = self.ivars();
        let Some(panel) = ivars.panel.get() else {
            return;
        };
        // Collect menu items while the browser window is still frontmost, so validation reflects it.
        let commands = NSApplication::sharedApplication(self.mtm())
            .mainMenu()
            .map_or_else(Vec::new, |menu| menu_commands(&menu, "", self.is_private()));
        ivars.commands.replace(commands);
        crate::ui::match_appearance(panel, window);
        let Some(field) = ivars.field.get() else {
            return self.show_swift(window, panel);
        };
        field.setStringValue(&NSString::from_str(""));
        self.refresh();
        let frame = window.frame();
        let height = panel.frame().size.height;
        panel.setFrameOrigin(NSPoint::new(
            frame.origin.x + ((frame.size.width - WIDTH) / 2.0).round(),
            frame.origin.y + frame.size.height - TOP_OFFSET - height,
        ));
        // SAFETY: Only attaches the panel as a child window; it is removed on close.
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
        self.close_swift();
    }

    /// Makes the open palette's results again, keeping what is typed, once its window is in
    /// another space than they were made for.
    fn follow_space(&self) {
        if !self.ivars().panel.get().is_some_and(|p| p.isVisible()) {
            return;
        }
        let scope = self.owner().map(|o| o.current_scope());
        if *self.ivars().listed_scope.borrow() == scope {
            return;
        }
        if self.ivars().field.get().is_some() {
            self.refresh();
        } else {
            let query = self.ivars().swift_query.borrow().clone();
            let symbol = self.find(&query);
            self.update_swift(symbol);
        }
    }

    fn refresh(&self) {
        let query = self
            .ivars()
            .field
            .get()
            .map_or_else(String::new, |f| f.stringValue().to_string());
        let symbol = self.find(&query);
        if let Some(icon) = self.ivars().icon.get() {
            icon.setImage(symbol_image(symbol, &tr!("window-search")).as_deref());
        }
        self.rebuild_rows();
    }

    /// Makes the results for `query` and returns the field's icon for their scope.
    fn find(&self, query: &str) -> &'static str {
        let query = query.trim();
        let (scope, _) = Scope::parse(query);
        let terminal = self.owner().is_some_and(|o| o.can_open_terminal());
        let scope = Scope::available(scope, terminal);
        let mut entries = match scope {
            Some(scope) => self.collect_scoped(scope, Scope::parse(query).1),
            None => self.collect(query),
        };
        entries.truncate(MAX_ROWS);
        self.ivars()
            .listed_scope
            .replace(self.owner().map(|o| o.current_scope()));
        for entry in &mut entries {
            entry.id = self.ivars().last_row.get() + 1;
            self.ivars().last_row.set(entry.id);
        }
        self.ivars()
            .generation
            .set(self.ivars().generation.get() + 1);
        self.ivars().entries.replace(entries);
        self.ivars().selected.set(0);
        scope.map_or("magnifyingglass", Scope::symbol)
    }

    fn collect(&self, query: &str) -> Vec<Entry> {
        let mut entries = tab_entries(query, MAX_TABS, self.is_private());
        // Menu items, only when there is input.
        if !query.is_empty() {
            entries.extend(self.command_entries(query, MAX_COMMANDS));
        }
        if query.is_empty() {
            return entries;
        }
        let owner = self.owner();
        if let Some(space) = owner.as_ref().and_then(|o| o.current_space()) {
            let pages = crate::library::with_space_storage(&space, |storage| {
                storage.suggestions(query, MAX_PAGES).unwrap_or_default()
            })
            .unwrap_or_default();
            for page in pages {
                entries.extend(page_entry(
                    if page.bookmarked { "bookmark" } else { "clock" },
                    page.title,
                    page.url,
                ));
            }
        }
        // Search/open and ask come last and always stay within the rows shown.
        let mut trailing = Vec::new();
        let engine = crate::window::search_engine();
        if let Some(url) = noctis_core::resolve_location(query, engine) {
            let is_search = engine.search_url(query).is_some_and(|s| s == url);
            trailing.push(Entry {
                id: 0,
                symbol: if is_search {
                    "magnifyingglass"
                } else {
                    "globe"
                },
                title: if is_search {
                    tr!(
                        "window-palette-search",
                        engine = engine.name(),
                        query = query
                    )
                } else {
                    tr!("window-palette-open", url = url.to_string())
                },
                detail: tr!("window-new-tab-label"),
                action: Action::Open(url),
            });
        }
        if let Some(owner) = owner
            .as_ref()
            .filter(|o| offers_ask(o.is_private(), o.active_web_view().is_some()))
        {
            let (known, agent) = owner.page_agent();
            trailing.push(Entry {
                id: 0,
                symbol: "sparkles",
                title: tr!(
                    "window-palette-ask",
                    known = known,
                    agent = agent,
                    query = query
                ),
                detail: tr!("window-agent"),
                action: Action::Ask(query.to_owned()),
            });
        }
        with_trailing(entries, trailing, MAX_ROWS)
    }

    /// Results after a scope character; `query` is the text after it.
    fn collect_scoped(&self, scope: Scope, query: &str) -> Vec<Entry> {
        match scope {
            Scope::Tabs => tab_entries(query, MAX_ROWS, self.is_private()),
            Scope::Commands => self.command_entries(query, MAX_ROWS),
            Scope::Terminal => {
                if query.is_empty() {
                    return Vec::new();
                }
                vec![Entry {
                    id: 0,
                    symbol: "terminal",
                    title: tr!("window-palette-terminal", command = query),
                    detail: String::new(),
                    action: Action::Terminal(query.to_owned()),
                }]
            }
            Scope::Bookmarks | Scope::History => {
                let Some(space) = self.owner().and_then(|o| o.current_space()) else {
                    return Vec::new();
                };
                let pages: Vec<(String, String)> =
                    crate::library::with_space_storage(&space, |storage| {
                        if scope == Scope::Bookmarks {
                            storage.bookmarks(query).map(|list| {
                                list.into_iter()
                                    .take(MAX_ROWS)
                                    .map(|b| (b.title, b.url))
                                    .collect()
                            })
                        } else {
                            storage
                                .history(query, MAX_ROWS)
                                .map(|list| list.into_iter().map(|h| (h.title, h.url)).collect())
                        }
                    })
                    .and_then(Result::ok)
                    .unwrap_or_default();
                pages
                    .into_iter()
                    .filter_map(|(title, url)| page_entry(scope.symbol(), title, url))
                    .collect()
            }
        }
    }

    /// Enabled menu items whose path contains `query` (all of them when it is empty).
    fn command_entries(&self, query: &str, limit: usize) -> Vec<Entry> {
        let lower = query.to_lowercase();
        self.ivars()
            .commands
            .borrow()
            .iter()
            .filter(|(path, _)| path.to_lowercase().contains(&lower))
            .take(limit)
            .map(|(path, item)| Entry {
                id: 0,
                symbol: "command",
                title: item.title().to_string(),
                detail: path.clone(),
                action: Action::Menu(item.clone()),
            })
            .collect()
    }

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
        #[expect(clippy::cast_precision_loss, reason = "the row count is small")]
        let list_height = ivars.entries.borrow().len().min(MAX_ROWS) as f64 * ROW_HEIGHT;
        let padding = if list_height > 0.0 { 8.0 } else { 0.0 };
        let opens_pages = ivars
            .entries
            .borrow()
            .iter()
            .take(MAX_ROWS)
            .any(|e| matches!(e.action, Action::Open(_)));
        let hint_height = if opens_pages { HINT_HEIGHT } else { 0.0 };
        if let Some(hint) = ivars.hint.get() {
            hint.setHidden(!opens_pages);
            hint.setFrame(NSRect::new(
                NSPoint::new(12.0, 4.0),
                NSSize::new(WIDTH - 24.0, HINT_HEIGHT - 8.0),
            ));
        }
        let height = FIELD_HEIGHT + list_height + padding + hint_height;
        let mut frame = panel.frame();
        // Keep the top edge fixed while resizing.
        frame.origin.y += frame.size.height - height;
        frame.size.height = height;
        panel.setFrame_display(frame, true);
        field.setFrame(NSRect::new(
            NSPoint::new(46.0, height - FIELD_HEIGHT + 12.0),
            NSSize::new(WIDTH - 64.0, 26.0),
        ));
        if let Some(icon) = ivars.icon.get() {
            icon.setFrameOrigin(NSPoint::new(18.0, height - FIELD_HEIGHT));
        }
        list.setFrame(NSRect::new(
            NSPoint::new(6.0, hint_height + padding / 2.0),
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
        row.setCornerRadius(radius::ROW);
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
        icon.setContentTintColor(Some(&color::secondary_text()));
        let title = NSTextField::labelWithString(&NSString::from_str(&entry.title), mtm);
        title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        title.setContentCompressionResistancePriority_forOrientation(
            250.0,
            objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
        );
        let detail = NSTextField::labelWithString(&NSString::from_str(&entry.detail), mtm);
        detail.setTextColor(Some(&color::secondary_text()));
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
        stack.setSpacing(spacing::STANDARD);
        stack.setEdgeInsets(objc2_foundation::NSEdgeInsets {
            top: 0.0,
            left: spacing::MEDIUM,
            bottom: 0.0,
            right: spacing::MEDIUM,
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
        // SAFETY: The target is self, which outlives the panel; the action is rowClicked:.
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
                crate::ui::row::selected_fill(false)
            } else {
                NSColor::clearColor()
            };
            row.setFillColor(&fill);
            if let Some(content) = row.contentView()
                && let Some(stack) = content.subviews().firstObject()
            {
                for view in stack.subviews() {
                    if let Ok(label) = view.downcast::<NSTextField>() {
                        let color = if label
                            .font()
                            .is_some_and(|f| f.pointSize() < NSFont::systemFontSize())
                        {
                            color::secondary_text()
                        } else {
                            color::text()
                        };
                        label.setTextColor(Some(&color));
                    }
                }
            }
        }
    }

    fn run_selected(&self) {
        let flags = NSApplication::sharedApplication(self.mtm())
            .currentEvent()
            .map_or(NSEventModifierFlags::empty(), |e| e.modifierFlags());
        self.run_row(self.ivars().selected.get(), flags);
    }

    /// Closes the palette and runs result `index`, opening pages by `flags`.
    fn run_row(&self, index: usize, flags: NSEventModifierFlags) {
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
                if let Some(command) = super::command::command_of(&item) {
                    // A closed tab is kept by the window it was closed in, which reopens it, as
                    // from the History menu.
                    let keeper = matches!(command, super::command::Command::ReopenClosedTab { .. })
                        .then(|| item.target()?.downcast::<WindowController>().ok())
                        .flatten();
                    if let Some(keeper) = keeper {
                        if let Some(window) = keeper.ivars().window.get() {
                            window.makeKeyAndOrderFront(None);
                        }
                        keeper.perform(command);
                    } else if let Some(owner) = &owner {
                        owner.perform(command);
                    }
                    return;
                }
                if let Some(owner) = &owner
                    && let Some(window) = owner.ivars().window.get()
                {
                    window.makeKeyWindow();
                }
                // SAFETY: Only reads the parent menu of an item that is in a menu.
                if let Some(menu) = unsafe { item.menu() } {
                    // Checked again: what the item acts on may have changed since it was listed.
                    menu.update();
                    let index = menu.indexOfItem(&item);
                    if index >= 0 && item.isEnabled() {
                        menu.performActionForItemAtIndex(index);
                    }
                }
            }
            Action::Open(url) => {
                if let Some(owner) = owner {
                    open_page(&owner, &url, flags);
                }
            }
            Action::Ask(text) => {
                if let Some(owner) = owner {
                    owner.ask_ai_about_page(Some(&text));
                }
            }
            Action::Terminal(command) => {
                if let Some(owner) = owner {
                    owner.run_in_new_terminal(&command);
                }
            }
        }
    }
}

/// Asking AI sends the page's content to an agent, which private windows never do.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "two facts about the windows"
)]
fn offers_ask(private: bool, has_page: bool) -> bool {
    !private && has_page
}

/// Whether a window lists the tabs of another: private tabs only from a private window, and the
/// reverse.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "two facts about the windows"
)]
fn lists_tabs_of(private: bool, other_private: bool) -> bool {
    private == other_private
}

/// `entries` cut so that `trailing` stays within the `limit` rows shown.
fn with_trailing<T>(mut entries: Vec<T>, trailing: Vec<T>, limit: usize) -> Vec<T> {
    entries.truncate(limit.saturating_sub(trailing.len()));
    entries.extend(trailing);
    entries
}

/// Opens a page by the modifiers held: none for a new tab, ⇧ for the current tab, ⌥ for Split
/// View, ⌘ for a preview.
fn open_page(owner: &WindowController, url: &url::Url, flags: NSEventModifierFlags) {
    if let Some(location) = super::settings_window::parse_settings_url(url.as_str()) {
        owner.open_settings_location(&location);
        return;
    }
    if flags.contains(NSEventModifierFlags::Command) {
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) {
            owner.show_peek(&objc2_foundation::NSURLRequest::requestWithURL(&url));
        }
    } else if flags.contains(NSEventModifierFlags::Option) {
        owner.split_with_url(url);
    } else if flags.contains(NSEventModifierFlags::Shift)
        && let Some(web_view) = owner.active_web_view()
    {
        crate::webkit::load_for_user(&web_view, url);
    } else {
        owner.open_in_new_tab(url.as_str());
    }
}

/// Open tabs whose title or URL contains `query` (all of them when it is empty), in windows of
/// the same kind: private tabs only from a private window, and the reverse.
fn tab_entries(query: &str, limit: usize, private: bool) -> Vec<Entry> {
    let lower = query.to_lowercase();
    let matches = |text: &str| text.to_lowercase().contains(&lower);
    let spaces = crate::space::all();
    let mut entries = Vec::new();
    for controller in all_controllers() {
        if !lists_tabs_of(private, controller.is_private()) {
            continue;
        }
        for (id, title, url, space) in controller.tab_summaries() {
            if entries.len() >= limit {
                return entries;
            }
            if matches(&title) || matches(&url) {
                let space_name = space
                    .space()
                    .and_then(|s| spaces.iter().find(|x| x.id == *s))
                    .map_or_else(|| tr!("window-palette-private"), crate::space::space_label);
                entries.push(Entry {
                    id: 0,
                    symbol: "square.on.square",
                    title,
                    detail: tr!("window-palette-tab", space = space_name),
                    action: Action::Tab(Weak::from(&*controller), id),
                });
            }
        }
    }
    entries
}

/// A bookmark or history page that opens in a new tab; `None` for an invalid URL.
fn page_entry(symbol: &'static str, title: String, url: String) -> Option<Entry> {
    let parsed = url::Url::parse(&url).ok()?;
    Some(Entry {
        id: 0,
        symbol,
        title: if title.is_empty() { url.clone() } else { title },
        detail: url,
        action: Action::Open(parsed),
    })
}

/// Currently enabled items in the menu; titles join the menu path with "›".
/// The commands of `menu` and its submenus, for a palette opened from a private window when
/// `private`. Items of browser windows of the other kind are left out, so their titles do not
/// show.
fn menu_commands(
    menu: &NSMenu,
    prefix: &str,
    private: bool,
) -> Vec<(String, Retained<NSMenuItem>)> {
    menu.update();
    let mut commands = Vec::new();
    for (index, item) in menu.itemArray().iter().enumerate() {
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
            // The app menu has an empty title; show the app name instead.
            let prefix = if prefix.is_empty() && title.is_empty() {
                crate::app::APP_NAME.to_owned()
            } else {
                path
            };
            commands.extend(menu_commands(&submenu, &prefix, private));
        } else if item.action().is_some()
            && item.isEnabled()
            && !title.is_empty()
            && keeps_window_item(private, filled_for_window(menu, index), window_kind(&item))
        {
            commands.push((path, item));
        }
    }
    commands
}

/// Whether item `index` of `menu` was made from one window's data when the menu was last opened.
/// Such items stay in the menu after that window is closed.
fn filled_for_window(menu: &NSMenu, index: usize) -> bool {
    crate::menu::is_recently_closed_menu(menu)
        || crate::menu::is_extensions_menu(menu)
        || (crate::menu::is_bookmarks_menu(menu)
            && isize::try_from(index).is_ok_and(|i| i >= crate::menu::BOOKMARKS_MENU_FIXED_ITEMS))
}

/// Whether the browser window an item belongs to (its target: the window itself, as in the Window
/// menu, or its controller) is private; `None` for any other item.
fn window_kind(item: &NSMenuItem) -> Option<bool> {
    let target = item.target()?;
    match target.downcast::<WindowController>() {
        Ok(controller) => Some(controller.is_private()),
        Err(target) => {
            let window = target.downcast::<objc2_app_kit::NSWindow>().ok()?;
            crate::window::controller_for_window(&window).map(|c| c.is_private())
        }
    }
}

/// Whether a palette lists a menu item: one that belongs to a browser window only when that
/// window is of the same kind as the palette's, as with tabs. Items of no window are listed,
/// unless they were made from one window's data and it is gone.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "facts about the item and the windows"
)]
fn keeps_window_item(private: bool, filled: bool, window_private: Option<bool>) -> bool {
    window_private.map_or(!filled, |other| other == private)
}

impl WindowController {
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

    pub(super) fn refresh_palette_space(&self) {
        if let Some(palette) = self.ivars().palette.get() {
            palette.follow_space();
        }
    }

    /// Tabs for the palette: ID, title, URL, space.
    fn tab_summaries(&self) -> Vec<(TabId, String, String, crate::space::Scope)> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .filter(|tab| !tab.hidden)
            .map(|tab| {
                let title = super::sidebar::row_label(tab);
                let url = tab
                    .web_view
                    .url()
                    .and_then(|u| u.absoluteString())
                    .map(|u| u.to_string())
                    .or_else(|| tab.pending.as_ref().map(|p| p.url.clone()))
                    .unwrap_or_default();
                (tab.id, title, url, tab.scope.clone())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Scope, lists_tabs_of, offers_ask, with_trailing};

    #[test]
    fn private_windows_never_offer_to_ask_ai() {
        assert!(offers_ask(false, true));
        assert!(!offers_ask(true, true));
        assert!(!offers_ask(false, false), "no page to ask about");
    }

    #[test]
    fn tabs_are_listed_only_between_windows_of_one_kind() {
        assert!(lists_tabs_of(false, false));
        assert!(lists_tabs_of(true, true));
        assert!(
            !lists_tabs_of(false, true),
            "a private tab in a normal window"
        );
        assert!(
            !lists_tabs_of(true, false),
            "a normal tab in a private window"
        );
    }

    #[test]
    fn the_terminal_scope_needs_a_terminal() {
        let terminal = Some(Scope::Terminal);
        assert_eq!(Scope::available(terminal, true), terminal);
        assert_eq!(Scope::available(terminal, false), None);
        let tabs = Some(Scope::Tabs);
        assert_eq!(Scope::available(tabs, false), tabs);
    }

    #[test]
    fn trailing_rows_stay_in_the_rows_shown() {
        assert_eq!(with_trailing(vec![1, 2, 3, 4], vec![8, 9], 4), [1, 2, 8, 9]);
        assert_eq!(with_trailing(vec![1], vec![8, 9], 4), [1, 8, 9]);
    }

    #[test]
    fn parses_scope_characters() {
        assert_eq!(Scope::parse(":split"), (Some(Scope::Commands), "split"));
        assert_eq!(Scope::parse("> ls -la"), (Some(Scope::Terminal), "ls -la"));
        assert_eq!(Scope::parse("@"), (Some(Scope::Tabs), ""));
        assert_eq!(Scope::parse("#docs"), (Some(Scope::Bookmarks), "docs"));
        assert_eq!(Scope::parse("/rust"), (Some(Scope::History), "rust"));
        assert_eq!(Scope::parse("rust"), (None, "rust"));
        assert_eq!(Scope::parse(""), (None, ""));
    }

    #[test]
    fn lists_window_items_only_of_the_same_kind() {
        use super::keeps_window_item;
        for filled in [false, true] {
            assert!(
                keeps_window_item(false, filled, Some(false)),
                "normal from normal"
            );
            assert!(
                keeps_window_item(true, filled, Some(true)),
                "private from private"
            );
            assert!(
                !keeps_window_item(false, filled, Some(true)),
                "private from normal"
            );
            assert!(
                !keeps_window_item(true, filled, Some(false)),
                "normal from private"
            );
        }
        assert!(keeps_window_item(false, false, None), "not a window's item");
        assert!(keeps_window_item(true, false, None), "not a window's item");
        assert!(!keeps_window_item(false, true, None), "its window is gone");
        assert!(!keeps_window_item(true, true, None), "its window is gone");
    }
}
