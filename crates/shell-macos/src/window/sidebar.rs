// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Vertical-tab sidebar and tab rows.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::cocoa::{TargetAction, button};
use crate::space;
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
    NSLayoutConstraintOrientation, NSMenu, NSResponder, NSScrollView, NSStackView, NSTextAlignment,
    NSTitlePosition, NSTrackingArea, NSTrackingAreaOptions, NSUserInterfaceLayoutOrientation,
    NSView, NSVisualEffectView,
};
use objc2_foundation::NSNumber;
use objc2_foundation::{
    NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSUserDefaults,
};

use crate::ui::{self, FlippedView, secondary_symbol_button, symbol_image};
use crate::webkit::{is_muted, is_playing_audio, tab_label};
use crate::window::address_bar::ADDRESS_BAR_FILL_ALPHA;

/// Active row fill alpha in dark mode; light mode uses `ADDRESS_BAR_FILL_ALPHA`.
pub(crate) const ACTIVE_ROW_DARK_FILL_ALPHA: f64 = 0.18;
/// Fill alpha of the row under the pointer, in light and dark mode.
const HOVERED_ROW_FILL_ALPHA: f64 = 0.05;
const HOVERED_ROW_DARK_FILL_ALPHA: f64 = 0.09;
/// The title runs under the row's trailing controls and fades out before them: by this much
/// before the close button (or busy dot), and before the audio button too when it shows.
const TITLE_CLEAR_INSET: f64 = 24.0;
const TITLE_CLEAR_INSET_WITH_AUDIO: f64 = 48.0;
/// Inset of the close button from the row's trailing edge; its × stays 8pt from the edge.
const CLOSE_TRAILING: f64 = 5.0;
/// Gap between the audio button and the close button.
const AUDIO_GAP: f64 = 2.0;
use crate::window::fading_title::FadingTitle;
use crate::window::row_button::{ROW_BUTTON_SIZE, RowButton};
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

pub(crate) const SIDEBAR_PADDING: f64 = 8.0;

/// Aligned with the tab rows' favicons.
pub(crate) const NEW_TAB_LEADING: f64 = SIDEBAR_PADDING + 10.0;

pub(crate) const TAB_ROW_HEIGHT: f64 = 32.0;

pub(crate) const TAB_ROW_CORNER_RADIUS: f64 = 8.0;

pub(super) const TAB_ICON_LEADING: f64 = 10.0;

pub(crate) const FAVICON_SIZE: f64 = 16.0;

/// Gap between a row's icon and its title, shared by tab rows, "New Tab" and space headers so
/// their titles line up.
pub(crate) const ROW_TITLE_GAP: f64 = 12.0;

/// Title size in tab rows and in rows styled like them ("New Tab", folder and site stack headers).
pub(crate) const ROW_TITLE_FONT_SIZE: f64 = 14.0;

/// Vertical gap between rows in the tab list.
const TAB_LIST_SPACING: f64 = 8.0;
/// Space above and below the row of space icons.
const SPACE_STRIP_GAP: f64 = 4.0;
/// Inset of the view button from the sidebar padding, matching the + of space headers.
/// Space between the row of space icons and the view button after it.
const MODE_BUTTON_GAP: f64 = 4.0;
/// Space between a private window's New Tab row and the tab list.
const NEW_TAB_ROW_GAP: f64 = 4.0;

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
pub(crate) struct TabRow {
    pub(crate) background: Retained<TabRowView>,
    pub(crate) icon: Retained<NSImageView>,
    pub(crate) title: Retained<FadingTitle>,
    pub(crate) audio: Retained<RowButton>,
    pub(crate) close: Retained<RowButton>,
    /// Compact-mode close badge shown over the favicon's top-left on hover.
    pub(crate) compact_close: Retained<NSBox>,
    compact_close_button: Retained<NSButton>,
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
    crate::ui::label_fill_color(ADDRESS_BAR_FILL_ALPHA, ACTIVE_ROW_DARK_FILL_ALPHA)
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
        let _ = self.ivars().tab_list_edges.set(edges);
        // The document may end above the bottom of the list; the scroll view covers the rest.
        let empty_menu = self.tab_list_context_menu();
        // SAFETY: The views retain the menu; item targets reference the controller weakly.
        unsafe {
            document.setMenu(Some(&empty_menu));
            scroll.setMenu(Some(&empty_menu));
        };
        let _ = self.ivars().tab_list_document.set(document.clone());
        sidebar.addSubview(&scroll);

        let widgets = self.make_sidebar_widgets(&sidebar, SIDEBAR_PADDING);
        let strip = self.add_space_strip(&sidebar, &widgets);
        // Private windows have no space headers to add tabs from, so they keep a New Tab row.
        let list_top = if self.is_private() {
            let new_tab = self.add_new_tab_row(&sidebar);
            let top = new_tab.bottomAnchor();
            let _ = self.ivars().sidebar_new_tab_title.set(new_tab);
            (top, NEW_TAB_ROW_GAP)
        } else {
            let mode = self.add_sidebar_mode_button(&sidebar, &strip);
            let _ = self.ivars().sidebar_mode_button.set(mode);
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
            tab_list
                .topAnchor()
                .constraintEqualToAnchor(&document.topAnchor()),
            document
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&tab_list.bottomAnchor(), SIDEBAR_PADDING),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        (sidebar, tab_list)
    }

    /// The New Tab row at the top of a private window's sidebar; returns its title button.
    fn add_new_tab_row(&self, sidebar: &NSView) -> Retained<NSButton> {
        let mtm = self.mtm();
        let title = tr!("sidebar-new-tab");
        let icon = secondary_symbol_button(mtm, "plus", &title, self, sel!(newTab:));
        icon.setToolTip(Some(&NSString::from_str(&title)));
        sidebar.addSubview(&icon);
        let new_tab = button(mtm, &title, self, sel!(newTab:));
        new_tab.setFont(Some(&row_title_font()));
        new_tab.setBordered(false);
        new_tab.setAlignment(NSTextAlignment::Left);
        new_tab.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        new_tab.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        new_tab.setTranslatesAutoresizingMaskIntoConstraints(false);
        sidebar.addSubview(&new_tab);
        for constraint in [
            new_tab
                .topAnchor()
                .constraintEqualToAnchor_constant(&sidebar.topAnchor(), SIDEBAR_PADDING),
            icon.leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), NEW_TAB_LEADING),
            icon.centerYAnchor()
                .constraintEqualToAnchor(&new_tab.centerYAnchor()),
            icon.widthAnchor().constraintEqualToConstant(FAVICON_SIZE),
            new_tab
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&icon.trailingAnchor(), ROW_TITLE_GAP),
            new_tab
                .trailingAnchor()
                .constraintLessThanOrEqualToAnchor_constant(
                    &sidebar.trailingAnchor(),
                    -SIDEBAR_PADDING,
                ),
            new_tab
                .heightAnchor()
                .constraintEqualToConstant(TAB_ROW_HEIGHT),
        ] {
            constraint.setActive(true);
        }
        new_tab
    }

    /// The row of space icons, above `widgets`.
    fn add_space_strip(&self, sidebar: &NSView, widgets: &NSView) -> Retained<NSScrollView> {
        let strip = self.make_space_strip();
        sidebar.addSubview(&strip);
        // Gives way to ending before the view button (`strip_beside_mode`) while that shows.
        let trailing = strip
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -SIDEBAR_PADDING);
        trailing.setPriority(750.0);
        trailing.setActive(true);
        for constraint in [
            strip
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.leadingAnchor(), SIDEBAR_PADDING),
            strip
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&widgets.topAnchor(), -SPACE_STRIP_GAP),
        ] {
            constraint.setActive(true);
        }
        strip
    }

    /// The button that lists one or all spaces, fixed after the row of space icons, which ends
    /// before it while it shows.
    fn add_sidebar_mode_button(&self, sidebar: &NSView, strip: &NSView) -> Retained<NSButton> {
        let mode = secondary_symbol_button(
            self.mtm(),
            "rectangle.stack",
            &self.sidebar_mode_label(),
            self,
            sel!(toggleSidebarMode:),
        );
        sidebar.addSubview(&mode);
        for constraint in [
            mode.centerYAnchor()
                .constraintEqualToAnchor(&strip.centerYAnchor()),
            mode.trailingAnchor()
                .constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), -SIDEBAR_PADDING),
            mode.widthAnchor()
                .constraintEqualToConstant(super::space_strip::ITEM_SIZE),
            mode.heightAnchor()
                .constraintEqualToConstant(super::space_strip::ITEM_SIZE),
        ] {
            constraint.setActive(true);
        }
        let beside_mode = strip
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&mode.leadingAnchor(), -MODE_BUTTON_GAP);
        let _ = self.ivars().strip_beside_mode.set(beside_mode);
        mode
    }

    pub(crate) fn make_tab_row(&self, tab_list: &NSStackView) -> TabRow {
        let mtm = self.mtm();
        // SAFETY: TabRowView subclasses NSBox and is usable after init.
        let background: Retained<TabRowView> = unsafe { msg_send![TabRowView::alloc(mtm), init] };
        background.setBoxType(NSBoxType::Custom);
        background.setTitlePosition(NSTitlePosition::NoTitle);
        background.setBorderWidth(0.0);
        background.setCornerRadius(TAB_ROW_CORNER_RADIUS);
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

    fn make_tab_close_button(&self) -> Retained<RowButton> {
        let label = tr!("sidebar-close-tab");
        let close = RowButton::new(self.mtm(), &label, self, sel!(closeTabRow:));
        close.setImage(row_symbol("xmark", &label).as_deref());
        close.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                TAB_CLOSE_SYMBOL_SIZE,
                // SAFETY: Reads an immutable AppKit constant.
                unsafe { objc2_app_kit::NSFontWeightRegular },
            ),
        ));
        for side in [close.widthAnchor(), close.heightAnchor()] {
            side.constraintEqualToConstant(ROW_BUTTON_SIZE)
                .setActive(true);
        }
        close
    }

    fn make_tab_audio_button(&self) -> Retained<RowButton> {
        let label = tr!("sidebar-media-mute");
        let audio = RowButton::new(self.mtm(), &label, self, sel!(toggleTabMute:));
        audio.setImage(row_symbol("speaker.wave.2.fill", &label).as_deref());
        audio.setHidden(true);
        for side in [audio.widthAnchor(), audio.heightAnchor()] {
            side.constraintEqualToConstant(ROW_BUTTON_SIZE)
                .setActive(true);
        }
        audio
    }

    fn make_compact_close(
        &self,
        content: &NSView,
        icon: &NSView,
    ) -> (Retained<NSBox>, Retained<NSButton>) {
        let mtm = self.mtm();
        let badge = NSBox::new(mtm);
        badge.setBoxType(NSBoxType::Custom);
        badge.setTitlePosition(NSTitlePosition::NoTitle);
        badge.setBorderWidth(0.5);
        badge.setBorderColor(&NSColor::separatorColor());
        badge.setFillColor(&NSColor::windowBackgroundColor());
        badge.setCornerRadius(COMPACT_CLOSE_SIZE / 2.0);
        badge.setContentViewMargins(NSSize::new(0.0, 0.0));
        badge.setTranslatesAutoresizingMaskIntoConstraints(false);
        badge.setHidden(true);
        let label = tr!("sidebar-close-tab");
        let button = ui::symbol_button(mtm, "xmark", &label, self, sel!(closeTabRow:));
        let configuration = NSImageSymbolConfiguration::configurationWithPointSize_weight(
            COMPACT_CLOSE_SYMBOL_SIZE,
            // SAFETY: Reads an immutable AppKit constant.
            unsafe { objc2_app_kit::NSFontWeightBold },
        );
        button.setSymbolConfiguration(Some(&configuration));
        button.setContentTintColor(Some(&NSColor::labelColor()));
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

    pub(crate) fn set_tab_row_hovered(&self, row: &TabRowView, hovered: bool) {
        let rows = self.ivars().tab_rows.borrow();
        let tabs = self.ivars().tabs.borrow();
        let Some((tab, row)) = tabs
            .iter()
            .zip(rows.iter())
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
        self.refresh_row_close(tab, row);
        // Rows that moved under or away from the pointer get no enter or exit events, so the
        // previously hovered row may still show its close button.
        if let Some(previous) = previous.filter(|&p| p != tab.id && current.get() != Some(p))
            && let Some((tab, row)) = tabs.iter().zip(rows.iter()).find(|(t, _)| t.id == previous)
        {
            self.refresh_row_close(tab, row);
        }
    }

    /// Marks the row under the pointer as hovered; rows that slid under it (after a tab above
    /// closed) get no mouse-entered event.
    pub(crate) fn refresh_hovered_tab_row(&self) {
        let Some(window) = self.ivars().window.get() else {
            return;
        };
        if let Some(root) = window.contentView() {
            root.layoutSubtreeIfNeeded();
        }
        let point = window.mouseLocationOutsideOfEventStream();
        let rows = self.ivars().tab_rows.borrow();
        let tabs = self.ivars().tabs.borrow();
        let under = tabs.iter().zip(rows.iter()).find_map(|(tab, row)| {
            let view = &row.background;
            let local = view.convertPoint_fromView(point, None);
            let bounds = view.bounds();
            let inside = !view.isHiddenOrHasHiddenAncestor()
                && local.x >= 0.0
                && local.y >= 0.0
                && local.x < bounds.size.width
                && local.y < bounds.size.height;
            inside.then_some(tab.id)
        });
        let previous = self.ivars().hovered_tab.replace(under);
        if previous == under {
            return;
        }
        for (tab, row) in tabs.iter().zip(rows.iter()) {
            if Some(tab.id) == previous || Some(tab.id) == under {
                self.refresh_row_close(tab, row);
            }
        }
    }

    /// Close button only on hover (pinned tabs always show their pin); busy tabs show the busy dot
    /// when not hovered; compact mode uses the badge over the favicon.
    pub(crate) fn refresh_row_close(&self, tab: &super::Tab, row: &TabRow) {
        let hovered = self.ivars().hovered_tab.get() == Some(tab.id);
        let compact = self.ivars().sidebar_compact.get();
        let busy = !hovered && super::tab_activity::tab_busy(tab);
        let attention = !hovered
            && super::settings::terminal_enabled()
            && tab.terminal.as_ref().is_some_and(|v| v.needs_attention());
        let dotted = busy || attention;
        row.close.setHidden(!(hovered || (tab.pinned && !dotted)));
        super::tab_activity::show_dot(
            &row.busy,
            match (busy, attention) {
                (true, _) => super::tab_activity::Dot::Busy,
                (false, true) => super::tab_activity::Dot::Attention,
                (false, false) => super::tab_activity::Dot::Hidden,
            },
        );
        row.compact_close
            .setHidden(!(compact && hovered && !tab.pinned));
        row.close.sync_hover();
        row.audio.sync_hover();
        let inset = if !row.audio.isHidden() {
            TITLE_CLEAR_INSET_WITH_AUDIO
        } else if !row.close.isHidden() || dotted {
            TITLE_CLEAR_INSET
        } else {
            0.0
        };
        row.title.set_clear_inset(inset);
        let fill = if self.active_tab() == Some(tab.id) {
            active_row_fill()
        } else if hovered {
            crate::ui::label_fill_color(HOVERED_ROW_FILL_ALPHA, HOVERED_ROW_DARK_FILL_ALPHA)
        } else {
            NSColor::clearColor()
        };
        row.background.setFillColor(&fill);
    }

    pub(crate) fn refresh_tab_list(&self) {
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
        let active = self.active_tab();
        let compact = self.ivars().sidebar_compact.get();
        let text_alpha = if compact { 0.0 } else { 1.0 };
        if let Some(new_tab) = self.ivars().sidebar_new_tab_title.get() {
            new_tab.setAlphaValue(text_alpha);
        }
        self.refresh_sidebar_mode_button(compact);
        drop(rows);
        self.arrange_tab_list(tab_list);
        self.set_space_header_text_alpha(text_alpha);
        let tabs = self.ivars().tabs.borrow();
        let rows = self.ivars().tab_rows.borrow();
        let split = self.ivars().split.get();
        for (tab, row) in tabs.iter().zip(rows.iter()) {
            let label = match &tab.pending {
                Some(pending) if !pending.title.is_empty() => pending.title.clone(),
                Some(pending) => pending.url.clone(),
                None => tab_label(&tab.web_view),
            };
            // Tabs inside a site stack omit the stack's name from their label.
            let label = self.stacked_label(tab.id, label);
            let stacked = self.site_stack_name(tab.id).is_some();
            let label = NSString::from_str(&label);
            let is_active = active == Some(tab.id);
            row.title.setStringValue(&label);
            row.background.setToolTip(Some(&label));
            row.background.setAccessibilityLabel(Some(&label));
            row.background.setAccessibilitySelected(is_active);
            let selected = NSNumber::new_bool(is_active);
            // SAFETY: A radio-button-role element's accessibility value is an NSNumber (1 when selected).
            unsafe { row.background.setAccessibilityValue(Some(&selected)) };
            row.close.setTag(tab.id.tag());
            row.compact_close_button.setTag(tab.id.tag());
            match &tab.favicon {
                Some(image) => row.icon.setImage(Some(image)),
                None => row.icon.setImage(Some(&default_favicon())),
            }
            row.title.setAlphaValue(text_alpha);
            row.close.setAlphaValue(text_alpha);
            row.indent.setConstant(if stacked && !compact {
                TAB_ICON_LEADING + super::tab_groups::FOLDER_INDENT
            } else {
                row_indent(&tabs, tab, split, compact)
            });
            let muted = is_muted(&tab.web_view);
            let playing = tab.pending.is_none() && is_playing_audio(&tab.web_view);
            row.audio.setHidden(!(muted || playing));
            row.audio.setAlphaValue(text_alpha);
            row.audio.setTag(tab.id.tag());
            let (symbol, label) = if muted {
                ("speaker.slash.fill", tr!("sidebar-media-unmute"))
            } else {
                ("speaker.wave.2.fill", tr!("sidebar-media-mute"))
            };
            row.audio.setImage(row_symbol(symbol, &label).as_deref());
            row.audio.setToolTip(Some(&NSString::from_str(&label)));
            // Pinned tabs show a pin (click to unpin) in place of the close button.
            if tab.pinned {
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
            self.refresh_row_close(tab, row);
        }
        drop(rows);
        drop(tabs);
        self.refresh_space_strip();
        self.refresh_split_address();
        self.refresh_hidden_tabs_button();
    }

    /// Shown in normal windows when the current profile has more than one space.
    fn refresh_sidebar_mode_button(&self, compact: bool) {
        let Some(button) = self.ivars().sidebar_mode_button.get() else {
            return;
        };
        let available = self
            .current_space()
            .is_some_and(|current| space::can_show_all(&current));
        let hidden = compact || !available;
        button.setHidden(hidden);
        if let Some(beside) = self.ivars().strip_beside_mode.get() {
            beside.setActive(!hidden);
        }
        let all = self.shows_all_spaces();
        let label = self.sidebar_mode_label();
        let symbol = if all {
            "rectangle.stack.fill"
        } else {
            "rectangle.stack"
        };
        button.setImage(ui::symbol_image(symbol, &label).as_deref());
        button.setToolTip(Some(&NSString::from_str(&label)));
        let tint = if all {
            NSColor::controlAccentColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        button.setContentTintColor(Some(&tint));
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
        NSUserDefaults::standardUserDefaults().setDouble_forKey(
            width,
            &NSString::from_str(crate::window::settings::DEFAULTS_SIDEBAR_WIDTH),
        );
    }
}

/// Favicon leading inset. Tabs in folders are indented; both Split View tabs follow the left tab's
/// folder. No indentation in compact mode.
fn row_indent(
    tabs: &super::tab_list::TabList,
    tab: &super::Tab,
    split: Option<(super::TabId, super::TabId)>,
    compact: bool,
) -> f64 {
    if compact {
        return TAB_ICON_LEADING;
    }
    let split_right = split.is_some_and(|(_, right)| right == tab.id);
    let lead = split
        .filter(|_| split_right)
        .and_then(|(left, _)| tabs.find(left))
        .unwrap_or(tab);
    let folder = if lead.folder.is_some() && !lead.pinned {
        super::tab_groups::FOLDER_INDENT
    } else {
        0.0
    };
    TAB_ICON_LEADING + folder
}
