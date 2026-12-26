// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The vertical-tab sidebar and what its rows show.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::ui::is_same_object;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSAccessibilitySplitterRole, NSCursor};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSEvent, NSImage, NSResponder, NSScrollView, NSView,
    NSVisualEffectView,
};
use objc2_foundation::{NSObject, NSString};

use crate::ui::tokens::spacing;
use crate::ui::{self, FlippedView, symbol_image};
use crate::webkit::{is_muted, is_playing_audio, tab_label};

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

/// Space above and below the row of space dots.
const SPACE_STRIP_GAP: f64 = spacing::SMALL;
const SPACE_STRIP_BOTTOM: f64 = SIDEBAR_PADDING + SPACE_STRIP_GAP;
/// Space between a private window's New Tab row and the tab list.
const NEW_TAB_ROW_GAP: f64 = spacing::SMALL;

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

/// The scroll view for the tab list, and its document.
fn make_tab_list(mtm: MainThreadMarker) -> (Retained<NSScrollView>, Retained<FlippedView>) {
    // SAFETY: FlippedView subclasses NSView and is usable after init.
    let document: Retained<FlippedView> = unsafe { msg_send![FlippedView::alloc(mtm), init] };
    document.setTranslatesAutoresizingMaskIntoConstraints(false);
    let scroll = Retained::into_super(super::space_swipe::SwipeScrollView::new(mtm));
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDocumentView(Some(&document));
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    (scroll, document)
}

impl WindowController {
    pub(crate) fn make_sidebar(&self) -> Retained<NSVisualEffectView> {
        let mtm = self.mtm();
        // Same blur as the toolbar so they read as one surface.
        let sidebar = ui::chrome_backdrop(mtm);
        sidebar.setAutoresizingMask(NSAutoresizingMaskOptions::ViewHeightSizable);
        // Keep overflowing text from drawing over the page during the narrowing animation.
        sidebar.setClipsToBounds(true);

        let (scroll, document) = make_tab_list(mtm);
        if let Some(view) = self.make_swift_sidebar() {
            document.addSubview(&view);
            for edge in [
                view.topAnchor()
                    .constraintEqualToAnchor(&document.topAnchor()),
                view.leadingAnchor()
                    .constraintEqualToAnchor_constant(&document.leadingAnchor(), SIDEBAR_PADDING),
                view.trailingAnchor()
                    .constraintEqualToAnchor_constant(&document.trailingAnchor(), -SIDEBAR_PADDING),
                document
                    .bottomAnchor()
                    .constraintEqualToAnchor_constant(&view.bottomAnchor(), SIDEBAR_PADDING),
            ] {
                edge.setActive(true);
            }
        }
        // The document may end above the bottom of the list; the scroll view covers the rest.
        let empty_menu = self.tab_list_context_menu();
        // SAFETY: The views retain the menu; item targets reference the controller weakly.
        unsafe {
            document.setMenu(Some(&empty_menu));
            scroll.setMenu(Some(&empty_menu));
        };
        let _ = self.ivars().tab_list_document.set(document.clone());
        sidebar.addSubview(&scroll);

        let list_bottom = self
            .add_swift_space_strip(&sidebar, SPACE_STRIP_BOTTOM)
            .map_or_else(
                || (sidebar.bottomAnchor(), SPACE_STRIP_BOTTOM),
                |strip| (strip.topAnchor(), SPACE_STRIP_GAP),
            );
        // Private windows have no space headers to add tabs from, so they keep a New Tab row.
        let new_tab = self
            .is_private()
            .then(|| self.add_swift_private_new_tab_row(&sidebar))
            .flatten();
        let list_top = new_tab.map_or_else(
            || (sidebar.topAnchor(), SIDEBAR_PADDING),
            |row| (row.bottomAnchor(), NEW_TAB_ROW_GAP),
        );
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
                .constraintEqualToAnchor_constant(&list_bottom.0, -list_bottom.1),
            document
                .topAnchor()
                .constraintEqualToAnchor(&clip.topAnchor()),
            document
                .leadingAnchor()
                .constraintEqualToAnchor(&clip.leadingAnchor()),
            document
                .widthAnchor()
                .constraintEqualToAnchor(&clip.widthAnchor()),
        ];
        for constraint in constraints {
            constraint.setActive(true);
        }
        sidebar
    }

    pub(crate) fn refresh_tab_list(&self) {
        self.refresh_palette_space();
        self.layout_content();
        self.refresh_swift_sidebar();
        self.refresh_swift_private_new_tab_row();
        self.refresh_space_strip();
        self.refresh_split_address();
        self.refresh_hidden_tabs_button();
    }

    /// The tab list's snapshot, read from the window's state; the views are set afterward.
    pub(super) fn sidebar_snapshot(&self) -> SidebarSnapshot {
        let active = self.active_tab();
        let compact = self.sidebar_shows_compact();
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
        self.refresh_swift_tab_rows(snapshot, change);
    }

    pub(super) fn show_sidebar_snapshot(&self, snapshot: SidebarSnapshot) {
        *self.ivars().sidebar_shown.borrow_mut() = Some(SidebarShown::new(
            snapshot.seq,
            snapshot.structure,
            snapshot.rows,
        ));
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
                app.begin_panel_resize();
                app.resize_sidebar(x);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some((app, x)) = self.drag_target(event) {
                app.resize_sidebar(x);
                app.save_sidebar_width();
                app.end_panel_resize();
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
        let own = &self.ivars().sidebar_width;
        let was_compact = self.sidebar_shows_compact();
        let shown = self.panel_fit().sidebar;
        // A sidebar shown narrower than its own width, which only a drag to less changes.
        if !was_compact && shown < own.get() && x > shown - super::panel_fit::DRAG_TOLERANCE {
            return;
        }
        let room = self.sidebar_room().min(SIDEBAR_MAX_WIDTH);
        let compact = x < SIDEBAR_COMPACT_THRESHOLD || room < SIDEBAR_MIN_WIDTH;
        if !compact {
            own.set(x.clamp(SIDEBAR_MIN_WIDTH, room));
            self.expand_sidebar();
        } else if !was_compact {
            self.compact_sidebar();
        }
        if compact == was_compact {
            self.layout_content();
            self.refresh_space_strip();
        } else {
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
