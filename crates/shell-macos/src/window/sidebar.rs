// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Vertical-tab sidebar and tab rows.

use std::cell::RefCell;
use std::collections::HashMap;

use super::snapshot::Change;
use crate::cocoa::TargetAction;
use crate::ui::is_same_object;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityRadioButtonRole, NSAccessibilitySplitterRole,
    NSAccessibilityTabButtonSubrole, NSCursor,
};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSButton, NSColor, NSEvent, NSImage,
    NSImageScaling, NSImageSymbolConfiguration, NSImageView, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSMenu, NSResponder, NSScrollView, NSStackView, NSTitlePosition,
    NSTrackingArea, NSTrackingAreaOptions, NSUserInterfaceLayoutOrientation, NSView,
    NSVisualEffectView,
};
use objc2_foundation::NSNumber;
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};

use crate::ui::tokens::{color, fill, radius, spacing, text};
use crate::ui::{self, FlippedView, symbol_image};
use crate::webkit::{is_muted, is_playing_audio, tab_label};

/// The title runs under the row's trailing controls and fades out before them: by this much
/// before the close button (or busy dot), and before the audio button too when it shows.
const TITLE_CLEAR_INSET: f64 = 24.0;
const TITLE_CLEAR_INSET_WITH_AUDIO: f64 = 48.0;
/// Inset of the close button from the row's trailing edge; its × stays 8pt from the edge.
const CLOSE_TRAILING: f64 = 5.0;
/// Gap between the audio button and the close button.
const AUDIO_GAP: f64 = spacing::TIGHT;
use crate::ui::icon_button::{self, IconButton};
use crate::window::fading_title::FadingTitle;
use crate::window::{TabId, WindowController, controller_for_view};

pub(crate) const SIDEBAR_WIDTH: f64 = 240.0;

pub(crate) const SIDEBAR_COMPACT_WIDTH: f64 = 52.0;

/// Drag-resize limits while titles are shown.
pub(crate) const SIDEBAR_MIN_WIDTH: f64 = 160.0;
pub(crate) const SIDEBAR_MAX_WIDTH: f64 = 480.0;

/// Dragging narrower than this switches to favicon-only.
pub(crate) const SIDEBAR_COMPACT_THRESHOLD: f64 = 110.0;

/// Width of the resize handle, centered on the sidebar's right edge.
pub(crate) const SIDEBAR_DIVIDER_WIDTH: f64 = 6.0;

pub(crate) const SIDEBAR_PADDING: f64 = spacing::STANDARD;

pub(crate) const TAB_ROW_HEIGHT: f64 = 32.0;

/// Centers favicons in the compact sidebar; headers and the New Tab row line up with it.
pub(super) const TAB_ICON_LEADING: f64 =
    (SIDEBAR_COMPACT_WIDTH - FAVICON_SIZE) / 2.0 - SIDEBAR_PADDING;

pub(crate) const FAVICON_SIZE: f64 = 16.0;

/// Gap between a row's icon and its title, shared by tab rows, "New Tab" and space headers so
/// their titles line up.
pub(crate) const ROW_TITLE_GAP: f64 = spacing::MEDIUM;

/// Title size in tab rows and in rows styled like them ("New Tab", folder and site stack headers).
pub(crate) const ROW_TITLE_FONT_SIZE: f64 = text::SIDEBAR_ROW;

/// Vertical gap between rows in the tab list.
const TAB_LIST_SPACING: f64 = spacing::STANDARD;
/// Space above and below the row of space dots.
const SPACE_STRIP_GAP: f64 = spacing::SMALL;
/// Space between a private window's New Tab row and the tab list.
const NEW_TAB_ROW_GAP: f64 = spacing::SMALL;

pub(crate) const TAB_CLOSE_SYMBOL_SIZE: f64 = 14.0;

/// Size of the compact-mode close badge at the favicon's top-left, and of its × symbol.
const COMPACT_CLOSE_SIZE: f64 = 14.0;
const COMPACT_CLOSE_SYMBOL_SIZE: f64 = 7.0;

define_class!(
    /// One sidebar tab row: click activates the tab, vertical drag reorders.
    /// Handles all clicks except those on buttons.
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisTabRowView"]
    pub(crate) struct TabRowView;

    impl TabRowView {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: Calls the superclass hitTest: with the same argument; returns a view or nil.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            match hit {
                Some(hit) if hit.isKindOfClass(NSButton::class()) => Some(hit),
                Some(_) => Some(Retained::into_super(Retained::into_super(self.retain()))),
                None => None,
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.begin_tab_drag(self, event);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.continue_tab_drag(event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.end_tab_drag();
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.set_tab_row_hovered(self, true);
            }
        }

        #[unsafe(method(didCloseMenu:withEvent:))]
        fn did_close_menu(&self, _menu: &NSMenu, _event: Option<&NSEvent>) {
            if let Some(app) = controller_for_view(self) {
                app.refresh_sidebar_hover();
            }
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            if let Some(app) = controller_for_view(self) {
                app.set_tab_row_hovered(self, false);
            }
        }

        /// Built when opened rather than on every refresh of the rows.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            controller_for_view(self)
                .and_then(|app| app.tab_of_row(self).map(|id| app.tab_context_menu(id)))
        }

        /// VoiceOver's "show menu"; the menu is no longer attached to the row.
        #[unsafe(method(accessibilityPerformShowMenu))]
        fn accessibility_perform_show_menu(&self) -> bool {
            let menu = controller_for_view(self)
                .and_then(|app| app.tab_of_row(self).map(|id| app.tab_context_menu(id)));
            menu.is_some_and(|menu| {
                menu.popUpMenuPositioningItem_atLocation_inView(
                    None,
                    NSPoint::new(0.0, self.bounds().size.height),
                    Some(self),
                )
            })
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            controller_for_view(self).is_some_and(|app| app.activate_tab_row(self))
        }
    }
);

/// Views of one tab row. Rows are kept in `tabs` order, so a row's index identifies its tab;
/// close buttons carry the tab ID in their tag.
#[derive(Clone)]
pub(crate) struct TabRow {
    pub(crate) background: Retained<TabRowView>,
    pub(crate) icon: Retained<NSImageView>,
    pub(crate) title: Retained<FadingTitle>,
    pub(crate) audio: Retained<IconButton>,
    pub(crate) close: Retained<IconButton>,
    /// Compact-mode close badge shown over the favicon's top-left on hover.
    pub(crate) compact_close: Retained<NSBox>,
    pub(crate) compact_close_button: Retained<IconButton>,
    pub(crate) busy: Retained<NSBox>,
    /// Favicon leading inset; tabs in folders are indented.
    pub(crate) indent: Retained<objc2_app_kit::NSLayoutConstraint>,
}

fn layout_tab_row_horizontally(
    content: &NSView,
    icon: &NSView,
    title: &NSView,
    audio: &NSView,
    close: &NSView,
) -> Retained<objc2_app_kit::NSLayoutConstraint> {
    // When the row is narrow (favicon-only), the title and close button overflow to the right and are hidden.
    // The favicon sits at a fixed offset from the leading edge, which centers it in compact mode.
    let indent = icon
        .leadingAnchor()
        .constraintEqualToAnchor_constant(&content.leadingAnchor(), TAB_ICON_LEADING);
    let layout = [
        indent.clone(),
        title
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&icon.trailingAnchor(), ROW_TITLE_GAP),
        title
            .trailingAnchor()
            .constraintEqualToAnchor(&close.trailingAnchor()),
        audio
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&close.leadingAnchor(), -AUDIO_GAP),
    ];
    for constraint in layout {
        constraint.setActive(true);
    }
    let close_trailing = close
        .trailingAnchor()
        .constraintEqualToAnchor_constant(&content.trailingAnchor(), -CLOSE_TRAILING);
    close_trailing.setPriority(500.0);
    close_trailing.setActive(true);
    indent
}

/// The title a tab's row shows: the saved one while the tab sleeps.
pub(super) fn row_label(tab: &super::Tab) -> String {
    match &tab.pending {
        Some(pending) if !pending.title.is_empty() => {
            crate::ui::display_text(&pending.title).into_owned()
        }
        Some(pending) => crate::ui::display_text(&pending.url).into_owned(),
        None => tab_label(&tab.web_view),
    }
}

pub(crate) fn row_title_font() -> Retained<objc2_app_kit::NSFont> {
    objc2_app_kit::NSFont::systemFontOfSize(ROW_TITLE_FONT_SIZE)
}

pub(crate) fn default_favicon() -> Retained<NSImage> {
    row_symbol("globe", &tr!("sidebar-web-page")).expect("SF Symbol exists")
}

thread_local! {
    static ROW_SYMBOLS: RefCell<HashMap<&'static str, Option<Retained<NSImage>>>> =
        RefCell::new(HashMap::new());
}

/// SF Symbols for tab rows, made once: rows are refreshed on every title or URL change. The
/// label does not change while the app runs.
fn row_symbol(name: &'static str, label: &str) -> Option<Retained<NSImage>> {
    ROW_SYMBOLS.with_borrow_mut(|symbols| {
        symbols
            .entry(name)
            .or_insert_with(|| symbol_image(name, label))
            .clone()
    })
}

/// The fill of the shown tab's row.
pub(crate) fn active_row_fill() -> Retained<NSColor> {
    crate::ui::row::selected_fill(false)
}

struct TabListViews {
    scroll: Retained<NSScrollView>,
    document: Retained<FlippedView>,
    tab_list: Retained<NSStackView>,
    /// Leading and trailing, active.
    edges: [Retained<objc2_app_kit::NSLayoutConstraint>; 2],
}

fn make_tab_list(mtm: MainThreadMarker) -> TabListViews {
    let tab_list = NSStackView::new(mtm);
    tab_list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    tab_list.setAlignment(NSLayoutAttribute::Leading);
    tab_list.setSpacing(TAB_LIST_SPACING);
    tab_list.setTranslatesAutoresizingMaskIntoConstraints(false);

    // SAFETY: FlippedView subclasses NSView and is usable after init.
    let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    document.addSubview(&tab_list);
    let scroll = Retained::into_super(super::space_swipe::SwipeScrollView::new(mtm));
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDocumentView(Some(&document));
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    let edges = [
        tab_list
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&document.leadingAnchor(), SIDEBAR_PADDING),
        tab_list
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&document.trailingAnchor(), -SIDEBAR_PADDING),
    ];
    for edge in &edges {
        edge.setActive(true);
    }
    TabListViews {
        scroll,
        document,
        tab_list,
        edges,
    }
}

impl WindowController {
    pub(crate) fn make_sidebar(&self) -> (Retained<NSVisualEffectView>, Retained<NSStackView>) {
        let mtm = self.mtm();
        // Same blur as the toolbar so they read as one surface.
        let sidebar = ui::chrome_backdrop(mtm);
        sidebar.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        // Keep overflowing text from drawing over the page during the narrowing animation.
        sidebar.setClipsToBounds(true);

        let TabListViews {
            scroll,
            document,
            tab_list,
            edges,
        } = make_tab_list(mtm);
        // The Swift list takes the stack's place, between the same edges.
        let content: Retained<NSView> = if let Some(view) = self.make_swift_sidebar() {
            tab_list.removeFromSuperview();
            document.addSubview(&view);
            let edges = [
                view.leadingAnchor()
                    .constraintEqualToAnchor_constant(&document.leadingAnchor(), SIDEBAR_PADDING),
                view.trailingAnchor()
                    .constraintEqualToAnchor_constant(&document.trailingAnchor(), -SIDEBAR_PADDING),
            ];
            for edge in &edges {
                edge.setActive(true);
            }
            let _ = self.ivars().tab_list_edges.set(edges);
            view
        } else {
            let _ = self.ivars().tab_list_edges.set(edges);
            Retained::into_super(tab_list.clone())
        };
        // The document may end above the bottom of the list; the scroll view covers the rest.
        let empty_menu = self.tab_list_context_menu();
        // SAFETY: The views retain the menu; item targets reference the controller weakly.
        unsafe {
            document.setMenu(Some(&empty_menu));
            scroll.setMenu(Some(&empty_menu));
        };
        let _ = self.ivars().tab_list_document.set(document.clone());
        let _ = self
            .ivars()
            .tab_list_scroll_observer
            .set(self.observe_tab_list_scroll(&scroll.contentView()));
        sidebar.addSubview(&scroll);

        let widgets = self.make_sidebar_widgets(&sidebar, SIDEBAR_PADDING);
        let strip = self
            .add_swift_space_strip(&sidebar, &widgets, SPACE_STRIP_GAP)
            .unwrap_or_else(|| self.add_space_strip(&sidebar, &widgets, SPACE_STRIP_GAP));
        // Private windows have no space headers to add tabs from, so they keep a New Tab row.
        let list_top = if self.is_private() {
            let new_tab = self.add_new_tab_row(&sidebar);
            (new_tab.bottomAnchor(), NEW_TAB_ROW_GAP)
        } else {
            (sidebar.topAnchor(), SIDEBAR_PADDING)
        };
        let clip = scroll.contentView();
        let constraints = [
            scroll
                .topAnchor()
                .constraintEqualToAnchor_constant(&list_top.0, list_top.1),
            scroll
                .leadingAnchor()
                .constraintEqualToAnchor(&sidebar.leadingAnchor()),
            scroll
                .trailingAnchor()
                .constraintEqualToAnchor(&sidebar.trailingAnchor()),
            scroll
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&strip.topAnchor(), -SPACE_STRIP_GAP),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .widthAnchor()
                .constraintEqualToAnchor(&clip.widthAnchor()),
            content
                .topAnchor()
                .constraintEqualToAnchor(&document.topAnchor()),
            document
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&content.bottomAnchor(), SIDEBAR_PADDING),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        (sidebar, tab_list)
    }

    /// The New Tab row at the top of a private window's sidebar.
    fn add_new_tab_row(&self, sidebar: &NSView) -> Retained<NSView> {
        if let Some(view) = self.add_swift_private_new_tab_row(sidebar) {
            return view;
        }
        let row = self.make_new_tab_row(None);
        sidebar.addSubview(&row.view);
        for constraint in [
            row.view
                .topAnchor()
                .constraintEqualToAnchor_constant(&sidebar.topAnchor(), SIDEBAR_PADDING),
            row.view
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), SIDEBAR_PADDING),
            row.view
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -SIDEBAR_PADDING),
        ] {
            constraint.setActive(true);
        }
        let view = Retained::into_super(Retained::into_super(row.view.clone()));
        let _ = self.ivars().private_new_tab_row.set(row);
        view
    }

    pub(crate) fn make_tab_row(&self, tab_list: &NSStackView) -> TabRow {
        let mtm = self.mtm();
        // SAFETY: TabRowView subclasses NSBox and is usable after init.
        let background: Retained<TabRowView> = unsafe { msg_send![TabRowView::alloc(mtm), init] };
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(radius::ROW);
        background.setContentViewMargins(NSSize::new(0.0, 0.0));
        background.setTranslatesAutoresizingMaskIntoConstraints(false);

        let icon = NSImageView::imageViewWithImage(&default_favicon(), mtm);
        icon.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        icon.setTranslatesAutoresizingMaskIntoConstraints(false);

        let title = FadingTitle::new(mtm);
        title.setFont(Some(&row_title_font()));
        title.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        title.setTranslatesAutoresizingMaskIntoConstraints(false);

        let close = self.make_tab_close_button();

        let audio = self.make_tab_audio_button();

        // VoiceOver treats the whole row as one tab button named by the title (set in refresh_tab_list),
        // so it stays usable in compact mode; the favicon and title are not exposed separately.
        background.setAccessibilityElement(true);
        // SAFETY: Reads immutable AppKit constants.
        let (role, subrole) = unsafe {
            (
                NSAccessibilityRadioButtonRole,
                NSAccessibilityTabButtonSubrole,
            )
        };
        background.setAccessibilityRole(Some(role));
        background.setAccessibilitySubrole(Some(subrole));
        icon.setAccessibilityElement(false);
        title.setAccessibilityElement(false);

        let content = background.contentView().expect("NSBox has a content view");
        content.addSubview(&icon);
        content.addSubview(&title);
        content.addSubview(&audio);
        content.addSubview(&close);
        tab_list.addArrangedSubview(&background);
        let common = [
            background
                .heightAnchor()
                .constraintEqualToConstant(TAB_ROW_HEIGHT),
            background
                .widthAnchor()
                .constraintEqualToAnchor(&tab_list.widthAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.heightAnchor().constraintEqualToConstant(FAVICON_SIZE),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            title
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            close
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
            audio
                .centerYAnchor()
                .constraintEqualToAnchor(&content.centerYAnchor()),
        ];
        for constraint in common {
            constraint.setActive(true);
        }
        let indent = layout_tab_row_horizontally(&content, &icon, &title, &audio, &close);
        let (compact_close, compact_close_button) = self.make_compact_close(&content, &icon);
        let busy = super::tab_activity::make_busy_dot(&content, &close);
        // SAFETY: The row owns the tracking area, so it never outlives its owner (the row); no userInfo.
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&background),
                None,
            )
        };
        background.addTrackingArea(&tracking);
        // Keeps the visible rect, and with it the tracked area, inside the row.
        background.setClipsToBounds(true);
        TabRow {
            background,
            icon,
            title,
            audio,
            close,
            compact_close,
            compact_close_button,
            busy,
            indent,
        }
    }

    fn make_tab_close_button(&self) -> Retained<IconButton> {
        let label = tr!("sidebar-close-tab");
        let close = IconButton::new(self.mtm(), &label, self, sel!(closeTabRow:));
        close.setImage(row_symbol("xmark", &label).as_deref());
        close.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                TAB_CLOSE_SYMBOL_SIZE,
                // SAFETY: Reads an immutable AppKit constant.
                unsafe { objc2_app_kit::NSFontWeightRegular },
            ),
        ));
        for side in [close.widthAnchor(), close.heightAnchor()] {
            side.constraintEqualToConstant(icon_button::SIZE)
                .setActive(true);
        }
        close
    }

    fn make_tab_audio_button(&self) -> Retained<IconButton> {
        let label = tr!("sidebar-media-mute");
        let audio = IconButton::new(self.mtm(), &label, self, sel!(toggleTabMute:));
        audio.setImage(row_symbol("speaker.wave.2.fill", &label).as_deref());
        audio.setHidden(true);
        for side in [audio.widthAnchor(), audio.heightAnchor()] {
            side.constraintEqualToConstant(icon_button::SIZE)
                .setActive(true);
        }
        audio
    }

    fn make_compact_close(
        &self,
        content: &NSView,
        icon: &NSView,
    ) -> (Retained<NSBox>, Retained<IconButton>) {
        let mtm = self.mtm();
        let badge = NSBox::new(mtm);
        badge.setBoxType(NSBoxType::Custom);
        badge.setTitlePosition(NSTitlePosition::NoTitle);
        badge.setBorderWidth(0.5);
        badge.setBorderColor(&fill::border());
        badge.setFillColor(&color::window());
        badge.setCornerRadius(COMPACT_CLOSE_SIZE / 2.0);
        badge.setContentViewMargins(NSSize::new(0.0, 0.0));
        badge.setTranslatesAutoresizingMaskIntoConstraints(false);
        badge.setHidden(true);
        let label = tr!("sidebar-close-tab");
        let button = IconButton::new_empty(mtm, self, sel!(closeTabRow:));
        button.setImage(ui::symbol_image("xmark", &label).as_deref());
        let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
            COMPACT_CLOSE_SYMBOL_SIZE,
            // SAFETY: Reads an immutable AppKit constant.
            unsafe { objc2_app_kit::NSFontWeightBold },
        );
        button.setSymbolConfiguration(Some(&configuration));
        button.setContentTintColor(Some(&color::text()));
        button.setToolTip(Some(&NSString::from_str(&label)));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        let inner = badge.contentView().expect("NSBox has a content view");
        inner.addSubview(&button);
        content.addSubview(&badge);
        for constraint in [
            badge
                .widthAnchor()
                .constraintEqualToConstant(COMPACT_CLOSE_SIZE),
            badge
                .heightAnchor()
                .constraintEqualToConstant(COMPACT_CLOSE_SIZE),
            badge
                .centerXAnchor()
                .constraintEqualToAnchor(&icon.leadingAnchor()),
            badge
                .centerYAnchor()
                .constraintEqualToAnchor(&icon.topAnchor()),
            button
                .leadingAnchor()
                .constraintEqualToAnchor(&inner.leadingAnchor()),
            button
                .trailingAnchor()
                .constraintEqualToAnchor(&inner.trailingAnchor()),
            button
                .topAnchor()
                .constraintEqualToAnchor(&inner.topAnchor()),
            button
                .bottomAnchor()
                .constraintEqualToAnchor(&inner.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        (badge, button)
    }

    /// Each shown row with what its close button depends on, copied so views can be set after
    /// the borrows end.
    pub(super) fn row_closes(&self) -> Vec<(RowClose, TabRow)> {
        let rows = self.ivars().tab_rows.borrow();
        let tabs = self.ivars().tabs.borrow();
        tabs.iter()
            .zip(rows.iter())
            .map(|(tab, row)| (RowClose::of(tab), row.clone()))
            .collect()
    }

    pub(crate) fn set_tab_row_hovered(&self, row: &TabRowView, hovered: bool) {
        let rows = self.row_closes();
        let Some((tab, row)) = rows
            .iter()
            .find(|(_, r)| std::ptr::eq(&raw const *r.background, row))
        else {
            return;
        };
        let current = &self.ivars().hovered_tab;
        let previous = current.get();
        if hovered {
            current.set(Some(tab.id));
        } else if previous == Some(tab.id) {
            current.set(None);
        }
        self.refresh_row_close(*tab, row);
        // Rows that moved under or away from the pointer get no enter or exit events, so the
        // previously hovered row may still show its close button.
        if let Some(previous) = previous.filter(|&p| p != tab.id && current.get() != Some(p))
            && let Some((tab, row)) = rows.iter().find(|(t, _)| t.id == previous)
        {
            self.refresh_row_close(*tab, row);
        }
    }

    /// Marks the row under the pointer as hovered; rows that slid under it (after a tab above
    /// closed) get no mouse-entered event.
    pub(crate) fn refresh_hovered_tab_row(&self) {
        self.layout_window();
        self.hover_tab_row_under_pointer();
    }

    fn layout_window(&self) {
        if let Some(root) = self.ivars().window.get().and_then(|w| w.contentView()) {
            root.layoutSubtreeIfNeeded();
        }
    }

    /// Without laying out first, so it is safe while the list scrolls.
    pub(crate) fn hover_tab_row_under_pointer(&self) {
        let rows = self.row_closes();
        let under = rows.iter().find_map(|(tab, row)| {
            crate::ui::hover::pointer_over(&row.background).then_some(tab.id)
        });
        let previous = self.ivars().hovered_tab.replace(under);
        if previous == under {
            return;
        }
        for (tab, row) in &rows {
            if Some(tab.id) == previous || Some(tab.id) == under {
                self.refresh_row_close(*tab, row);
            }
        }
    }

    /// Close button only on hover (pinned tabs always show their pin); busy tabs show the busy dot
    /// when not hovered; compact mode uses the badge over the favicon.
    pub(crate) fn refresh_row_close(&self, tab: RowClose, row: &TabRow) {
        let hovered = self.ivars().hovered_tab.get() == Some(tab.id);
        let compact = self.ivars().sidebar_compact.get();
        let busy = !hovered && tab.busy;
        row.close.setHidden(!(hovered || (tab.pinned && !busy)));
        super::tab_activity::show_dot(
            &row.busy,
            if busy {
                super::tab_activity::Dot::Busy
            } else {
                super::tab_activity::Dot::Hidden
            },
        );
        row.compact_close
            .setHidden(!(compact && hovered && !tab.pinned));
        row.close.sync_hover();
        row.audio.sync_hover();
        let inset = if !row.audio.isHidden() {
            TITLE_CLEAR_INSET_WITH_AUDIO
        } else if !row.close.isHidden() || busy {
            TITLE_CLEAR_INSET
        } else {
            0.0
        };
        row.title.set_clear_inset(inset);
        let active = self.active_tab() == Some(tab.id);
        let fill = if active {
            crate::ui::row::selected_fill(hovered)
        } else {
            crate::ui::row::fill(hovered)
        };
        row.background.setFillColor(&fill);
        row.compact_close_button.sync_hover();
    }

    pub(crate) fn refresh_tab_list(&self) {
        self.refresh_palette_space();
        if self.sidebar_in_swift() {
            self.layout_content();
            self.refresh_swift_sidebar();
            self.refresh_swift_private_new_tab_row();
            self.refresh_space_strip();
            self.refresh_split_address();
            self.refresh_hidden_tabs_button();
            return;
        }
        let Some(tab_list) = self.ivars().tab_list.get() else {
            return;
        };
        self.layout_content();
        let shown = self.shown_tab_count();
        let mut rows = self.ivars().tab_rows.borrow_mut();
        while rows.len() < shown {
            let row = self.make_tab_row(tab_list);
            rows.push(row);
        }
        for row in rows.drain(shown..) {
            tab_list.removeArrangedSubview(&row.background);
            row.background.removeFromSuperview();
        }
        let compact = self.ivars().sidebar_compact.get();
        let text_alpha = if compact { 0.0 } else { 1.0 };
        if let Some(new_tab) = self.ivars().private_new_tab_row.get() {
            new_tab.set_text_alpha(text_alpha);
        }
        drop(rows);
        self.arrange_tab_list(tab_list);
        self.set_space_header_text_alpha(text_alpha);
        let snapshot = self.sidebar_snapshot();
        let rows: Vec<TabRow> = self.ivars().tab_rows.borrow().clone();
        for ((_, content), row) in snapshot.rows.iter().zip(rows.iter()) {
            self.apply_tab_row(content, row, text_alpha);
        }
        self.show_sidebar_snapshot(snapshot);
        self.refresh_space_strip();
        self.refresh_split_address();
        self.refresh_hidden_tabs_button();
        self.layout_window();
        self.refresh_sidebar_hover();
    }

    /// The tab list's snapshot, read from the window's state; the views are set afterward.
    pub(super) fn sidebar_snapshot(&self) -> SidebarSnapshot {
        let active = self.active_tab();
        let compact = self.ivars().sidebar_compact.get();
        let splits = self.split_sides();
        let rows = self.sidebar_rows(false);
        let tabs = self.ivars().tabs.borrow();
        let group_names = rows
            .iter()
            .filter_map(|row| match row {
                noctis_core::sidebar_rows::Row::Group { host, members, .. } => {
                    let titles: Vec<String> = members
                        .iter()
                        .filter_map(|id| tabs.find(*id))
                        .map(super::site_stacks::tab_title)
                        .collect();
                    Some(super::site_stacks::stack_name(&titles, host))
                }
                _ => None,
            })
            .collect();
        let read: Vec<_> = tabs
            .iter()
            .map(|tab| {
                let label = row_label(tab);
                // Tabs inside a site stack omit the stack's name from their label.
                let label = self.stacked_label(tab.id, label);
                let stacked = self.site_stack_name(tab.id).is_some();
                let indent = if stacked && !compact {
                    TAB_ICON_LEADING + super::tab_groups::FOLDER_INDENT
                } else {
                    row_indent(&tabs, tab, &splits, compact)
                };
                let content = TabRowContent {
                    close: RowClose::of(tab),
                    label,
                    active: active == Some(tab.id),
                    favicon: tab.favicon.clone(),
                    indent,
                    muted: false,
                    playing: false,
                };
                (content, tab.web_view.clone(), tab.pending.is_none())
            })
            .collect();
        drop(tabs);
        let rows_content = read
            .into_iter()
            .map(|(mut content, web_view, loaded)| {
                content.muted = is_muted(&web_view);
                content.playing = loaded && is_playing_audio(&web_view);
                (content.close.id, content)
            })
            .collect();
        SidebarSnapshot {
            seq: self.ivars().snapshots.next(),
            structure: SidebarStructure {
                rows,
                group_names,
                compact,
                splits,
            },
            rows: rows_content,
        }
    }

    /// Sets the rows whose content changed since the tab list was last drawn, or redraws the
    /// whole list if its rows or their order may have changed.
    pub(crate) fn refresh_tab_rows(&self) {
        let snapshot = self.sidebar_snapshot();
        let change = self
            .ivars()
            .sidebar_shown
            .borrow()
            .as_ref()
            .map(|shown| shown.change(snapshot.seq, &snapshot.structure, &snapshot.rows));
        if self.sidebar_in_swift() {
            self.refresh_swift_tab_rows(snapshot, change);
            return;
        }
        let changed = match change {
            Some(Change::Stale) => return,
            Some(Change::Items(changed)) => changed,
            Some(Change::Structure) | None => {
                self.refresh_tab_list();
                return;
            }
        };
        let rows: Vec<TabRow> = self.ivars().tab_rows.borrow().clone();
        let text_alpha = if snapshot.structure.compact { 0.0 } else { 1.0 };
        for (index, (id, content)) in snapshot.rows.iter().enumerate() {
            if changed.contains(id)
                && let Some(row) = rows.get(index)
            {
                self.apply_tab_row(content, row, text_alpha);
            }
        }
        self.show_sidebar_snapshot(snapshot);
    }

    pub(super) fn show_sidebar_snapshot(&self, snapshot: SidebarSnapshot) {
        *self.ivars().sidebar_shown.borrow_mut() = Some(SidebarShown::new(
            snapshot.seq,
            snapshot.structure,
            snapshot.rows,
        ));
    }

    fn apply_tab_row(&self, content: &TabRowContent, row: &TabRow, text_alpha: f64) {
        let id = content.close.id;
        let label = NSString::from_str(&content.label);
        row.title.setStringValue(&label);
        row.background.setToolTip(Some(&label));
        row.background.setAccessibilityLabel(Some(&label));
        row.background.setAccessibilitySelected(content.active);
        let selected = NSNumber::new_bool(content.active);
        // SAFETY: A radio-button-role element's accessibility value is an NSNumber (1 when selected).
        unsafe { row.background.setAccessibilityValue(Some(&selected)) };
        row.close.setTag(id.tag());
        row.compact_close_button.setTag(id.tag());
        match &content.favicon {
            Some(image) => row.icon.setImage(Some(image)),
            None => row.icon.setImage(Some(&default_favicon())),
        }
        row.title.setAlphaValue(text_alpha);
        row.close.setAlphaValue(text_alpha);
        row.indent.setConstant(content.indent);
        let (muted, playing) = (content.muted, content.playing);
        row.audio.setHidden(!(muted || playing));
        row.audio.setAlphaValue(text_alpha);
        row.audio.setTag(id.tag());
        let (symbol, label) = if muted {
            ("speaker.slash.fill", tr!("sidebar-media-unmute"))
        } else {
            ("speaker.wave.2.fill", tr!("sidebar-media-mute"))
        };
        row.audio.setImage(row_symbol(symbol, &label).as_deref());
        row.audio.setToolTip(Some(&NSString::from_str(&label)));
        // Pinned tabs show a pin (click to unpin) in place of the close button.
        if content.close.pinned {
            let label = tr!("sidebar-unpin-tab");
            row.close
                .setImage(row_symbol("pin.fill", &label).as_deref());
            row.close.setToolTip(Some(&NSString::from_str(&label)));
            row.close.set_target_action(self, sel!(unpinTabRow:));
        } else {
            let label = tr!("sidebar-close-tab");
            row.close.setImage(row_symbol("xmark", &label).as_deref());
            row.close.setToolTip(Some(&NSString::from_str(&label)));
            row.close.set_target_action(self, sel!(closeTabRow:));
        }
        self.refresh_row_close(content.close, row);
    }

    /// Mutes or unmutes tab `id`.
    pub(crate) fn toggle_mute(&self, id: TabId) {
        let web_view = self
            .ivars()
            .tabs
            .borrow()
            .find(id)
            .map(|t| t.web_view.clone());
        if let Some(web_view) = web_view {
            crate::webkit::set_muted(&web_view, !is_muted(&web_view));
            self.refresh_tab_list();
        }
    }

    fn tab_of_row(&self, row: &TabRowView) -> Option<TabId> {
        let rows = self.ivars().tab_rows.borrow();
        let index = rows
            .iter()
            .position(|r| is_same_object(&*r.background, row))?;
        self.ivars().tabs.borrow().get(index).map(|t| t.id)
    }

    pub(crate) fn activate_tab_row(&self, row: &TabRowView) -> bool {
        let index = self
            .ivars()
            .tab_rows
            .borrow()
            .iter()
            .position(|r| is_same_object(&*r.background, row));
        if let Some(index) = index {
            self.activate_tab_at(index);
        }
        index.is_some()
    }
}

define_class!(
    /// Right edge of the sidebar; drag to resize (too narrow switches to favicon-only).
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoctisSidebarDivider"]
    pub(crate) struct SidebarDivider;

    impl SidebarDivider {
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::columnResizeCursor());
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_sidebar(x);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_sidebar(x);
                app.save_sidebar_width();
            }
        }
    }
);

impl SidebarDivider {
    fn drag_target(&self, event: &NSEvent) -> Option<(Retained<WindowController>, f64)> {
        let root = self.window()?.contentView()?;
        let point = root.convertPoint_fromView(event.locationInWindow(), None);
        Some((controller_for_view(self)?, point.x))
    }
}

pub(crate) fn make_sidebar_divider(mtm: MainThreadMarker) -> Retained<NSView> {
    // SAFETY: SidebarDivider subclasses NSView and is usable after init.
    let divider: Retained<SidebarDivider> = unsafe { msg_send![SidebarDivider::alloc(mtm), init] };
    divider.setAccessibilityElement(true);
    // SAFETY: Reads an AppKit-defined constant.
    divider.setAccessibilityRole(Some(unsafe { NSAccessibilitySplitterRole }));
    divider.setAccessibilityLabel(Some(&NSString::from_str(&tr!("sidebar-width"))));
    Retained::into_super(divider)
}

impl WindowController {
    /// Follows the cursor `x` while dragging. Below `SIDEBAR_COMPACT_THRESHOLD` switches to
    /// favicon-only, animating the transition.
    pub(crate) fn resize_sidebar(&self, x: f64) {
        self.stop_list_motion();
        self.end_space_slide();
        let ivars = self.ivars();
        let compact = x < SIDEBAR_COMPACT_THRESHOLD;
        if !compact {
            ivars
                .sidebar_width
                .set(x.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH));
        }
        if compact == ivars.sidebar_compact.get() {
            self.layout_content();
            self.refresh_space_strip();
        } else {
            ivars.sidebar_compact.set(compact);
            self.animate_sidebar();
        }
    }

    /// Persists the width for new windows.
    pub(crate) fn save_sidebar_width(&self) {
        let ivars = self.ivars();
        let width = if ivars.sidebar_compact.get() {
            SIDEBAR_COMPACT_WIDTH
        } else {
            ivars.sidebar_width.get()
        };
        crate::defaults::store().setDouble_forKey(
            width,
            &NSString::from_str(crate::window::settings::DEFAULTS_SIDEBAR_WIDTH),
        );
    }
}

/// Favicon leading inset. Tabs in folders are indented; both Split View tabs follow the left tab's
/// folder. No indentation in compact mode.
/// What a row's close button, pin and busy dot depend on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct RowClose {
    pub(crate) id: TabId,
    pub(crate) pinned: bool,
    /// Agent-operated or its chat is working.
    pub(crate) busy: bool,
}

impl RowClose {
    pub(crate) fn of(tab: &super::Tab) -> Self {
        Self {
            id: tab.id,
            pinned: tab.pinned,
            busy: super::tab_activity::tab_busy(tab),
        }
    }
}

/// What one tab row shows.
pub(super) struct TabRowContent {
    pub(super) close: RowClose,
    pub(super) label: String,
    pub(super) active: bool,
    pub(super) favicon: Option<Retained<NSImage>>,
    pub(super) indent: f64,
    pub(super) muted: bool,
    pub(super) playing: bool,
}

impl PartialEq for TabRowContent {
    fn eq(&self, other: &Self) -> bool {
        let same_favicon = match (&self.favicon, &other.favicon) {
            (Some(a), Some(b)) => is_same_object(&**a, &**b),
            (None, None) => true,
            _ => false,
        };
        self.close == other.close
            && self.label == other.label
            && self.active == other.active
            && same_favicon
            && self.indent.to_bits() == other.indent.to_bits()
            && self.muted == other.muted
            && self.playing == other.playing
    }
}

/// What decides the tab list's rows and their order, apart from each row's content.
#[derive(PartialEq)]
pub(super) struct SidebarStructure {
    pub(super) rows: Vec<noctis_core::sidebar_rows::Row<TabId>>,
    /// Site groups' names, which come from their tabs' titles.
    pub(super) group_names: Vec<String>,
    pub(super) compact: bool,
    pub(super) splits: Vec<(TabId, TabId)>,
}

impl SidebarStructure {
    /// 1 for the left tab of a Split View pair, 2 for the right one, 0 for others.
    pub(super) fn split_side(&self, id: TabId) -> u32 {
        self.splits
            .iter()
            .find_map(|(left, right)| match id {
                id if id == *left => Some(1),
                id if id == *right => Some(2),
                _ => None,
            })
            .unwrap_or(0)
    }
}

pub(super) type SidebarShown = super::snapshot::Shown<SidebarStructure, TabId, TabRowContent>;

/// The tab list's snapshot: its sequence number, structure and rows in tab order.
pub(super) struct SidebarSnapshot {
    pub(super) seq: u64,
    pub(super) structure: SidebarStructure,
    pub(super) rows: Vec<(TabId, TabRowContent)>,
}

fn row_indent(
    tabs: &super::tab_list::TabList,
    tab: &super::Tab,
    splits: &[(super::TabId, super::TabId)],
    compact: bool,
) -> f64 {
    if compact {
        return TAB_ICON_LEADING;
    }
    let lead = splits
        .iter()
        .find(|(_, right)| *right == tab.id)
        .and_then(|(left, _)| tabs.find(*left))
        .unwrap_or(tab);
    let folder = if lead.folder.is_some() && !lead.pinned {
        super::tab_groups::FOLDER_INDENT
    } else {
        0.0
    };
    TAB_ICON_LEADING + folder
}
